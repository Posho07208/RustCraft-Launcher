use super::{loader, version};
use crate::download::DownloadSpec;
use crate::error::{AppError, AppResult};
use crate::instances;
use crate::java;
use crate::models::{
    AppConfig, InstallProgress, Instance, InstanceState, LoaderKind, PackFormat,
};
use crate::state::AppState;
use crate::util::{dir_size, hash_matches, safe_join, write_json_atomic};
use serde::Deserialize;
use std::collections::{HashMap, HashSet};
use std::path::{Path, PathBuf};
use std::sync::Arc;
use tauri::Emitter;

#[derive(Debug, Clone, Deserialize, Default)]
struct AssetIndexJson {
    #[serde(default)]
    objects: HashMap<String, AssetObject>,
    #[serde(default, rename = "virtual")]
    virtual_: bool,
    #[serde(default)]
    map_to_resources: bool,
}

#[derive(Debug, Clone, Deserialize, Default)]
struct AssetObject {
    #[serde(default)]
    hash: String,
    #[serde(default)]
    size: u64,
}

pub async fn install_instance(state: &Arc<AppState>, id: &str, force: bool) -> AppResult<Instance> {
    state.begin_install(id)?;
    let result = install_inner(state, id, force).await;
    state.end_install(id);
    match result {
        Ok(instance) => Ok(instance),
        Err(error) => {
            let config = state.config().await;
            if let Ok(mut instance) = instances::load_instance(&state.paths, &config, id) {
                instance.state = InstanceState::Error;
                instance.last_error = Some(error.to_string());
                instance.updated_at = crate::util::now_rfc3339();
                let _ = write_json_atomic(
                    &PathBuf::from(&instance.instance_dir).join("instance.json"),
                    &instance,
                );
            }
            emit_install(
                state,
                id,
                "error",
                &error.to_string(),
                0,
                0,
                0.0,
                true,
                Some(error.to_string()),
            );
            Err(error)
        }
    }
}

async fn install_inner(state: &Arc<AppState>, id: &str, _force: bool) -> AppResult<Instance> {
    let config = state.config().await;
    state.paths.ensure_game_dirs(&config)?;
    let mut instance = instances::load_instance(&state.paths, &config, id)?;
    if let Some(pid) = state.running_pid(id) {
        return Err(AppError::Message(format!(
            "Cierra Minecraft (PID {pid}) antes de reinstalar el perfil."
        )));
    }
    instance.state = InstanceState::Installing;
    instance.last_error = None;
    write_json_atomic(
        &PathBuf::from(&instance.instance_dir).join("instance.json"),
        &instance,
    )?;

    let shared = state.paths.shared_dir(&config);
    let game_dir = PathBuf::from(&instance.game_dir);

    emit_install(state, id, "base", "Consultando versiones de Mojang...", 0, 0, 1.0, false, None);
    let base = super::ensure_vanilla(state, &instance.mc_version).await?;
    emit_install(
        state,
        id,
        "base",
        &format!("Descargando Minecraft {}...", instance.mc_version),
        0,
        0,
        5.0,
        false,
        None,
    );
    ensure_client_jar(state, &shared, &base).await?;

    let mut loader_version = instance.loader_version.clone();
    let version_id = if instance.loader == LoaderKind::Vanilla {
        instance.mc_version.clone()
    } else {
        emit_install(state, id, "loader", "Preparando el loader...", 0, 0, 12.0, false, None);
        let java_for_installer = if matches!(instance.loader, LoaderKind::Forge | LoaderKind::Neoforge) {
            Some(java::resolve_java(state, base.java_major, None).await?)
        } else {
            None
        };
        let result = loader::ensure_loader(
            state,
            &instance.mc_version,
            instance.loader,
            instance.loader_version.as_deref(),
            id,
            java_for_installer.as_ref(),
        )
        .await?;
        loader_version = result.loader_version;
        result.version_id
    };

    emit_install(state, id, "libraries", "Resolviendo bibliotecas...", 0, 0, 25.0, false, None);
    let resolved = version::resolve_version(&shared, &version_id)?;
    download_libraries(state, id, &config, &shared, &resolved, &game_dir).await?;

    emit_install(state, id, "assets", "Descargando recursos de Minecraft...", 0, 0, 55.0, false, None);
    install_assets(state, id, &config, &shared, &resolved, &game_dir).await?;

    emit_install(state, id, "natives", "Extrayendo bibliotecas nativas...", 0, 0, 88.0, false, None);
    ensure_logging_config(state, &shared, &resolved).await?;
    extract_natives(&shared, &resolved)?;

    emit_install(state, id, "modpack", "Aplicando archivos del modpack...", 0, 0, 92.0, false, None);
    apply_modpack_files(state, &mut instance, &game_dir).await?;

    instance.state = InstanceState::Ready;
    instance.last_error = None;
    instance.loader_version = loader_version;
    instance.minecraft_version_id = Some(version_id);
    instance.java_major_required = Some(resolved.java_major);
    instance.size_bytes = dir_size(&game_dir);
    instance.updated_at = crate::util::now_rfc3339();
    write_json_atomic(
        &PathBuf::from(&instance.instance_dir).join("instance.json"),
        &instance,
    )?;
    emit_install(state, id, "done", "Perfil listo para jugar.", 0, 0, 100.0, true, None);
    Ok(instance)
}

