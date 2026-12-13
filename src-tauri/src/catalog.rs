use crate::error::{AppError, AppResult};
use crate::models::{
    AppConfig, CatalogData, CatalogEntry, CatalogIndex, CatalogSource, CatalogSummary, PackFormat,
    PackVersion, CATALOG_SCHEMA_VERSION,
};
use crate::paths::AppPaths;
use crate::util::{
    now_rfc3339, read_json, safe_relative_path, validate_https_url, validate_sha256, validate_slug,
    write_json_atomic,
};
use futures_util::stream::{self, StreamExt};
use reqwest::Client;
use serde::de::DeserializeOwned;
use std::collections::{HashMap, HashSet};
use url::Url;

const MAX_INDEX_BYTES: usize = 4 * 1024 * 1024;
const MAX_DETAIL_BYTES: usize = 2 * 1024 * 1024;

pub fn seed_catalog() -> CatalogData {
    let mut data: CatalogData = serde_json::from_str(include_str!("../../catalog/seed.json"))
        .expect("el catálogo semilla incluido debe ser JSON válido");
    data.source = CatalogSource::Seed;
    data.warning = None;
    data
}

pub fn load_cached(paths: &AppPaths) -> CatalogData {
    let path = paths.catalog_cache_file();
    if path.exists() {
        match read_json::<CatalogData>(&path) {
            Ok(mut data) => {
                if data.schema_version == CATALOG_SCHEMA_VERSION
                    && !data.index.modpacks.is_empty()
                    && !data.details.is_empty()
                {
                    data.source = CatalogSource::Cache;
                    data.warning = None;
                    return data;
                }
            }
            Err(error) => {
                log::warn!("Catálogo en caché inválido: {error}");
            }
        }
    }
    let mut data = seed_catalog();
    data.warning = Some(
        "Mostrando el catálogo incluido. Configura un catálogo remoto en Administración o Configuración."
            .into(),
    );
    data
}

pub fn catalog_url(config: &AppConfig) -> Option<String> {
    if !config.catalog_url.trim().is_empty() {
        Some(config.catalog_url.trim().to_string())
    } else {
        config.derived_catalog_url()
    }
}

pub async fn refresh(client: &Client, config: &AppConfig, paths: &AppPaths) -> AppResult<CatalogData> {
    let index_url = catalog_url(config).ok_or_else(|| {
        AppError::Validation(
            "No hay un catálogo remoto configurado. Define la URL del catálogo o los datos del repositorio de GitHub."
                .into(),
        )
    })?;
    let base = validate_https_url(&index_url, "La URL del catálogo")?;
    let index: CatalogIndex = fetch_json_limited(client, base.clone(), MAX_INDEX_BYTES).await?;
    validate_index(&index)?;

    let mut resolved_index = index.clone();
    let mut details: HashMap<String, CatalogEntry> = HashMap::new();
    let mut errors: Vec<String> = Vec::new();

    let summaries: Vec<CatalogSummary> = index
        .modpacks
        .iter()
        .filter(|m| !m.retired)
        .cloned()
        .collect();
    let base_url = base.clone();
    let futures = summaries.into_iter().map(move |summary| {
        let client = client.clone();
        let base = base_url.clone();
        let summary = summary.clone();
        async move {
            let detail_url = base.join(&summary.detail).map_err(|e| {
                AppError::Validation(format!("Ruta de detalle inválida para {}: {e}", summary.id))
            })?;
            validate_https_url(detail_url.as_str(), "La ficha del modpack")?;
            let mut entry: CatalogEntry =
                fetch_json_limited(&client, detail_url, MAX_DETAIL_BYTES).await?;
            validate_entry(&entry)?;
            if entry.id != summary.id {
                return Err(AppError::Validation(format!(
                    "La ficha {} no coincide con el ID del índice {}.",
                    entry.id, summary.id
                )));
            }
            entry.icon = resolve_icon(&base, entry.icon.as_deref())?;
            Ok::<_, AppError>((summary.id.clone(), entry))
        }
    });

    let results: Vec<Result<(String, CatalogEntry), AppError>> = stream::iter(futures)
        .buffer_unordered(8)
        .collect()
        .await;

    for result in results {
        match result {
            Ok((id, entry)) => {
                details.insert(id, entry);
            }
            Err(error) => errors.push(error.to_string()),
        }
    }

    if !errors.is_empty() {
        return Err(AppError::Validation(format!(
            "El catálogo remoto tiene fichas inválidas: {}",
            errors.join(" · ")
        )));
    }

    // Sincronizamos el resumen del índice con la ficha real, y resolvemos iconos.
    for summary in resolved_index.modpacks.iter_mut() {
        summary.icon = resolve_icon(&base, summary.icon.as_deref())?;
        if let Some(entry) = details.get(&summary.id) {
            if let Some(latest) = entry.latest_version() {
                summary.latest = crate::models::CatalogLatest {
                    version: latest.version.clone(),
                    minecraft: latest.minecraft.clone(),
                    loader: latest.loader,
                    loader_version: latest.loader_version.clone(),
                    updated_at: latest.released_at.clone(),
                    size: latest.size.unwrap_or(0),
                    java_major: latest.java_major,
                };
            }
            summary.name = entry.name.clone();
            summary.summary = entry.description.chars().take(280).collect();
            summary.author = entry.author.clone();
            summary.tags = entry.tags.clone();
            summary.featured = entry.featured;
            summary.retired = entry.retired;
        }
    }

    let data = CatalogData {
        schema_version: CATALOG_SCHEMA_VERSION,
        source: CatalogSource::Remote,
        source_url: Some(base.to_string()),
        fetched_at: now_rfc3339(),
        index: resolved_index,
        details,
        warning: None,
    };

    // Solo se guarda en caché un catálogo que haya pasado toda la validación.
    write_json_atomic(&paths.catalog_cache_file(), &data)?;
    Ok(data)
}

