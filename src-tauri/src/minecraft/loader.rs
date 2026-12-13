use super::version;
use crate::download::DownloadSpec;
use crate::error::{AppError, AppResult};
use crate::java::JavaInfo;
use crate::models::LoaderKind;
use crate::state::AppState;
use crate::util::{validate_https_url, write_bytes_atomic, USER_AGENT};
use serde::Deserialize;
use std::path::{Path, PathBuf};
use std::process::Stdio;
use tokio::io::{AsyncBufReadExt, BufReader};
use tokio::process::Command;
use tauri::Emitter;

#[derive(Debug, Clone)]
pub struct LoaderResult {
    pub version_id: String,
    pub loader_version: Option<String>,
}

#[derive(Debug, Deserialize)]
struct FabricLoaderEntry {
    loader: LoaderVersion,
}
#[derive(Debug, Deserialize)]
struct LoaderVersion {
    version: String,
    #[serde(default)]
    stable: Option<bool>,
}

#[derive(Debug, Deserialize)]
struct QuiltLoaderEntry {
    loader: LoaderVersion,
}

pub async fn resolve_loader_version(
    state: &AppState,
    loader: LoaderKind,
    mc: &str,
    requested: Option<&str>,
) -> AppResult<Option<String>> {
    if loader == LoaderKind::Vanilla {
        return Ok(None);
    }
    if let Some(version) = requested.map(str::trim).filter(|v| !v.is_empty()) {
        if version.len() > 64 || version.contains('/') || version.contains('\\') {
            return Err(AppError::Validation(
                "La versión del loader no es válida.".into(),
            ));
        }
        return Ok(Some(version.to_string()));
    }
    let version = match loader {
        LoaderKind::Fabric => latest_fabric(state, mc).await?,
        LoaderKind::Quilt => latest_quilt(state, mc).await?,
        LoaderKind::Forge => latest_forge(state, mc).await?,
        LoaderKind::Neoforge => latest_neoforge(state, mc).await?,
        LoaderKind::Vanilla => unreachable!(),
    };
    Ok(Some(version))
}

async fn latest_fabric(state: &AppState, mc: &str) -> AppResult<String> {
    let url = format!("https://meta.fabricmc.net/v2/versions/loader/{mc}");
    let response = state
        .http
        .get(&url)
        .header(reqwest::header::USER_AGENT, USER_AGENT)
        .send()
        .await?;
    if !response.status().is_success() {
        return Err(AppError::Network(format!(
            "Fabric Meta no tiene loaders para Minecraft {mc} (HTTP {}).",
            response.status()
        )));
    }
    let entries: Vec<FabricLoaderEntry> = response.json().await?;
    entries
        .iter()
        .find(|e| e.loader.stable.unwrap_or(true))
        .or_else(|| entries.first())
        .map(|e| e.loader.version.clone())
        .ok_or_else(|| AppError::NotFound(format!("No hay versiones de Fabric para {mc}.")))
}

async fn latest_quilt(state: &AppState, mc: &str) -> AppResult<String> {
    let url = format!("https://meta.quiltmc.org/v3/versions/loader/{mc}");
    let response = state
        .http
        .get(&url)
        .header(reqwest::header::USER_AGENT, USER_AGENT)
        .send()
        .await?;
    if !response.status().is_success() {
        return Err(AppError::Network(format!(
            "Quilt Meta no tiene loaders para Minecraft {mc} (HTTP {}).",
            response.status()
        )));
    }
    let entries: Vec<QuiltLoaderEntry> = response.json().await?;
    entries
        .iter()
        .find(|e| e.loader.stable.unwrap_or(false))
        .or_else(|| entries.first())
        .map(|e| e.loader.version.clone())
        .ok_or_else(|| AppError::NotFound(format!("No hay versiones de Quilt para {mc}.")))
}