pub async fn ensure_client_jar(
    state: &AppState,
    shared: &Path,
    resolved: &version::ResolvedVersion,
) -> AppResult<PathBuf> {
    let artifact = resolved
        .downloads
        .as_ref()
        .and_then(|d| d.client.as_ref())
        .cloned();
    let dest = version::version_jar_path(shared, &resolved.base_id);
    if let Some(artifact) = artifact {
        if !hash_matches(
            &dest,
            if artifact.sha1.is_empty() { None } else { Some(&artifact.sha1) },
            None,
        )
        .await
        {
            if artifact.url.is_empty() {
                return Err(AppError::Message(format!(
                    "El cliente de Minecraft {} no tiene URL de descarga.",
                    resolved.base_id
                )));
            }
            crate::util::validate_https_url(&artifact.url, "El cliente de Minecraft")?;
            let spec = DownloadSpec::new(
                format!("mojang:client:{}", resolved.base_id),
                format!("Minecraft {} (cliente)", resolved.base_id),
                artifact.url,
                dest.clone(),
            )
            .sha1(if artifact.sha1.is_empty() { None } else { Some(artifact.sha1) })
            .size(if artifact.size == 0 { None } else { Some(artifact.size) });
            state.downloads.download_file(spec).await?;
        }
    } else if !dest.is_file() {
        return Err(AppError::Message(format!(
            "No se encontró el cliente de Minecraft {}.",
            resolved.base_id
        )));
    }
    Ok(dest)
}

