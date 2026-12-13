use crate::archive::{self, ExtractOptions};
use crate::catalog::{self};
use crate::error::{AppError, AppResult};
use crate::models::{
    AppConfig, CatalogData, CreateInstanceRequest, ImportInstanceRequest, InstallCatalogRequest,
    Instance, InstanceSource, InstanceState, InstanceView, LaunchOverrides, LoaderKind, ModFile,
    PackFormat, PackVersion, UpdateInfo, UpdateInstanceMetadata,
};
use crate::mrpack;
use crate::paths::AppPaths;
use crate::state::AppState;
use crate::util::{
    copy_dir_filtered, dir_size, now_rfc3339, read_json, safe_join, sha256_file, slugify,
    validate_https_url, validate_slug, write_json_atomic,
};
use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use url::Url;

const MAX_ICON_BYTES: usize = 2 * 1024 * 1024;

pub fn instance_dir(paths: &AppPaths, config: &AppConfig, id: &str) -> AppResult<PathBuf> {
    validate_slug(id, "El ID de la instancia")?;
    Ok(paths.instance_dir(config, id))
}

pub fn load_instance(paths: &AppPaths, config: &AppConfig, id: &str) -> AppResult<Instance> {
    let dir = instance_dir(paths, config, id)?;
    load_instance_from_dir(paths, config, &dir)
}

fn load_instance_from_dir(paths: &AppPaths, config: &AppConfig, dir: &Path) -> AppResult<Instance> {
    let metadata = dir.join("instance.json");
    if !metadata.exists() {
        return Err(AppError::NotFound(format!(
            "La instancia {} no tiene instance.json.",
            dir.display()
        )));
    }
    let mut instance: Instance = read_json(&metadata)?;
    validate_slug(&instance.id, "El ID de la instancia")?;
    let dir_name = dir
        .file_name()
        .and_then(|n| n.to_str())
        .unwrap_or_default();
    if instance.id != dir_name {
        return Err(AppError::Validation(format!(
            "El ID de la instancia {} no coincide con su carpeta.",
            instance.id
        )));
    }
    // Las rutas se recalculan siempre: el archivo de metadatos no puede
    // redirigir operaciones de borrado o lanzamiento fuera del gameDir.
    instance.instance_dir = paths.instance_dir(config, &instance.id).to_string_lossy().to_string();
    instance.game_dir = paths
        .instance_game_dir(config, &instance.id)
        .to_string_lossy()
        .to_string();
    Ok(instance)
}

/// Marca como interrumpidas las instalaciones que quedaron a medias cuando la app
/// se cerró. Se ejecuta una sola vez al arrancar, nunca mientras una instalación
/// real está en curso.
pub fn recover_interrupted(paths: &AppPaths, config: &AppConfig) {
    let root = paths.instances_root(config);
    let Ok(entries) = std::fs::read_dir(&root) else {
        return;
    };
    for entry in entries.flatten() {
        if !entry.file_type().map(|t| t.is_dir()).unwrap_or(false) {
            continue;
        }
        let dir = entry.path();
        let mut instance = match load_instance_from_dir(paths, config, &dir) {
            Ok(instance) => instance,
            Err(error) => {
                log::warn!("No se pudo revisar {}: {error}", dir.display());
                continue;
            }
        };
        if instance.state == InstanceState::Installing {
            instance.state = InstanceState::Error;
            instance.last_error = Some(
                "La instalación anterior se interrumpió. Pulsa Reinstalar para completarla.".into(),
            );
            instance.updated_at = now_rfc3339();
            if let Err(error) = write_json_atomic(&dir.join("instance.json"), &instance) {
                log::warn!("No se pudo marcar como interrumpida {}: {error}", dir.display());
            }
        }
    }
}

pub fn save_instance(paths: &AppPaths, instance: &mut Instance) -> AppResult<()> {
    let dir = instance_dir(paths, &config_for_paths(instance), &instance.id)?;
    let _ = dir;
    let path = PathBuf::from(&instance.instance_dir).join("instance.json");
    instance.updated_at = now_rfc3339();
    write_json_atomic(&path, instance)
}

fn config_for_paths(_instance: &Instance) -> AppConfig {
    // `instance_dir` solo necesita el ID y valida el slug; usamos una config
    // vacía porque la ruta real ya está en instance.instance_dir.
    AppConfig::default()
}