async fn fetch_json_limited<T: DeserializeOwned>(
    client: &Client,
    url: Url,
    max_bytes: usize,
) -> AppResult<T> {
    let response = client
        .get(url)
        .header(reqwest::header::CACHE_CONTROL, "no-cache")
        .send()
        .await?;
    if !response.status().is_success() {
        return Err(AppError::Network(format!(
            "El catálogo respondió HTTP {}.",
            response.status()
        )));
    }
    if let Some(length) = response.content_length() {
        if length as usize > max_bytes {
            return Err(AppError::Validation(
                "El catálogo remoto excede el tamaño permitido.".into(),
            ));
        }
    }
    let bytes = response.bytes().await?;
    if bytes.len() > max_bytes {
        return Err(AppError::Validation(
            "El catálogo remoto excede el tamaño permitido.".into(),
        ));
    }
    Ok(serde_json::from_slice(&bytes)?)
}

fn resolve_icon(base: &Url, icon: Option<&str>) -> AppResult<Option<String>> {
    let Some(icon) = icon.map(str::trim).filter(|s| !s.is_empty()) else {
        return Ok(None);
    };
    if icon.starts_with("data:image/") {
        return Ok(Some(icon.to_string()));
    }
    let url = base.join(icon)?;
    validate_https_url(url.as_str(), "La imagen del modpack")?;
    Ok(Some(url.to_string()))
}

pub fn validate_index(index: &CatalogIndex) -> AppResult<()> {
    if index.schema_version != CATALOG_SCHEMA_VERSION {
        return Err(AppError::Validation(format!(
            "El catálogo usa schemaVersion {} y este launcher admite {}.",
            index.schema_version, CATALOG_SCHEMA_VERSION
        )));
    }
    if index.modpacks.len() > 500 {
        return Err(AppError::Validation(
            "El catálogo contiene demasiados modpacks.".into(),
        ));
    }
    let mut seen = HashSet::new();
    for summary in &index.modpacks {
        validate_slug(&summary.id, "El ID del modpack")?;
        if !seen.insert(summary.id.clone()) {
            return Err(AppError::Validation(format!(
                "ID de modpack duplicado: {}",
                summary.id
            )));
        }
        if summary.name.trim().is_empty() || summary.name.len() > 120 {
            return Err(AppError::Validation(format!(
                "El nombre del modpack {} no es válido.",
                summary.id
            )));
        }
        if summary.summary.len() > 1000 || summary.author.len() > 120 {
            return Err(AppError::Validation(format!(
                "Los metadatos del modpack {} son demasiado largos.",
                summary.id
            )));
        }
        let rel = safe_relative_path(&summary.detail)?;
        if rel.extension().and_then(|e| e.to_str()) != Some("json") {
            return Err(AppError::Validation(format!(
                "La ficha de {} debe ser un archivo .json.",
                summary.id
            )));
        }
        if summary.tags.len() > 20 {
            return Err(AppError::Validation(format!(
                "El modpack {} tiene demasiadas etiquetas.",
                summary.id
            )));
        }
        if let Some(icon) = summary.icon.as_deref() {
            if !icon.starts_with("https://") && !icon.starts_with("data:image/") {
                safe_relative_path(icon)?;
            }
        }
    }
    Ok(())
}