async fn download_libraries(
    state: &AppState,
    id: &str,
    config: &AppConfig,
    shared: &Path,
    resolved: &version::ResolvedVersion,
    _game_dir: &Path,
) -> AppResult<()> {
    let features = HashMap::new();
    let libraries_root = shared.join("libraries");
    let mut specs: Vec<DownloadSpec> = Vec::new();
    let mut seen: HashSet<PathBuf> = HashSet::new();
    let mut native_jars: Vec<PathBuf> = Vec::new();

    for library in &resolved.libraries {
        if !version::library_allowed(library, &features) {
            continue;
        }
        if let Some(artifact) = &library.downloads.artifact {
            if !artifact.path.is_empty() {
                let dest = version::artifact_path(&libraries_root, artifact)?;
                if seen.insert(dest.clone()) && !artifact.url.is_empty() {
                    let spec = DownloadSpec::new(
                        format!("mc:lib:{}", artifact.path),
                        library.name.clone(),
                        artifact.url.clone(),
                        dest,
                    )
                    .sha1(if artifact.sha1.is_empty() { None } else { Some(artifact.sha1.clone()) })
                    .size(if artifact.size == 0 { None } else { Some(artifact.size) });
                    specs.push(spec);
                }
            }
        }
        if let Some(classifier) = version::native_classifier(library) {
            if let Some(artifact) = library.downloads.classifiers.get(&classifier) {
                let dest = version::artifact_path(&libraries_root, artifact)?;
                native_jars.push(dest.clone());
                if seen.insert(dest.clone()) && !artifact.url.is_empty() {
                    let spec = DownloadSpec::new(
                        format!("mc:native:{}", artifact.path),
                        library.name.clone(),
                        artifact.url.clone(),
                        dest,
                    )
                    .sha1(if artifact.sha1.is_empty() { None } else { Some(artifact.sha1.clone()) })
                    .size(if artifact.size == 0 { None } else { Some(artifact.size) });
                    specs.push(spec);
                }
            }
        }
    }

    let total = specs.len();
    emit_install(
        state,
        id,
        "libraries",
        &format!("Descargando {total} bibliotecas..."),
        0,
        total as u64,
        30.0,
        false,
        None,
    );
    state
        .downloads
        .download_many(specs, config.download_concurrency as usize)
        .await?;

    // Algunos perfiles (Forge/NeoForge) instalan bibliotecas localmente sin URL.
    for library in &resolved.libraries {
        if !version::library_allowed(library, &features) {
            continue;
        }
        if let Some(artifact) = &library.downloads.artifact {
            if artifact.path.is_empty() {
                continue;
            }
            let path = version::artifact_path(&libraries_root, artifact)?;
            if !path.is_file() {
                return Err(AppError::Message(format!(
                    "Falta la biblioteca {} después de la instalación. Reinstala el perfil o el loader.",
                    library.name
                )));
            }
        }
    }
    Ok(())
}

fn classpath_libraries(
    shared: &Path,
    resolved: &version::ResolvedVersion,
) -> AppResult<Vec<PathBuf>> {
    let features = HashMap::new();
    let libraries_root = shared.join("libraries");
    let mut seen = HashSet::new();
    let mut result = Vec::new();
    for library in &resolved.libraries {
        if !version::library_allowed(library, &features) {
            continue;
        }
        let Some(artifact) = &library.downloads.artifact else {
            continue;
        };
        if artifact.path.is_empty() {
            continue;
        }
        let key = classpath_key(&library.name);
        if !seen.insert(key) {
            continue;
        }
        let path = version::artifact_path(&libraries_root, artifact)?;
        if !path.is_file() {
            return Err(AppError::Message(format!(
                "Falta la biblioteca {} en el classpath. Reinstala el perfil.",
                library.name
            )));
        }
        result.push(path);
    }
    Ok(result)
}

fn classpath_key(name: &str) -> String {
    let mut parts = name.split(':');
    let group = parts.next().unwrap_or_default();
    let artifact = parts.next().unwrap_or_default();
    format!("{group}:{artifact}")
}

pub fn build_classpath(shared: &Path, resolved: &version::ResolvedVersion) -> AppResult<String> {
    let mut paths = classpath_libraries(shared, resolved)?;
    paths.push(version::version_jar_path(shared, &resolved.client_jar_id));
    let separator = if cfg!(windows) { ";" } else { ":" };
    Ok(paths
        .iter()
        .map(|p| p.to_string_lossy().to_string())
        .collect::<Vec<_>>()
        .join(separator))
}