pub async fn list_instances(state: &AppState) -> AppResult<Vec<InstanceView>> {
    let config = state.config().await;
    let catalog = state.catalog.read().await.clone();
    let root = state.paths.instances_root(&config);
    let mut views = Vec::new();
    if !root.exists() {
        return Ok(views);
    }
    for entry in std::fs::read_dir(&root)? {
        let Ok(entry) = entry else { continue };
        if !entry.file_type().map(|t| t.is_dir()).unwrap_or(false) {
            continue;
        }
        let id = entry.file_name().to_string_lossy().to_string();
        if validate_slug(&id, "ID").is_err() {
            continue;
        }
        match load_instance_from_dir(&state.paths, &config, &entry.path()) {
            Ok(instance) => {
                let update = update_info(&catalog, &instance);
                let mods_count = list_mods(&instance)
                    .map(|mods| mods.into_iter().filter(|m| m.enabled).count())
                    .unwrap_or(0);
                views.push(InstanceView {
                    instance,
                    update,
                    mods_count,
                });
            }
            Err(error) => {
                log::warn!("Instancia inválida en {}: {error}", entry.path().display());
            }
        }
    }
    views.sort_by(|a, b| {
        b.instance
            .last_played_at
            .cmp(&a.instance.last_played_at)
            .then_with(|| b.instance.created_at.cmp(&a.instance.created_at))
    });
    Ok(views)
}

pub async fn get_view(state: &AppState, id: &str) -> AppResult<InstanceView> {
    let config = state.config().await;
    let instance = load_instance(&state.paths, &config, id)?;
    let catalog = state.catalog.read().await.clone();
    let update = update_info(&catalog, &instance);
    let mods_count = list_mods(&instance)
        .map(|mods| mods.into_iter().filter(|m| m.enabled).count())
        .unwrap_or(0);
    Ok(InstanceView {
        instance,
        update,
        mods_count,
    })
}

async fn unique_instance_id(state: &AppState, config: &AppConfig, name: &str) -> String {
    let base = slugify(name);
    let root = state.paths.instances_root(config);
    for i in 0..1000 {
        let candidate = if i == 0 {
            base.clone()
        } else {
            format!("{base}-{i}")
        };
        if !root.join(&candidate).exists() {
            return candidate;
        }
    }
    format!("{base}-{}", uuid::Uuid::new_v4().simple())
}

pub async fn create(state: &AppState, request: CreateInstanceRequest) -> AppResult<Instance> {
    let config = state.config().await;
    state.paths.ensure_game_dirs(&config)?;
    let name = request.name.trim();
    if name.is_empty() || name.len() > 120 {
        return Err(AppError::Validation(
            "El nombre debe tener entre 1 y 120 caracteres.".into(),
        ));
    }
    let mc_version = validate_mc_version(&request.mc_version)?;
    let loader_version = validate_loader_version(request.loader, request.loader_version)?;
    let icon = validate_icon(request.icon.as_deref())?;
    let id = unique_instance_id(state, &config, name).await;
    let instance_dir = state.paths.instance_dir(&config, &id);
    let game_dir = state.paths.instance_game_dir(&config, &id);
    create_game_structure(&game_dir)?;

    let now = now_rfc3339();
    let instance = Instance {
        id,
        name: name.to_string(),
        description: request.description.trim().to_string(),
        author: "Tú".into(),
        version: "1.0.0".into(),
        mc_version,
        loader: request.loader,
        loader_version,
        minecraft_version_id: None,
        java_major_required: None,
        icon,
        created_at: now.clone(),
        updated_at: now,
        state: InstanceState::Created,
        last_error: None,
        game_dir: game_dir.to_string_lossy().to_string(),
        instance_dir: instance_dir.to_string_lossy().to_string(),
        source: InstanceSource::default(),
        overrides: LaunchOverrides {
            memory_mb: request.memory_mb,
            ..Default::default()
        },
        play_time_seconds: 0,
        last_played_at: None,
        size_bytes: 0,
    };
    write_json_atomic(&instance_dir.join("instance.json"), &instance)?;
    if config.active_instance.is_none() {
        let _ = state
            .mutate_config(|c| c.active_instance = Some(instance.id.clone()))
            .await;
    }
    Ok(instance)
}