async fn latest_forge(state: &AppState, mc: &str) -> AppResult<String> {
    let response = state
        .http
        .get("https://files.minecraftforge.net/net/minecraftforge/forge/promotions_slim.json")
        .header(reqwest::header::USER_AGENT, USER_AGENT)
        .send()
        .await?;
    if !response.status().is_success() {
        return Err(AppError::Network(
            "No se pudo consultar las promociones de Forge.".into(),
        ));
    }
    let data: serde_json::Value = response.json().await?;
    let promos = data.get("promos").and_then(|p| p.as_object()).ok_or_else(|| {
        AppError::Network("La respuesta de promociones de Forge no tiene el formato esperado.".into())
    })?;
    for suffix in ["recommended", "latest"] {
        if let Some(value) = promos
            .get(&format!("{mc}-{suffix}"))
            .and_then(|v| v.as_str())
        {
            return Ok(value.to_string());
        }
    }
    Err(AppError::NotFound(format!(
        "Forge no publica una versión para Minecraft {mc}. Indica la versión del loader manualmente."
    )))
}

async fn latest_neoforge(state: &AppState, mc: &str) -> AppResult<String> {
    let response = state
        .http
        .get("https://maven.neoforged.net/releases/net/neoforged/neoforge/maven-metadata.xml")
        .header(reqwest::header::USER_AGENT, USER_AGENT)
        .send()
        .await?;
    if !response.status().is_success() {
        return Err(AppError::Network(
            "No se pudo consultar el repositorio de NeoForge.".into(),
        ));
    }
    let text = response.text().await?;
    let regex = regex::Regex::new(r"<version>([^<]+)</version>").expect("regex válido");
    let versions: Vec<String> = regex
        .captures_iter(&text)
        .filter_map(|c| c.get(1).map(|m| m.as_str().trim().to_string()))
        .collect();
    let prefix = neoforge_prefix(mc)?;
    let mut candidates: Vec<String> = versions
        .into_iter()
        .filter(|v| v.starts_with(&prefix) && !v.contains("-beta"))
        .collect();
    candidates.sort_by(|a, b| crate::util::version_cmp(a, b));
    candidates
        .pop()
        .ok_or_else(|| {
            AppError::NotFound(format!(
                "No se encontró una versión de NeoForge para Minecraft {mc}. Indica la versión manualmente."
            ))
        })
}

fn neoforge_prefix(mc: &str) -> AppResult<String> {
    if mc == "1.20.1" {
        return Ok("47.".into());
    }
    let mut parts = mc.split('.');
    let major: u32 = parts
        .next()
        .and_then(|v| v.parse().ok())
        .ok_or_else(|| AppError::Validation("Versión de Minecraft no válida para NeoForge.".into()))?;
    let minor: u32 = parts
        .next()
        .and_then(|v| v.parse().ok())
        .ok_or_else(|| AppError::Validation("Versión de Minecraft no válida para NeoForge.".into()))?;
    let patch: u32 = parts
        .next()
        .and_then(|v| v.split('-').next())
        .and_then(|v| v.parse().ok())
        .unwrap_or(0);
    if major != 1 {
        return Err(AppError::Validation(
            "NeoForge automático solo está disponible para Minecraft 1.x; indica la versión manualmente."
                .into(),
        ));
    }
    Ok(format!("{minor}.{patch}."))
}

pub async fn ensure_loader(
    state: &AppState,
    mc: &str,
    loader: LoaderKind,
    requested: Option<&str>,
    instance_id: &str,
    java: Option<&JavaInfo>,
) -> AppResult<LoaderResult> {
    let loader_version = resolve_loader_version(state, loader, mc, requested).await?;
    match loader {
        LoaderKind::Vanilla => Ok(LoaderResult {
            version_id: mc.to_string(),
            loader_version: None,
        }),
        LoaderKind::Fabric => {
            ensure_fabric_like(
                state,
                mc,
                loader_version.as_deref().unwrap_or_default(),
                "fabric",
                "https://meta.fabricmc.net/v2/versions/loader",
                instance_id,
            )
            .await
        }
        LoaderKind::Quilt => {
            ensure_fabric_like(
                state,
                mc,
                loader_version.as_deref().unwrap_or_default(),
                "quilt",
                "https://meta.quiltmc.org/v3/versions/loader",
                instance_id,
            )
            .await
        }
        LoaderKind::Forge | LoaderKind::Neoforge => {
            let java = java.ok_or_else(|| {
                AppError::Message("Se necesita Java para ejecutar el instalador del loader.".into())
            })?;
            ensure_forge_like(
                state,
                mc,
                loader,
                loader_version.as_deref().unwrap_or_default(),
                instance_id,
                java,
            )
            .await
        }
    }
}

