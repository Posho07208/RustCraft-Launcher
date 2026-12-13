use crate::archive::{self, ExtractOptions};
use crate::download::DownloadSpec;
use crate::error::{AppError, AppResult};
use crate::models::{LoaderKind, PackFormat};
use crate::state::AppState;
use crate::util::{safe_join, safe_relative_path, sanitize_file_name, validate_https_url};
use serde::Deserialize;
use std::collections::{HashMap, HashSet};
use std::io::Read;
use std::path::Path;

const MAX_INDEX_BYTES: u64 = 8 * 1024 * 1024;
const MAX_FILE_SIZE: u64 = 8 * 1024 * 1024 * 1024;

#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct MrpackIndex {
    pub format_version: u32,
    pub game: String,
    #[serde(default)]
    pub version_id: String,
    #[serde(default)]
    pub name: String,
    #[serde(default)]
    pub summary: String,
    #[serde(default)]
    pub files: Vec<MrpackFile>,
    #[serde(default)]
    pub dependencies: HashMap<String, String>,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct MrpackFile {
    pub path: String,
    #[serde(default)]
    pub hashes: HashMap<String, String>,
    #[serde(default)]
    pub env: Option<MrpackEnv>,
    #[serde(default)]
    pub downloads: Vec<String>,
    #[serde(default, rename = "fileSize")]
    pub file_size: u64,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct MrpackEnv {
    #[serde(default)]
    pub client: String,
    #[serde(default)]
    pub server: String,
}

#[derive(Debug, Clone)]
pub struct PackMetadata {
    pub name: String,
    pub summary: String,
    pub version: String,
    pub mc_version: String,
    pub loader: LoaderKind,
    pub loader_version: Option<String>,
}

pub fn read_index(archive: &Path) -> AppResult<MrpackIndex> {
    let file = std::fs::File::open(archive)?;
    let mut zip = zip::ZipArchive::new(file)?;
    let mut found = None;
    for index in 0..zip.len() {
        let entry = zip.by_index(index)?;
        if entry.name().eq_ignore_ascii_case("modrinth.index.json") {
            if entry.size() > MAX_INDEX_BYTES {
                return Err(AppError::Validation(
                    "modrinth.index.json es demasiado grande.".into(),
                ));
            }
            found = Some(index);
            break;
        }
    }
    let index = found.ok_or_else(|| {
        AppError::Validation("El archivo .mrpack no contiene modrinth.index.json.".into())
    })?;
    let entry = zip.by_index(index)?;
    let mut bytes = Vec::new();
    entry
        .take(MAX_INDEX_BYTES + 1)
        .read_to_end(&mut bytes)?;
    if bytes.len() as u64 > MAX_INDEX_BYTES {
        return Err(AppError::Validation(
            "modrinth.index.json es demasiado grande.".into(),
        ));
    }
    let parsed: MrpackIndex = serde_json::from_slice(&bytes)?;
    validate_index(&parsed)?;
    Ok(parsed)
}

pub fn validate_index(index: &MrpackIndex) -> AppResult<()> {
    if index.format_version != 1 {
        return Err(AppError::Validation(format!(
            "El .mrpack usa formatVersion {} y solo se admite 1.",
            index.format_version
        )));
    }
    if index.game != "minecraft" {
        return Err(AppError::Validation(
            "El .mrpack no es un paquete de Minecraft.".into(),
        ));
    }
    if index.files.len() > 10_000 {
        return Err(AppError::Validation(
            "El .mrpack contiene demasiados archivos.".into(),
        ));
    }
    if !index.dependencies.contains_key("minecraft") {
        return Err(AppError::Validation(
            "El .mrpack no declara la versión de Minecraft.".into(),
        ));
    }
    let mut seen = HashSet::new();
    for file in &index.files {
        let rel = safe_relative_path(&file.path)?;
        let key = rel.to_string_lossy().replace('\\', "/");
        if !seen.insert(key.clone()) {
            return Err(AppError::Validation(format!(
                "Archivo duplicado en el .mrpack: {key}"
            )));
        }
        if file.downloads.is_empty() {
            return Err(AppError::Validation(format!(
                "El archivo {key} no tiene URL de descarga."
            )));
        }
        for url in &file.downloads {
            validate_https_url(url, "La descarga de un mod")?;
        }
        if !file.hashes.contains_key("sha1")
            && !file.hashes.contains_key("sha256")
            && !file.hashes.contains_key("sha512")
        {
            return Err(AppError::Validation(format!(
                "El archivo {key} no tiene ningún hash verificable."
            )));
        }
        if file.file_size > MAX_FILE_SIZE {
            return Err(AppError::Validation(format!(
                "El archivo {key} excede el tamaño máximo permitido."
            )));
        }
    }
    Ok(())
}

pub fn metadata_from_index(index: &MrpackIndex) -> AppResult<PackMetadata> {
    let mc_version = index
        .dependencies
        .get("minecraft")
        .cloned()
        .ok_or_else(|| AppError::Validation("Falta la dependencia minecraft.".into()))?;
    let mut loader = LoaderKind::Vanilla;
    let mut loader_version = None;
    if let Some(version) = index.dependencies.get("fabric-loader") {
        loader = LoaderKind::Fabric;
        loader_version = Some(version.clone());
    } else if let Some(version) = index.dependencies.get("neoforge") {
        loader = LoaderKind::Neoforge;
        loader_version = Some(version.clone());
    } else if let Some(version) = index.dependencies.get("forge") {
        loader = LoaderKind::Forge;
        loader_version = Some(version.clone());
    } else if let Some(version) = index.dependencies.get("quilt-loader") {
        loader = LoaderKind::Quilt;
        loader_version = Some(version.clone());
    }
    let name = if index.name.trim().is_empty() {
        "Modpack importado".to_string()
    } else {
        index.name.trim().to_string()
    };
    let version = if index.version_id.trim().is_empty() {
        "1.0.0".to_string()
    } else {
        index.version_id.trim().to_string()
    };
    Ok(PackMetadata {
        name,
        summary: index.summary.chars().take(20_000).collect(),
        version,
        mc_version,
        loader,
        loader_version,
    })
}

pub fn metadata_from_archive(archive: &Path) -> AppResult<PackMetadata> {
    let index = read_index(archive)?;
    metadata_from_index(&index)
}

/// Descarga todos los archivos declarados por el índice de Modrinth.
/// Acepta los hashes disponibles (SHA-1, SHA-256, SHA-512) y reanuda
/// descargas parciales.
pub async fn download_pack_files(
    state: &AppState,
    archive: &Path,
    game_dir: &Path,
) -> AppResult<Vec<String>> {
    let index = read_index(archive)?;
    let config = state.config().await;
    let mut specs = Vec::new();
    let mut managed = Vec::new();

    for file in &index.files {
        if file
            .env
            .as_ref()
            .map(|env| env.client.eq_ignore_ascii_case("unsupported"))
            .unwrap_or(false)
        {
            continue;
        }
        let rel = safe_relative_path(&file.path)?;
        let rel_string = rel.to_string_lossy().replace('\\', "/");
        let dest = safe_join(game_dir, &rel_string)?;
        let name = dest
            .file_name()
            .map(|n| n.to_string_lossy().to_string())
            .unwrap_or_else(|| rel_string.clone());
        let mut spec = DownloadSpec::new(
            format!("modpack:{}", rel_string),
            name,
            file.downloads.first().cloned().unwrap_or_default(),
            dest,
        )
        .size(if file.file_size == 0 { None } else { Some(file.file_size) });
        spec.sha1 = file.hashes.get("sha1").cloned();
        spec.sha256 = file.hashes.get("sha256").cloned();
        spec.sha512 = file.hashes.get("sha512").cloned();
        specs.push(spec);
        managed.push(rel_string);
    }

    state
        .downloads
        .download_many(specs, config.download_concurrency as usize)
        .await?;

    let overrides = archive::extract_zip_async(
        archive.to_path_buf(),
        game_dir.to_path_buf(),
        ExtractOptions::overrides().with_protection(),
    )
    .await?;
    managed.extend(overrides);
    managed.sort();
    managed.dedup();
    Ok(managed)
}

pub async fn apply_zip_pack(archive: &Path, game_dir: &Path) -> AppResult<Vec<String>> {
    let strip_top = archive::detect_single_root(archive)?;
    let options = ExtractOptions {
        strip_top,
        ..ExtractOptions::default().with_protection()
    };
    archive::extract_zip_async(archive.to_path_buf(), game_dir.to_path_buf(), options).await
}

/// Comprueba que el nombre de archivo de un paquete es seguro y lo normaliza.
pub fn safe_pack_file_name(value: &str) -> AppResult<String> {
    sanitize_file_name(value)
}

pub fn loader_dependency_key(loader: LoaderKind) -> Option<&'static str> {
    match loader {
        LoaderKind::Vanilla => None,
        LoaderKind::Fabric => Some("fabric-loader"),
        LoaderKind::Forge => Some("forge"),
        LoaderKind::Neoforge => Some("neoforge"),
        LoaderKind::Quilt => Some("quilt-loader"),
    }
}

pub fn format_for_extension(path: &Path) -> AppResult<PackFormat> {
    match path
        .extension()
        .and_then(|e| e.to_str())
        .map(|e| e.to_ascii_lowercase())
        .as_deref()
    {
        Some("mrpack") => Ok(PackFormat::Mrpack),
        Some("zip") => Ok(PackFormat::Zip),
        _ => Err(AppError::Validation(
            "Solo se admiten archivos .mrpack o .zip.".into(),
        )),
    }
}