pub async fn create_from_catalog(
    state: &AppState,
    request: InstallCatalogRequest,
) -> AppResult<Instance> {
    let data = state.catalog.read().await.clone();
    let entry = data
        .entry_for(&request.modpack_id)
        .ok_or_else(|| AppError::NotFound(format!("Modpack {} no encontrado.", request.modpack_id)))?;
    if entry.retired {
        return Err(AppError::Validation(
            "Este modpack está retirado del catálogo.".into(),
        ));
    }
    let version = match request.version.as_deref() {
        Some(wanted) => entry
            .versions
            .iter()
            .find(|v| v.version == wanted)
            .ok_or_else(|| AppError::NotFound(format!("Versión {wanted} no encontrada.")))?,
        None => entry
            .versions
            .first()
            .ok_or_else(|| AppError::Validation("El modpack no tiene versiones.".into()))?,
    };
    catalog::validate_version(&entry.id, version)?;

    let config = state.config().await;
    state.paths.ensure_game_dirs(&config)?;
    let id = unique_instance_id(state, &config, &entry.name).await;
    let instance_dir = state.paths.instance_dir(&config, &id);
    let game_dir = state.paths.instance_game_dir(&config, &id);
    create_game_structure(&game_dir)?;

    let now = now_rfc3339();
    let instance = Instance {
        id,
        name: entry.name.clone(),
        description: entry.description.clone(),
        author: entry.author.clone(),
        version: version.version.clone(),
        mc_version: version.minecraft.clone(),
        loader: version.loader,
        loader_version: version.loader_version.clone(),
        minecraft_version_id: None,
        java_major_required: None,
        icon: entry.icon.clone(),
        created_at: now.clone(),
        updated_at: now,
        state: InstanceState::Created,
        last_error: None,
        game_dir: game_dir.to_string_lossy().to_string(),
        instance_dir: instance_dir.to_string_lossy().to_string(),
        source: InstanceSource {
            format: version.format,
            catalog_id: Some(entry.id.clone()),
            catalog_version: Some(version.version.clone()),
            download_url: version.download_url.clone(),
            file_name: version.file_name.clone(),
            sha256: version.sha256.clone(),
            size: version.size,
            local_archive: None,
            managed_files: Vec::new(),
        },
        overrides: LaunchOverrides::default(),
        play_time_seconds: 0,
        last_played_at: None,
        size_bytes: 0,
    };
    write_json_atomic(&instance_dir.join("instance.json"), &instance)?;
    if config.active_instance.is_none() {
        let _ = state
            .mutate_config(|c| c.active_instance = Some(instance.id.clone()))
            .await;
    }
    Ok(instance)
}