async fn ensure_fabric_like(
    state: &AppState,
    mc: &str,
    loader_version: &str,
    flavor: &str,
    base_url: &str,
    instance_id: &str,
) -> AppResult<LoaderResult> {
    if loader_version.is_empty() {
        return Err(AppError::Validation(
            "No se pudo determinar la versión del loader.".into(),
        ));
    }
    let expected = format!("{flavor}-loader-{loader_version}-{mc}");
    let config = state.config().await;
    let shared = state.paths.shared_dir(&config);
    let existing = version::version_json_path(&shared, &expected);
    if existing.is_file() {
        return Ok(LoaderResult {
            version_id: expected,
            loader_version: Some(loader_version.to_string()),
        });
    }

    emit_install(
        state,
        instance_id,
        "loader",
        &format!("Consultando perfil {flavor} {loader_version} para {mc}..."),
        5.0,
    );
    let url = format!("{base_url}/{mc}/{loader_version}/profile/json");
    let url = validate_https_url(&url, "El perfil del loader")?;
    let response = state
        .http
        .get(url)
        .header(reqwest::header::USER_AGENT, USER_AGENT)
        .send()
        .await?;
    if !response.status().is_success() {
        return Err(AppError::Network(format!(
            "El meta del loader respondió HTTP {} para {mc} / {loader_version}.",
            response.status()
        )));
    }
    let bytes = response.bytes().await?;
    if bytes.len() > 2 * 1024 * 1024 {
        return Err(AppError::Validation(
            "El perfil del loader excede el tamaño permitido.".into(),
        ));
    }
    let profile: version::VersionJson = serde_json::from_slice(&bytes)?;
    let id = if profile.id.is_empty() {
        expected
    } else {
        profile.id
    };
    let path = version::version_json_path(&shared, &id);
    write_bytes_atomic(&path, &bytes)?;
    Ok(LoaderResult {
        version_id: id,
        loader_version: Some(loader_version.to_string()),
    })
}