async fn install_assets(
    state: &AppState,
    id: &str,
    config: &AppConfig,
    shared: &Path,
    resolved: &version::ResolvedVersion,
    game_dir: &Path,
) -> AppResult<()> {
    let Some(asset_index) = &resolved.asset_index else {
        return Ok(());
    };
    if asset_index.url.is_empty() {
        return Ok(());
    }
    let assets_root = shared.join("assets");
    let indexes = assets_root.join("indexes");
    std::fs::create_dir_all(&indexes)?;
    let index_path = indexes.join(format!("{}.json", asset_index.id));
    if !hash_matches(&index_path, Some(&asset_index.sha1), None).await {
        crate::util::validate_https_url(&asset_index.url, "El índice de assets")?;
        let spec = DownloadSpec::new(
            format!("mojang:assets-index:{}", asset_index.id),
            format!("Índice de assets {}", asset_index.id),
            asset_index.url.clone(),
            index_path.clone(),
        )
        .sha1(Some(asset_index.sha1.clone()))
        .size(if asset_index.size == 0 { None } else { Some(asset_index.size) });
        state.downloads.download_file(spec).await?;
    }

    let marker = indexes.join(format!("{}.rustcraft-ok", asset_index.id));
    if marker.exists() {
        return Ok(());
    }

    let bytes = tokio::fs::read(&index_path).await?;
    let index: AssetIndexJson = serde_json::from_slice(&bytes)?;
    let objects_root = assets_root.join("objects");
    let mut specs = Vec::new();
    for object in index.objects.values() {
        if object.hash.len() < 4 {
            continue;
        }
        let prefix = &object.hash[..2];
        let dest = objects_root.join(prefix).join(&object.hash);
        let url = format!(
            "https://resources.download.minecraft.net/{prefix}/{}",
            object.hash
        );
        specs.push(
            DownloadSpec::new(
                format!("mc:asset:{}", object.hash),
                format!("Asset {}", &object.hash[..8.min(object.hash.len())]),
                url,
                dest,
            )
            .sha1(Some(object.hash.clone()))
            .size(if object.size == 0 { None } else { Some(object.size) }),
        );
    }

    let total = specs.len();
    emit_install(
        state,
        id,
        "assets",
        &format!("Descargando {total} recursos..."),
        0,
        total as u64,
        60.0,
        false,
        None,
    );
    state
        .downloads
        .download_many(specs, config.download_concurrency as usize)
        .await?;

    if index.virtual_ {
        let virtual_dir = assets_root.join("virtual").join(&asset_index.id);
        for (name, object) in &index.objects {
            let source = objects_root.join(&object.hash[..2]).join(&object.hash);
            let dest = safe_join(&virtual_dir, name)?;
            if let Some(parent) = dest.parent() {
                std::fs::create_dir_all(parent)?;
            }
            if !dest.exists() {
                copy_or_link(&source, &dest)?;
            }
        }
    }
    if index.map_to_resources {
        let resources = game_dir.join("resources");
        std::fs::create_dir_all(&resources)?;
        for (name, object) in &index.objects {
            let source = objects_root.join(&object.hash[..2]).join(&object.hash);
            let dest = safe_join(&resources, name)?;
            if let Some(parent) = dest.parent() {
                std::fs::create_dir_all(parent)?;
            }
            if !dest.exists() {
                copy_or_link(&source, &dest)?;
            }
        }
    }

    tokio::fs::write(&marker, b"ok").await?;
    Ok(())
}

async fn ensure_logging_config(
    state: &AppState,
    shared: &Path,
    resolved: &version::ResolvedVersion,
) -> AppResult<Option<PathBuf>> {
    let Some(logging) = &resolved.logging else {
        return Ok(None);
    };
    if logging.file.url.is_empty() || logging.file.sha1.is_empty() {
        return Ok(None);
    }
    let log_name = logging
        .file
        .file_name()
        .trim_end_matches(".xml")
        .to_string()
        + ".xml";
    let dest = shared
        .join("assets")
        .join("log_configs")
        .join(&log_name);
    if !hash_matches(&dest, Some(&logging.file.sha1), None).await {
        crate::util::validate_https_url(&logging.file.url, "La configuración de logs")?;
        let spec = DownloadSpec::new(
            format!("mojang:logging:{log_name}"),
            format!("Configuración de logs {log_name}"),
            logging.file.url.clone(),
            dest.clone(),
        )
        .sha1(Some(logging.file.sha1.clone()))
        .size(if logging.file.size == 0 { None } else { Some(logging.file.size) });
        state.downloads.download_file(spec).await?;
    }
    Ok(Some(dest))
}