pub async fn import(state: &AppState, request: ImportInstanceRequest) -> AppResult<Instance> {
    let source = PathBuf::from(request.source_path.trim());
    if !source.is_file() {
        return Err(AppError::Validation(
            "El archivo seleccionado no existe.".into(),
        ));
    }
    let format = mrpack::format_for_extension(&source)?;
    let file_name = mrpack::safe_pack_file_name(
        source
            .file_name()
            .and_then(|n| n.to_str())
            .ok_or_else(|| AppError::Validation("Nombre de archivo inválido.".into()))?,
    )?;

    let mut metadata = match format {
        PackFormat::Mrpack => mrpack::metadata_from_archive(&source)?,
        PackFormat::Zip => {
            // Si el ZIP fue exportado por RustCraft, contiene instance.json.
            if let Some(meta) = read_instance_json_from_zip(&source)? {
                meta
            } else {
                let mc = request
                    .mc_version
                    .clone()
                    .ok_or_else(|| {
                        AppError::Validation(
                            "Para importar un ZIP genérico indica la versión de Minecraft.".into(),
                        )
                    })?;
                mrpack::PackMetadata {
                    name: request
                        .name
                        .clone()
                        .unwrap_or_else(|| "Modpack importado".into()),
                    summary: request.description.clone().unwrap_or_default(),
                    version: request.version.clone().unwrap_or_else(|| "1.0.0".into()),
                    mc_version: mc,
                    loader: request.loader.unwrap_or_default(),
                    loader_version: request.loader_version.clone(),
                }
            }
        }
        PackFormat::None => unreachable!(),
    };

    if let Some(name) = request.name.as_deref().filter(|n| !n.trim().is_empty()) {
        metadata.name = name.trim().to_string();
    }
    if let Some(description) = request.description.as_deref() {
        metadata.summary = description.trim().to_string();
    }
    if let Some(author) = request.author.as_deref().filter(|a| !a.trim().is_empty()) {
        // El autor se conserva en la descripción del perfil si el paquete ya lo trae.
        if metadata.summary.is_empty() {
            metadata.summary = format!("Importado por {author}");
        }
    }
    if let Some(version) = request.version.as_deref().filter(|v| !v.trim().is_empty()) {
        metadata.version = version.trim().to_string();
    }
    if let Some(mc) = request.mc_version.as_deref().filter(|m| !m.trim().is_empty()) {
        metadata.mc_version = mc.trim().to_string();
    }
    if let Some(loader) = request.loader {
        metadata.loader = loader;
    }
    if let Some(loader_version) = request.loader_version.as_deref() {
        metadata.loader_version = Some(loader_version.trim().to_string());
    }

    let config = state.config().await;
    state.paths.ensure_game_dirs(&config)?;
    let id = unique_instance_id(state, &config, &metadata.name).await;
    let instance_dir = state.paths.instance_dir(&config, &id);
    let game_dir = state.paths.instance_game_dir(&config, &id);
    create_game_structure(&game_dir)?;
    let pack_dir = instance_dir.join("pack");
    std::fs::create_dir_all(&pack_dir)?;
    let archive_name = format!("source.{}", if format == PackFormat::Mrpack { "mrpack" } else { "zip" });
    let archive_dest = pack_dir.join(&archive_name);
    tokio::fs::copy(&source, &archive_dest).await?;
    let (sha256, size) = sha256_file(&archive_dest).await?;

    let now = now_rfc3339();
    let instance = Instance {
        id,
        name: metadata.name,
        description: metadata.summary,
        author: request.author.unwrap_or_else(|| "Importado".into()),
        version: metadata.version,
        mc_version: validate_mc_version(&metadata.mc_version)?,
        loader: metadata.loader,
        loader_version: validate_loader_version(metadata.loader, metadata.loader_version)?,
        minecraft_version_id: None,
        java_major_required: None,
        icon: None,
        created_at: now.clone(),
        updated_at: now,
        state: InstanceState::Created,
        last_error: None,
        game_dir: game_dir.to_string_lossy().to_string(),
        instance_dir: instance_dir.to_string_lossy().to_string(),
        source: InstanceSource {
            format,
            catalog_id: None,
            catalog_version: None,
            download_url: None,
            file_name: Some(file_name),
            sha256: Some(sha256),
            size: Some(size),
            local_archive: Some(format!("pack/{archive_name}")),
            managed_files: Vec::new(),
        },
        overrides: LaunchOverrides::default(),
        play_time_seconds: 0,
        last_played_at: None,
        size_bytes: 0,
    };
    write_json_atomic(&instance_dir.join("instance.json"), &instance)?;
    if config.active_instance.is_none() {
        let _ = state
            .mutate_config(|c| c.active_instance = Some(instance.id.clone()))
            .await;
    }
    Ok(instance)
}

fn read_instance_json_from_zip(path: &Path) -> AppResult<Option<mrpack::PackMetadata>> {
    let file = std::fs::File::open(path)?;
    let mut zip = zip::ZipArchive::new(file)?;
    let mut found = None;
    for i in 0..zip.len() {
        let entry = zip.by_index(i)?;
        if entry.name().eq_ignore_ascii_case("instance.json") {
            found = Some(i);
            break;
        }
    }
    let Some(index) = found else {
        return Ok(None);
    };
    let entry = zip.by_index(index)?;
    if entry.size() > 1024 * 1024 {
        return Err(AppError::Validation(
            "instance.json del ZIP es demasiado grande.".into(),
        ));
    }
    let mut bytes = Vec::new();
    use std::io::Read;
    entry.take(1024 * 1024 + 1).read_to_end(&mut bytes)?;
    let instance: Instance = serde_json::from_slice(&bytes)?;
    Ok(Some(mrpack::PackMetadata {
        name: instance.name,
        summary: instance.description,
        version: instance.version,
        mc_version: instance.mc_version,
        loader: instance.loader,
        loader_version: instance.loader_version,
    }))
}

fn create_game_structure(game_dir: &Path) -> AppResult<()> {
    for folder in ["mods", "config", "saves", "resourcepacks", "shaderpacks", "logs"] {
        std::fs::create_dir_all(game_dir.join(folder))?;
    }
    Ok(())
}