async fn ensure_forge_like(
    state: &AppState,
    mc: &str,
    loader: LoaderKind,
    loader_version: &str,
    instance_id: &str,
    java: &JavaInfo,
) -> AppResult<LoaderResult> {
    if loader_version.is_empty() {
        return Err(AppError::Validation(
            "No se pudo determinar la versión de Forge/NeoForge.".into(),
        ));
    }
    if let Some(found) = find_installed_forge_version(state, mc, loader, loader_version).await? {
        return Ok(LoaderResult {
            version_id: found,
            loader_version: Some(loader_version.to_string()),
        });
    }

    let config = state.config().await;
    let shared = state.paths.shared_dir(&config);
    std::fs::create_dir_all(shared.join("versions"))?;
    std::fs::create_dir_all(shared.join("libraries"))?;
    let profiles = serde_json::json!({
        "profiles": {},
        "settings": { "enableSnapshots": false },
        "version": 3
    });
    write_bytes_atomic(
        &shared.join("launcher_profiles.json"),
        &serde_json::to_vec_pretty(&profiles)?,
    )?;

    let (url, file_name) = forge_installer_url(mc, loader, loader_version)?;
    let installer_dir = shared.join("installers");
    std::fs::create_dir_all(&installer_dir)?;
    let installer = installer_dir.join(&file_name);

    let hash_url = format!("{url}.sha1");
    let mut sha1 = None;
    if let Ok(response) = state
        .http
        .get(&hash_url)
        .header(reqwest::header::USER_AGENT, USER_AGENT)
        .send()
        .await
    {
        if response.status().is_success() {
            if let Ok(text) = response.text().await {
                let candidate = text.split_whitespace().next().unwrap_or_default().trim();
                if candidate.len() == 40 && candidate.chars().all(|c| c.is_ascii_hexdigit()) {
                    sha1 = Some(candidate.to_ascii_lowercase());
                }
            }
        }
    }

    emit_install(state, instance_id, "loader", "Descargando instalador del loader...", 0.0);
    let mut spec = DownloadSpec::new(
        format!("loader:{}:{mc}:{loader_version}", loader.as_str()),
        file_name.clone(),
        url.clone(),
        installer.clone(),
    )
    .sha1(sha1);
    spec.max_attempts = 3;
    state.downloads.download_file(spec).await?;

    emit_install(state, instance_id, "loader", "Ejecutando instalador del loader...", 20.0);
    let mut command = Command::new(&java.path);
    command
        .arg("-jar")
        .arg(&installer)
        .arg("--installClient")
        .arg(&shared)
        .current_dir(&shared)
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped());
    #[cfg(windows)]
    {
        command.creation_flags(0x08000000);
    }
    let mut child = command.spawn().map_err(|e| {
        AppError::Message(format!(
            "No se pudo ejecutar el instalador con {}: {e}",
            java.path.display()
        ))
    })?;
    let stdout = child.stdout.take();
    let stderr = child.stderr.take();
    let app_out = state.app.clone();
    let app_err = state.app.clone();
    let id_out = instance_id.to_string();
    let id_err = instance_id.to_string();
    let out_task = tokio::spawn(async move {
        if let Some(stdout) = stdout {
            let mut lines = BufReader::new(stdout).lines();
            while let Ok(Some(line)) = lines.next_line().await {
                let _ = app_out.emit(
                    "install-log",
                    serde_json::json!({ "instanceId": id_out, "line": line }),
                );
            }
        }
    });
    let err_task = tokio::spawn(async move {
        if let Some(stderr) = stderr {
            let mut lines = BufReader::new(stderr).lines();
            while let Ok(Some(line)) = lines.next_line().await {
                let _ = app_err.emit(
                    "install-log",
                    serde_json::json!({ "instanceId": id_err, "line": line }),
                );
            }
        }
    });

    let status = tokio::time::timeout(std::time::Duration::from_secs(30 * 60), child.wait())
        .await
        .map_err(|_| {
            AppError::Message("El instalador del loader excedió el tiempo máximo (30 min).".into())
        })??;
    let _ = out_task.await;
    let _ = err_task.await;
    if !status.success() {
        return Err(AppError::Message(format!(
            "El instalador del loader terminó con código {}. Revisa el registro de instalación.",
            status.code().unwrap_or(-1)
        )));
    }

    emit_install(state, instance_id, "loader", "Verificando perfil instalado...", 60.0);
    let found = find_installed_forge_version(state, mc, loader, loader_version)
        .await?
        .ok_or_else(|| {
            AppError::Message(
                "El instalador terminó pero no se encontró el perfil de la versión. Revisa los logs."
                    .into(),
            )
        })?;
    Ok(LoaderResult {
        version_id: found,
        loader_version: Some(loader_version.to_string()),
    })
}

fn forge_installer_url(mc: &str, loader: LoaderKind, version: &str) -> AppResult<(String, String)> {
    match loader {
        LoaderKind::Forge => {
            let url = format!(
                "https://maven.minecraftforge.net/net/minecraftforge/forge/{mc}-{version}/forge-{mc}-{version}-installer.jar"
            );
            Ok((url, format!("forge-{mc}-{version}-installer.jar")))
        }
        LoaderKind::Neoforge => {
            let (path, file) = if mc == "1.20.1" || version.starts_with("47.") {
                (
                    format!("net/neoforged/forge/{version}/forge-{version}-installer.jar"),
                    format!("forge-{version}-installer.jar"),
                )
            } else {
                (
                    format!("net/neoforged/neoforge/{version}/neoforge-{version}-installer.jar"),
                    format!("neoforge-{version}-installer.jar"),
                )
            };
            Ok((format!("https://maven.neoforged.net/releases/{path}"), file))
        }
        _ => Err(AppError::Validation("Loader no soportado.".into())),
    }
}