fn copy_or_link(source: &Path, dest: &Path) -> AppResult<()> {
    if std::fs::hard_link(source, dest).is_err() {
        std::fs::copy(source, dest)?;
    }
    Ok(())
}

fn extract_natives(shared: &Path, resolved: &version::ResolvedVersion) -> AppResult<()> {
    let features = HashMap::new();
    let libraries_root = shared.join("libraries");
    let natives_dir = shared.join("natives").join(&resolved.id);
    let _ = std::fs::remove_dir_all(&natives_dir);
    std::fs::create_dir_all(&natives_dir)?;

    let mut any = false;
    for library in &resolved.libraries {
        if !version::library_allowed(library, &features) {
            continue;
        }
        let Some(classifier) = version::native_classifier(library) else {
            continue;
        };
        let Some(artifact) = library.downloads.classifiers.get(&classifier) else {
            continue;
        };
        let jar = version::artifact_path(&libraries_root, artifact)?;
        if !jar.is_file() {
            continue;
        }
        any = true;
        let excludes = library
            .extract
            .as_ref()
            .map(|e| e.exclude.clone())
            .unwrap_or_default();
        extract_native_jar(&jar, &natives_dir, &excludes)?;
    }
    let _ = any;
    Ok(())
}

fn extract_native_jar(jar: &Path, dest: &Path, excludes: &[String]) -> AppResult<()> {
    let file = std::fs::File::open(jar)?;
    let mut zip = zip::ZipArchive::new(file)?;
    for index in 0..zip.len() {
        let mut entry = zip.by_index(index)?;
        if entry.is_dir() {
            continue;
        }
        let name = entry.name().replace('\\', "/");
        if name.starts_with("META-INF/")
            || excludes.iter().any(|ex| {
                let ex = ex.replace('\\', "/");
                name.starts_with(&ex)
            })
        {
            continue;
        }
        let relative = crate::util::safe_relative_path(&name)?;
        let target = dest.join(relative);
        if let Some(parent) = target.parent() {
            std::fs::create_dir_all(parent)?;
        }
        let mut out = std::fs::File::create(&target)?;
        std::io::copy(&mut entry, &mut out)?;
    }
    Ok(())
}

async fn apply_modpack_files(
    state: &AppState,
    instance: &mut Instance,
    game_dir: &Path,
) -> AppResult<()> {
    if instance.source.format == PackFormat::None {
        return Ok(());
    }
    let archive = instances::ensure_archive(state, instance).await?;
    let old_managed = instance.source.managed_files.clone();
    let new_managed = match instance.source.format {
        PackFormat::Mrpack => crate::mrpack::download_pack_files(state, &archive, game_dir).await?,
        PackFormat::Zip => crate::mrpack::apply_zip_pack(&archive, game_dir).await?,
        PackFormat::None => Vec::new(),
    };

    // Eliminar solo archivos que el modpack gestionaba y que ya no forman
    // parte de la nueva versión. Nunca se tocan mundos, opciones ni logs.
    let new_set: HashSet<&String> = new_managed.iter().collect();
    for old in &old_managed {
        if new_set.contains(old) || is_protected_path(old) {
            continue;
        }
        if let Ok(path) = safe_join(game_dir, old) {
            if path.is_file() {
                let _ = tokio::fs::remove_file(&path).await;
            }
        }
    }
    instance.source.managed_files = new_managed;
    Ok(())
}