pub async fn update_metadata(
    state: &AppState,
    id: &str,
    patch: UpdateInstanceMetadata,
) -> AppResult<Instance> {
    let config = state.config().await;
    let mut instance = load_instance(&state.paths, &config, id)?;
    if let Some(name) = patch.name {
        let name = name.trim().to_string();
        if name.is_empty() || name.len() > 120 {
            return Err(AppError::Validation("Nombre no válido.".into()));
        }
        instance.name = name;
    }
    if let Some(description) = patch.description {
        instance.description = description.chars().take(20_000).collect();
    }
    if let Some(author) = patch.author {
        instance.author = author.chars().take(120).collect();
    }
    if let Some(version) = patch.version {
        if version.trim().is_empty() || version.len() > 64 {
            return Err(AppError::Validation("Versión no válida.".into()));
        }
        instance.version = version.trim().to_string();
    }
    if let Some(icon) = patch.icon {
        instance.icon = validate_icon(Some(&icon))?;
    }
    if let Some(memory) = patch.memory_mb {
        instance.overrides.memory_mb = Some(memory.clamp(512, 65536));
    }
    if let Some(path) = patch.java_path {
        instance.overrides.java_path = if path.trim().is_empty() { None } else { Some(path) };
    }
    if let Some(args) = patch.jvm_args {
        instance.overrides.jvm_args = if args.trim().is_empty() { None } else { Some(args) };
    }
    if let Some(width) = patch.width {
        instance.overrides.width = Some(width.clamp(640, 7680));
    }
    if let Some(height) = patch.height {
        instance.overrides.height = Some(height.clamp(480, 4320));
    }
    if let Some(fullscreen) = patch.fullscreen {
        instance.overrides.fullscreen = Some(fullscreen);
    }
    write_json_atomic(&PathBuf::from(&instance.instance_dir).join("instance.json"), &instance)?;
    Ok(instance)
}

pub async fn duplicate(state: &AppState, id: &str, new_name: Option<String>) -> AppResult<Instance> {
    let config = state.config().await;
    let original = load_instance(&state.paths, &config, id)?;
    let name = new_name
        .filter(|n| !n.trim().is_empty())
        .unwrap_or_else(|| format!("{} (copia)", original.name));
    let new_id = unique_instance_id(state, &config, &name).await;
    let new_dir = state.paths.instance_dir(&config, &new_id);
    let new_game = state.paths.instance_game_dir(&config, &new_id);
    std::fs::create_dir_all(&new_game)?;
    copy_dir_filtered(
        &PathBuf::from(&original.game_dir),
        &new_game,
        &["saves", "logs", "screenshots", "backups"],
    )?;
    create_game_structure(&new_game)?;

    let mut copy = original.clone();
    copy.id = new_id.clone();
    copy.name = name.trim().to_string();
    copy.created_at = now_rfc3339();
    copy.updated_at = copy.created_at.clone();
    copy.instance_dir = new_dir.to_string_lossy().to_string();
    copy.game_dir = new_game.to_string_lossy().to_string();
    copy.last_played_at = None;
    copy.play_time_seconds = 0;

    // Copiamos el archivo fuente local, si existe.
    if let Some(local) = original.source.local_archive.clone() {
        let source = PathBuf::from(&original.instance_dir).join(&local);
        if source.exists() {
            let target = new_dir.join(&local);
            if let Some(parent) = target.parent() {
                std::fs::create_dir_all(parent)?;
            }
            std::fs::copy(&source, &target)?;
            copy.source.local_archive = Some(local);
        } else {
            copy.source.local_archive = None;
        }
    }
    write_json_atomic(&new_dir.join("instance.json"), &copy)?;
    Ok(copy)
}

pub async fn delete(state: &AppState, id: &str) -> AppResult<()> {
    let config = state.config().await;
    let dir = instance_dir(&state.paths, &config, id)?;
    if dir.exists() {
        tokio::fs::remove_dir_all(&dir).await?;
    }
    if config.active_instance.as_deref() == Some(id) {
        let _ = state
            .mutate_config(|c| c.active_instance = None)
            .await;
    }
    Ok(())
}

pub async fn set_active(state: &AppState, id: &str) -> AppResult<()> {
    let config = state.config().await;
    load_instance(&state.paths, &config, id)?;
    state
        .mutate_config(|c| c.active_instance = Some(id.to_string()))
        .await?;
    Ok(())
}