pub fn validate_entry(entry: &CatalogEntry) -> AppResult<()> {
    validate_slug(&entry.id, "El ID del modpack")?;
    if entry.name.trim().is_empty() || entry.name.len() > 120 {
        return Err(AppError::Validation(
            "El nombre del modpack es obligatorio (máximo 120 caracteres).".into(),
        ));
    }
    if entry.author.trim().is_empty() || entry.author.len() > 120 {
        return Err(AppError::Validation(
            "El autor del modpack es obligatorio (máximo 120 caracteres).".into(),
        ));
    }
    if entry.description.len() > 20_000 {
        return Err(AppError::Validation(
            "La descripción del modpack es demasiado larga.".into(),
        ));
    }
    if entry.tags.len() > 20 || entry.tags.iter().any(|t| t.len() > 40) {
        return Err(AppError::Validation(
            "El modpack tiene etiquetas no válidas.".into(),
        ));
    }
    if let Some(icon) = entry.icon.as_deref() {
        if !icon.starts_with("https://") && !icon.starts_with("data:image/") {
            safe_relative_path(icon)?;
        }
    }
    for link in &entry.links {
        if link.label.trim().is_empty() || link.label.len() > 80 {
            return Err(AppError::Validation(
                "Cada enlace debe tener una etiqueta corta.".into(),
            ));
        }
        validate_https_url(&link.url, "El enlace del modpack")?;
    }

    if entry.versions.is_empty() {
        return Err(AppError::Validation(
            "El modpack debe tener al menos una versión.".into(),
        ));
    }
    if entry.versions.len() > 200 {
        return Err(AppError::Validation(
            "El modpack tiene demasiadas versiones.".into(),
        ));
    }
    for version in &entry.versions {
        validate_version(&entry.id, version)?;
    }
    Ok(())
}

pub fn validate_version(pack_id: &str, version: &PackVersion) -> AppResult<()> {
    if version.version.trim().is_empty() || version.version.len() > 64 {
        return Err(AppError::Validation(format!(
            "La versión del modpack {pack_id} no es válida."
        )));
    }
    if version.minecraft.trim().is_empty() || version.minecraft.len() > 64 {
        return Err(AppError::Validation(format!(
            "La versión de Minecraft de {pack_id} no es válida."
        )));
    }
    if version.loader != crate::models::LoaderKind::Vanilla
        && version
            .loader_version
            .as_deref()
            .map(str::trim)
            .unwrap_or_default()
            .is_empty()
    {
        return Err(AppError::Validation(format!(
            "La versión {} de {pack_id} debe indicar la versión del loader.",
            version.version
        )));
    }
    if version.changelog.len() > 50_000 {
        return Err(AppError::Validation(
            "El changelog es demasiado largo.".into(),
        ));
    }
    match version.format {
        PackFormat::None => {
            // Los perfiles base no necesitan archivo descargable.
        }
        PackFormat::Mrpack | PackFormat::Zip => {
            let url = version.download_url.as_deref().ok_or_else(|| {
                AppError::Validation(format!(
                    "La versión {} de {pack_id} no tiene enlace de descarga.",
                    version.version
                ))
            })?;
            validate_https_url(url, "La URL de descarga")?;
            let hash = version.sha256.as_deref().ok_or_else(|| {
                AppError::Validation(format!(
                    "La versión {} de {pack_id} no tiene SHA-256.",
                    version.version
                ))
            })?;
            validate_sha256(hash)?;
            if version.size.unwrap_or(0) == 0 {
                return Err(AppError::Validation(format!(
                    "La versión {} de {pack_id} debe indicar el tamaño del archivo.",
                    version.version
                )));
            }
            if let Some(name) = version.file_name.as_deref() {
                crate::util::sanitize_file_name(name)?;
            }
        }
    }
    Ok(())
}

pub fn summary_from_entry(entry: &CatalogEntry, detail: &str) -> AppResult<CatalogSummary> {
    let latest = entry
        .versions
        .first()
        .ok_or_else(|| AppError::Validation("El modpack no tiene versiones.".into()))?;
    Ok(CatalogSummary {
        id: entry.id.clone(),
        name: entry.name.clone(),
        summary: entry.description.chars().take(280).collect(),
        author: entry.author.clone(),
        icon: entry.icon.clone(),
        tags: entry.tags.clone(),
        featured: entry.featured,
        retired: entry.retired,
        latest: crate::models::CatalogLatest {
            version: latest.version.clone(),
            minecraft: latest.minecraft.clone(),
            loader: latest.loader,
            loader_version: latest.loader_version.clone(),
            updated_at: latest.released_at.clone(),
            size: latest.size.unwrap_or(0),
            java_major: latest.java_major,
        },
        detail: detail.to_string(),
        updated_at: latest.released_at.clone(),
    })
}