async fn find_installed_forge_version(
    state: &AppState,
    mc: &str,
    loader: LoaderKind,
    loader_version: &str,
) -> AppResult<Option<String>> {
    let config = state.config().await;
    let shared = state.paths.shared_dir(&config);
    let versions = shared.join("versions");
    if !versions.exists() {
        return Ok(None);
    }
    let keyword = match loader {
        LoaderKind::Forge => "forge",
        LoaderKind::Neoforge => "neoforge",
        _ => return Ok(None),
    };
    let mut best: Option<(std::time::SystemTime, String)> = None;
    for entry in std::fs::read_dir(&versions)? {
        let Ok(entry) = entry else { continue };
        if !entry.file_type().map(|t| t.is_dir()).unwrap_or(false) {
            continue;
        }
        let id = entry.file_name().to_string_lossy().to_string();
        if !id.to_ascii_lowercase().contains(keyword) {
            continue;
        }
        let json = entry.path().join(format!("{id}.json"));
        if !json.is_file() {
            continue;
        }
        let Ok(profile) = version::read_version_json(&shared, &id) else {
            continue;
        };
        if profile.inherits_from.as_deref() != Some(mc) {
            continue;
        }
        if !id.ends_with(loader_version) && !id.contains(loader_version) {
            // Algunos instaladores no incluyen la versión en el id; se acepta
            // como último recurso por fecha de modificación.
        }
        let modified = std::fs::metadata(&json)
            .and_then(|m| m.modified())
            .unwrap_or(std::time::UNIX_EPOCH);
        if best.as_ref().map(|(t, _)| modified > *t).unwrap_or(true) {
            best = Some((modified, id));
        }
    }
    if let Some((_, id)) = best {
        return Ok(Some(id));
    }
    Ok(None)
}

pub async fn resolve_installed_loader_id(
    state: &AppState,
    instance: &crate::models::Instance,
) -> AppResult<String> {
    if let Some(id) = &instance.minecraft_version_id {
        let config = state.config().await;
        if version::version_json_path(&state.paths.shared_dir(&config), id).is_file() {
            return Ok(id.clone());
        }
    }
    if instance.loader == LoaderKind::Vanilla {
        return Ok(instance.mc_version.clone());
    }
    if matches!(instance.loader, LoaderKind::Fabric | LoaderKind::Quilt) {
        let flavor = if instance.loader == LoaderKind::Fabric {
            "fabric"
        } else {
            "quilt"
        };
        if let Some(version) = &instance.loader_version {
            return Ok(format!("{flavor}-loader-{version}-{}", instance.mc_version));
        }
    }
    let loader_version = instance.loader_version.as_deref().ok_or_else(|| {
        AppError::Validation("La instancia no tiene versión de loader.".into())
    })?;
    if let Some(id) = find_installed_forge_version(state, &instance.mc_version, instance.loader, loader_version).await? {
        return Ok(id);
    }
    Err(AppError::NotFound(
        "No se encontró la instalación del loader. Reinstala el perfil.".into(),
    ))
}

/// Crea el archivo de perfiles que algunos instaladores antiguos requieren.
pub fn ensure_launcher_profiles(shared: &Path) -> AppResult<()> {
    let path = shared.join("launcher_profiles.json");
    if !path.exists() {
        write_bytes_atomic(
            &path,
            &serde_json::to_vec_pretty(&serde_json::json!({
                "profiles": {},
                "settings": {},
                "version": 3
            }))?,
        )?;
    }
    Ok(())
}

fn emit_log(state: &AppState, instance_id: &str, message: &str) {
    let _ = state.app.emit(
        "install-log",
        serde_json::json!({ "instanceId": instance_id, "line": message }),
    );
}

fn emit_install(state: &AppState, instance_id: &str, stage: &str, message: &str, percent: f64) {
    let _ = state.app.emit(
        "install-progress",
        crate::models::InstallProgress {
            instance_id: instance_id.to_string(),
            stage: stage.to_string(),
            message: message.to_string(),
            current: 0,
            total: 0,
            percent,
            done: false,
            error: None,
        },
    );
}

pub fn loader_cache_dir(shared: &Path) -> PathBuf {
    shared.join("installers")
}