pub fn list_mods(instance: &Instance) -> AppResult<Vec<ModFile>> {
    let mods_dir = PathBuf::from(&instance.game_dir).join("mods");
    if !mods_dir.exists() {
        return Ok(Vec::new());
    }
    let mut out = Vec::new();
    for entry in walkdir::WalkDir::new(&mods_dir)
        .max_depth(4)
        .follow_links(false)
        .into_iter()
        .filter_map(Result::ok)
    {
        if !entry.file_type().is_file() {
            continue;
        }
        let name = entry.file_name().to_string_lossy().to_string();
        let enabled = name.ends_with(".jar");
        let disabled = name.ends_with(".jar.disabled") || name.ends_with(".disabled");
        if !enabled && !disabled {
            continue;
        }
        let rel = entry
            .path()
            .strip_prefix(&mods_dir)
            .map(|p| p.to_string_lossy().replace('\\', "/"))
            .unwrap_or_else(|_| name.clone());
        let meta = entry.metadata().ok();
        out.push(ModFile {
            name,
            relative_path: rel,
            enabled,
            size: meta.as_ref().map(|m| m.len()).unwrap_or(0),
            modified_at: meta
                .and_then(|m| m.modified().ok())
                .map(|t| chrono::DateTime::<chrono::Utc>::from(t).to_rfc3339())
                .unwrap_or_default(),
        });
    }
    out.sort_by(|a, b| a.name.to_lowercase().cmp(&b.name.to_lowercase()));
    Ok(out)
}

pub async fn toggle_mod(state: &AppState, id: &str, relative_path: &str, enabled: bool) -> AppResult<()> {
    let config = state.config().await;
    let instance = load_instance(&state.paths, &config, id)?;
    let mods_dir = PathBuf::from(&instance.game_dir).join("mods");
    let file = safe_join(&mods_dir, relative_path)?;
    if !file.is_file() {
        return Err(AppError::NotFound("El mod no existe.".into()));
    }
    let name = file
        .file_name()
        .and_then(|n| n.to_str())
        .ok_or_else(|| AppError::Validation("Nombre de mod inválido.".into()))?;
    let target_name = if enabled {
        if name.ends_with(".jar.disabled") {
            name.trim_end_matches(".disabled").to_string()
        } else if name.ends_with(".disabled") && !name.ends_with(".jar") {
            name.trim_end_matches(".disabled").to_string()
        } else {
            return Ok(());
        }
    } else if name.ends_with(".jar") {
        format!("{name}.disabled")
    } else {
        return Ok(());
    };
    let target = file.with_file_name(target_name);
    safe_join(&mods_dir, &target.file_name().unwrap().to_string_lossy())?;
    if target.exists() {
        return Err(AppError::Validation(
            "Ya existe un archivo con el nombre alternativo.".into(),
        ));
    }
    tokio::fs::rename(&file, &target).await?;
    Ok(())
}

pub async fn delete_mod(state: &AppState, id: &str, relative_path: &str) -> AppResult<()> {
    let config = state.config().await;
    let instance = load_instance(&state.paths, &config, id)?;
    let mods_dir = PathBuf::from(&instance.game_dir).join("mods");
    let file = safe_join(&mods_dir, relative_path)?;
    if !file.is_file() {
        return Err(AppError::NotFound("El mod no existe.".into()));
    }
    tokio::fs::remove_file(&file).await?;
    Ok(())
}

pub async fn add_mod(state: &AppState, id: &str, source_path: &str) -> AppResult<()> {
    let config = state.config().await;
    let instance = load_instance(&state.paths, &config, id)?;
    let source = PathBuf::from(source_path);
    if !source.is_file() {
        return Err(AppError::Validation("El mod seleccionado no existe.".into()));
    }
    let original = source
        .file_name()
        .and_then(|n| n.to_str())
        .ok_or_else(|| AppError::Validation("Nombre de mod inválido.".into()))?;
    let name = crate::util::sanitize_file_name(original)?;
    let mods_dir = PathBuf::from(&instance.game_dir).join("mods");
    std::fs::create_dir_all(&mods_dir)?;
    let mut target = mods_dir.join(&name);
    let mut i = 2;
    while target.exists() {
        let stem = Path::new(&name)
            .file_stem()
            .map(|s| s.to_string_lossy().to_string())
            .unwrap_or_else(|| name.clone());
        let ext = Path::new(&name)
            .extension()
            .map(|s| format!(".{}", s.to_string_lossy()))
            .unwrap_or_default();
        target = mods_dir.join(format!("{stem}-{i}{ext}"));
        i += 1;
    }
    tokio::fs::copy(&source, &target).await?;
    Ok(())
}