fn is_protected_path(relative: &str) -> bool {
    let first = relative
        .replace('\\', "/")
        .split('/')
        .next()
        .unwrap_or_default()
        .to_ascii_lowercase();
    matches!(
        first.as_str(),
        "saves" | "logs" | "screenshots" | "backups" | "options.txt" | "servers.dat"
    )
}

pub async fn update_from_catalog(state: &Arc<AppState>, id: &str) -> AppResult<Instance> {
    let config = state.config().await;
    let mut instance = instances::load_instance(&state.paths, &config, id)?;
    let catalog = state.catalog.read().await.clone();
    let catalog_id = instance
        .source
        .catalog_id
        .clone()
        .ok_or_else(|| AppError::Validation("Esta instancia no proviene del catálogo.".into()))?;
    let entry = catalog
        .entry_for(&catalog_id)
        .ok_or_else(|| AppError::NotFound("El modpack ya no está en el catálogo.".into()))?;
    let latest = entry
        .versions
        .first()
        .ok_or_else(|| AppError::Validation("El modpack no tiene versiones publicadas.".into()))?;
    if instance.source.catalog_version.as_deref() == Some(latest.version.as_str())
        && instance.source.sha256 == latest.sha256
    {
        return Ok(instance);
    }
    if let Some(pid) = state.running_pid(id) {
        return Err(AppError::Message(format!(
            "Cierra Minecraft (PID {pid}) antes de actualizar el modpack."
        )));
    }
    if state.is_installing(id) {
        return Err(AppError::Message("Ya hay una operación en curso.".into()));
    }

    if instance.source.sha256 != latest.sha256 {
        if let Some(local) = instance.source.local_archive.clone() {
            let path = PathBuf::from(&instance.instance_dir).join(local);
            let _ = tokio::fs::remove_file(path).await;
        }
        instance.source.local_archive = None;
    }
    instance.version = latest.version.clone();
    instance.mc_version = latest.minecraft.clone();
    instance.loader = latest.loader;
    instance.loader_version = latest.loader_version.clone();
    instance.source.format = latest.format;
    instance.source.download_url = latest.download_url.clone();
    instance.source.file_name = latest.file_name.clone();
    instance.source.sha256 = latest.sha256.clone();
    instance.source.size = latest.size;
    instance.source.catalog_version = Some(latest.version.clone());
    instance.state = InstanceState::Created;
    instance.updated_at = crate::util::now_rfc3339();
    write_json_atomic(
        &PathBuf::from(&instance.instance_dir).join("instance.json"),
        &instance,
    )?;
    install_instance(state, id, true).await
}

pub async fn ensure_ready(
    state: &Arc<AppState>,
    id: &str,
) -> AppResult<(Instance, version::ResolvedVersion)> {
    let config = state.config().await;
    let mut instance = instances::load_instance(&state.paths, &config, id)?;
    let shared = state.paths.shared_dir(&config);
    let version_ok = instance
        .minecraft_version_id
        .as_deref()
        .map(|v| version::version_json_path(&shared, v).is_file())
        .unwrap_or(false);
    if instance.state != InstanceState::Ready || !version_ok {
        instance = install_instance(state, id, false).await?;
    }
    let version_id = instance
        .minecraft_version_id
        .clone()
        .unwrap_or_else(|| instance.mc_version.clone());
    let resolved = version::resolve_version(&shared, &version_id)?;
    Ok((instance, resolved))
}

fn emit_install(
    state: &AppState,
    id: &str,
    stage: &str,
    message: &str,
    current: u64,
    total: u64,
    percent: f64,
    done: bool,
    error: Option<String>,
) {
    let _ = state.app.emit(
        "install-progress",
        InstallProgress {
            instance_id: id.to_string(),
            stage: stage.to_string(),
            message: message.to_string(),
            current,
            total,
            percent,
            done,
            error,
        },
    );
}