pub async fn ensure_archive(state: &AppState, instance: &mut Instance) -> AppResult<PathBuf> {
    if let Some(local) = instance.source.local_archive.clone() {
        let path = PathBuf::from(&instance.instance_dir).join(&local);
        if path.is_file() {
            return Ok(path);
        }
    }
    let url = instance.source.download_url.clone().ok_or_else(|| {
        AppError::Validation("Esta instancia no tiene un archivo de modpack descargable.".into())
    })?;
    validate_https_url(&url, "La descarga del modpack")?;
    let file_name = instance
        .source
        .file_name
        .clone()
        .filter(|n| !n.is_empty())
        .unwrap_or_else(|| {
            format!(
                "pack.{}",
                if instance.source.format == PackFormat::Mrpack { "mrpack" } else { "zip" }
            )
        });
    let file_name = mrpack::safe_pack_file_name(&file_name)?;
    let pack_dir = PathBuf::from(&instance.instance_dir).join("pack");
    let dest = pack_dir.join(&file_name);
    let spec = crate::download::DownloadSpec::new(
        format!("pack:{}", instance.id),
        file_name.clone(),
        url,
        dest.clone(),
    )
    .sha256(instance.source.sha256.clone())
    .size(instance.source.size);
    state.downloads.download_file(spec).await?;
    instance.source.local_archive = Some(format!("pack/{file_name}"));
    Ok(dest)
}

pub async fn export(
    state: &AppState,
    id: &str,
    format: &str,
    destination: &str,
) -> AppResult<String> {
    let config = state.config().await;
    let instance = load_instance(&state.paths, &config, id)?;
    let dest = PathBuf::from(destination);
    if dest.as_os_str().is_empty() {
        return Err(AppError::Validation("Destino de exportación vacío.".into()));
    }
    let format = format.to_ascii_lowercase();
    let (dest, prefix, extra) = if format == "mrpack" {
        let mut dest = dest;
        if dest.extension().and_then(|e| e.to_str()) != Some("mrpack") {
            dest.set_extension("mrpack");
        }
        let index = serde_json::json!({
            "formatVersion": 1,
            "game": "minecraft",
            "versionId": instance.version,
            "name": instance.name,
            "summary": instance.description,
            "files": [],
            "dependencies": dependencies_for(&instance),
        });
        let bytes = serde_json::to_vec_pretty(&index)?;
        (dest, Some("overrides"), vec![("modrinth.index.json".to_string(), bytes)])
    } else {
        let mut dest = dest;
        if dest.extension().and_then(|e| e.to_str()) != Some("zip") {
            dest.set_extension("zip");
        }
        let bytes = serde_json::to_vec_pretty(&instance)?;
        (dest, Some("game"), vec![("instance.json".to_string(), bytes)])
    };
    let game_dir = PathBuf::from(&instance.game_dir);
    let dest_for_zip = dest.clone();
    tokio::task::spawn_blocking(move || {
        archive::write_zip(
            &dest_for_zip,
            &game_dir,
            prefix,
            &["saves", "logs", "screenshots", "backups"],
            &extra,
        )
    })
    .await
    .map_err(|e| AppError::Message(format!("La exportación se interrumpió: {e}")))??;
    Ok(dest.to_string_lossy().to_string())
}

fn dependencies_for(instance: &Instance) -> HashMap<String, String> {
    let mut map = HashMap::new();
    map.insert("minecraft".into(), instance.mc_version.clone());
    if let Some(key) = mrpack::loader_dependency_key(instance.loader) {
        if let Some(version) = &instance.loader_version {
            map.insert(key.into(), version.clone());
        }
    }
    map
}

pub fn update_info(catalog: &CatalogData, instance: &Instance) -> Option<UpdateInfo> {
    let catalog_id = instance.source.catalog_id.as_deref()?;
    let entry = catalog.entry_for(catalog_id)?;
    if entry.retired {
        return None;
    }
    let latest = entry.versions.first()?;
    let current_version = instance.source.catalog_version.as_deref().unwrap_or(&instance.version);
    let version_changed = latest.version != current_version;
    let hash_changed = latest.sha256.as_deref() != instance.source.sha256.as_deref()
        && (latest.format != PackFormat::None || instance.source.format != PackFormat::None);
    if !version_changed && !hash_changed {
        return None;
    }
    if crate::util::is_version_newer(current_version, &latest.version) {
        return None;
    }
    Some(UpdateInfo {
        latest_version: latest.version.clone(),
        latest_mc: latest.minecraft.clone(),
        latest_loader: latest.loader,
        latest_loader_version: latest.loader_version.clone(),
        changelog: latest.changelog.clone(),
        released_at: latest.released_at.clone(),
        sha256: latest.sha256.clone(),
        size: latest.size,
    })
}

pub fn find_catalog_version<'a>(
    catalog: &'a CatalogData,
    catalog_id: &str,
    version: &str,
) -> Option<(&'a crate::models::CatalogEntry, &'a PackVersion)> {
    let entry = catalog.entry_for(catalog_id)?;
    let version = entry.versions.iter().find(|v| v.version == version)?;
    Some((entry, version))
}

pub fn validate_mc_version(value: &str) -> AppResult<String> {
    let value = value.trim();
    if value.is_empty()
        || value.len() > 64
        || value.contains('/')
        || value.contains('\\')
        || value.contains(':')
        || value.contains("..")
        || value.chars().any(|c| c.is_control())
    {
        return Err(AppError::Validation(
            "La versión de Minecraft no es válida.".into(),
        ));
    }
    Ok(value.to_string())
}

pub fn validate_loader_version(
    loader: LoaderKind,
    value: Option<String>,
) -> AppResult<Option<String>> {
    let value = value
        .map(|v| v.trim().to_string())
        .filter(|v| !v.is_empty());
    if let Some(version) = &value {
        if version.len() > 64
            || version.contains('/')
            || version.contains('\\')
            || version.contains(':')
            || version.contains("..")
            || version.chars().any(|c| c.is_control())
        {
            return Err(AppError::Validation(
                "La versión del loader no es válida.".into(),
            ));
        }
    }
    if loader != LoaderKind::Vanilla && value.is_none() {
        // Se resolverá automáticamente al instalar.
        return Ok(None);
    }
    Ok(value)
}

pub fn validate_icon(icon: Option<&str>) -> AppResult<Option<String>> {
    let Some(icon) = icon.map(str::trim).filter(|i| !i.is_empty()) else {
        return Ok(None);
    };
    if icon.starts_with("data:image/") {
        if icon.len() > MAX_ICON_BYTES * 4 / 3 {
            return Err(AppError::Validation(
                "La imagen del perfil es demasiado grande.".into(),
            ));
        }
        let valid = ["data:image/png", "data:image/jpeg", "data:image/webp", "data:image/svg+xml"];
        if !valid.iter().any(|p| icon.starts_with(p)) {
            return Err(AppError::Validation(
                "Formato de imagen no admitido (PNG, JPEG, WebP o SVG).".into(),
            ));
        }
        return Ok(Some(icon.to_string()));
    }
    let parsed = Url::parse(icon)?;
    if parsed.scheme() != "https" {
        return Err(AppError::Validation(
            "La imagen debe usar HTTPS o ser un data URL.".into(),
        ));
    }
    Ok(Some(icon.to_string()))
}

pub fn instance_size(instance: &Instance) -> u64 {
    let game = PathBuf::from(&instance.game_dir);
    dir_size(&game)
}

pub async fn refresh_instance_size(state: &AppState, id: &str) -> AppResult<u64> {
    let config = state.config().await;
    let mut instance = load_instance(&state.paths, &config, id)?;
    let size = instance_size(&instance);
    instance.size_bytes = size;
    write_json_atomic(&PathBuf::from(&instance.instance_dir).join("instance.json"), &instance)?;
    Ok(size)
}

/// Extrae overrides de un ZIP simple durante la importación/actualización.
pub async fn apply_zip_archive(state: &AppState, id: &str, archive_path: &Path) -> AppResult<Vec<String>> {
    let config = state.config().await;
    let instance = load_instance(&state.paths, &config, id)?;
    let game_dir = PathBuf::from(&instance.game_dir);
    let strip_top = archive::detect_single_root(archive_path)?;
    let options = ExtractOptions {
        strip_top,
        ..ExtractOptions::default().with_protection()
    };
    archive::extract_zip_async(archive_path.to_path_buf(), game_dir, options).await
}

pub fn with_file_lock<T>(_state: &Arc<AppState>) -> T {
    unreachable!("marcador no utilizado")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn validates_mc_version() {
        assert!(validate_mc_version("1.21.1").is_ok());
        assert!(validate_mc_version("../evil").is_err());
        assert!(validate_mc_version("").is_err());
    }
}
