use crate::accounts;
use crate::auth;
use crate::catalog;
use crate::error::{AppError, AppResult};
use crate::github;
use crate::instances;
use crate::java;
use crate::minecraft;
use crate::models::{
    AccountsState, AppConfig, Bootstrap, CatalogData, CatalogEntry, CreateInstanceRequest,
    DeviceCode, GithubStatus, HashResult, ImportInstanceRequest, InstallCatalogRequest,
    InstalledVersion, InstanceView, JavaRuntime, MinecraftVersion, ModFile, PublishRequest,
    PublishResult, UpdateCheck, UpdateInstanceMetadata,
};
use crate::state::AppState;
use crate::util::{validate_https_url, validate_slug};
use std::path::PathBuf;
use std::sync::Arc;
use tauri::State;

type SharedState<'a> = State<'a, Arc<AppState>>;

#[tauri::command]
pub async fn get_bootstrap(state: SharedState<'_>) -> AppResult<Bootstrap> {
    // Migra (una sola vez) el token de la versión anterior con un tiempo máximo de espera.
    let _ = tokio::time::timeout(
        std::time::Duration::from_secs(10),
        auth::migrate_legacy_session(&state),
    )
    .await;
    let config = state.config().await;
    let instances = instances::list_instances(&state).await?;
    let account = state.account().await;
    let accounts = accounts::list(&state).await;
    let catalog = state.catalog.read().await.clone();
    Ok(Bootstrap {
        app_version: env!("CARGO_PKG_VERSION").to_string(),
        defaults: crate::models::Defaults {
            memory_mb: 4096,
            min_memory_mb: 1024,
            width: 1280,
            height: 720,
            fullscreen: false,
            jvm_args: String::new(),
        },
        paths: state.paths.info(&config),
        config,
        catalog,
        instances,
        account,
        accounts,
    })
}

#[tauri::command]
pub async fn get_config(state: SharedState<'_>) -> AppResult<AppConfig> {
    Ok(state.config().await)
}

#[tauri::command]
pub async fn save_config(state: SharedState<'_>, mut config: AppConfig) -> AppResult<AppConfig> {
    // Las cuentas solo se modifican con los comandos `accounts_*`: una copia
    // desactualizada de la interfaz nunca debe sobrescribirlas.
    {
        let current = state.config().await;
        config.accounts = current.accounts;
        config.active_account = current.active_account;
    }
    if config.game_dir.trim().is_empty() {
        config.game_dir = state
            .paths
            .default_game_dir()
            .to_string_lossy()
            .to_string();
    }
    let game_dir = PathBuf::from(config.game_dir.trim());
    if !game_dir.is_absolute() {
        return Err(AppError::Validation(
            "El directorio del juego debe ser una ruta absoluta.".into(),
        ));
    }
    std::fs::create_dir_all(&game_dir)?;
    if !config.catalog_url.trim().is_empty() {
        validate_https_url(&config.catalog_url, "La URL del catálogo")?;
    }
    if !config.github.owner.is_empty() || !config.github.repo.is_empty() {
        if config.github.owner.trim().is_empty() || config.github.repo.trim().is_empty() {
            return Err(AppError::Validation(
                "Propietario y repositorio de GitHub deben indicarse juntos.".into(),
            ));
        }
        crate::util::safe_relative_path(&config.github.catalog_path)?;
    }
    if !config.updates_repo.trim().is_empty() {
        let parts: Vec<&str> = config.updates_repo.split('/').collect();
        if parts.len() != 2 || parts.iter().any(|p| p.trim().is_empty()) {
            return Err(AppError::Validation(
                "El repositorio de actualizaciones debe usar el formato propietario/repositorio."
                    .into(),
            ));
        }
    }
    if config.jvm_args.len() > 4096 {
        return Err(AppError::Validation(
            "Los argumentos JVM son demasiado largos.".into(),
        ));
    }
    if config.github.owner.is_empty() && !config.catalog_url.trim().is_empty() {
        config.github.branch = config.github.branch.trim().to_string();
    }
    let saved = state.save_config(&config).await?;
    state.paths.ensure_game_dirs(&saved)?;
    Ok(saved)
}

#[tauri::command]
pub async fn set_active_instance(state: SharedState<'_>, id: String) -> AppResult<()> {
    instances::set_active(&state, &id).await
}

// ---------------------------------------------------------------------------
// Catálogo
// ---------------------------------------------------------------------------

#[tauri::command]
pub async fn catalog_get(state: SharedState<'_>) -> AppResult<CatalogData> {
    Ok(state.catalog.read().await.clone())
}

#[tauri::command]
pub async fn catalog_refresh(state: SharedState<'_>) -> AppResult<CatalogData> {
    let config = state.config().await;
    let data = catalog::refresh(&state.http, &config, &state.paths).await?;
    state.set_catalog(data.clone()).await;
    let _ = state
        .mutate_config(|c| c.last_catalog_check = Some(crate::util::now_rfc3339()))
        .await;
    Ok(data)
}

#[tauri::command]
pub async fn catalog_validate_entry(entry: CatalogEntry) -> AppResult<()> {
    catalog::validate_entry(&entry)
}

// ---------------------------------------------------------------------------
// Instancias
// ---------------------------------------------------------------------------

#[tauri::command]
pub async fn instance_list(state: SharedState<'_>) -> AppResult<Vec<InstanceView>> {
    instances::list_instances(&state).await
}

#[tauri::command]
pub async fn instance_get(state: SharedState<'_>, id: String) -> AppResult<InstanceView> {
    instances::get_view(&state, &id).await
}

#[tauri::command]
pub async fn instance_create(
    state: SharedState<'_>,
    request: CreateInstanceRequest,
) -> AppResult<InstanceView> {
    let instance = instances::create(&state, request).await?;
    instances::get_view(&state, &instance.id).await
}

#[tauri::command]
pub async fn instance_create_from_catalog(
    state: SharedState<'_>,
    request: InstallCatalogRequest,
) -> AppResult<InstanceView> {
    let instance = instances::create_from_catalog(&state, request).await?;
    instances::get_view(&state, &instance.id).await
}

#[tauri::command]
pub async fn instance_import(
    state: SharedState<'_>,
    request: ImportInstanceRequest,
) -> AppResult<InstanceView> {
    let instance = instances::import(&state, request).await?;
    instances::get_view(&state, &instance.id).await
}

#[tauri::command]
pub async fn instance_update_metadata(
    state: SharedState<'_>,
    id: String,
    patch: UpdateInstanceMetadata,
) -> AppResult<InstanceView> {
    let instance = instances::update_metadata(&state, &id, patch).await?;
    instances::get_view(&state, &instance.id).await
}

#[tauri::command]
pub async fn instance_duplicate(
    state: SharedState<'_>,
    id: String,
    name: Option<String>,
) -> AppResult<InstanceView> {
    let instance = instances::duplicate(&state, &id, name).await?;
    instances::get_view(&state, &instance.id).await
}

#[tauri::command]
pub async fn instance_delete(state: SharedState<'_>, id: String) -> AppResult<()> {
    if let Some(pid) = state.running_pid(&id) {
        return Err(AppError::Message(format!(
            "Cierra Minecraft (PID {pid}) antes de eliminar el perfil."
        )));
    }
    if state.is_installing(&id) {
        return Err(AppError::Message(
            "Espera a que termine la instalación antes de eliminar el perfil.".into(),
        ));
    }
    instances::delete(&state, &id).await
}

#[tauri::command]
pub async fn instance_install(state: SharedState<'_>, id: String) -> AppResult<InstanceView> {
    crate::minecraft::install::install_instance(&state, &id, false).await?;
    instances::get_view(&state, &id).await
}

#[tauri::command]
pub async fn instance_update(state: SharedState<'_>, id: String) -> AppResult<InstanceView> {
    crate::minecraft::install::update_from_catalog(&state, &id).await?;
    instances::get_view(&state, &id).await
}

#[tauri::command]
pub async fn instance_launch(state: SharedState<'_>, id: String) -> AppResult<u32> {
    crate::minecraft::launch::launch_instance(&state, &id).await
}

#[tauri::command]
pub async fn instance_stop(state: SharedState<'_>, id: String) -> AppResult<()> {
    crate::minecraft::launch::stop_instance(&state, &id).await
}

#[tauri::command]
pub async fn instance_mods(state: SharedState<'_>, id: String) -> AppResult<Vec<ModFile>> {
    let config = state.config().await;
    let instance = instances::load_instance(&state.paths, &config, &id)?;
    instances::list_mods(&instance)
}

#[tauri::command]
pub async fn instance_mod_toggle(
    state: SharedState<'_>,
    id: String,
    relative_path: String,
    enabled: bool,
) -> AppResult<Vec<ModFile>> {
    instances::toggle_mod(&state, &id, &relative_path, enabled).await?;
    instance_mods(state, id).await
}

#[tauri::command]
pub async fn instance_mod_delete(
    state: SharedState<'_>,
    id: String,
    relative_path: String,
) -> AppResult<Vec<ModFile>> {
    instances::delete_mod(&state, &id, &relative_path).await?;
    instance_mods(state, id).await
}

#[tauri::command]
pub async fn instance_mod_add(
    state: SharedState<'_>,
    id: String,
    source_path: String,
) -> AppResult<Vec<ModFile>> {
    instances::add_mod(&state, &id, &source_path).await?;
    instance_mods(state, id).await
}

#[tauri::command]
pub async fn instance_export(
    state: SharedState<'_>,
    id: String,
    format: String,
    destination: String,
) -> AppResult<String> {
    instances::export(&state, &id, &format, &destination).await
}

#[tauri::command]
pub async fn instance_refresh_size(state: SharedState<'_>, id: String) -> AppResult<u64> {
    instances::refresh_instance_size(&state, &id).await
}

// ---------------------------------------------------------------------------
// Minecraft / Java
// ---------------------------------------------------------------------------

#[tauri::command]
pub async fn minecraft_versions(
    state: SharedState<'_>,
    force: Option<bool>,
) -> AppResult<Vec<MinecraftVersion>> {
    let config = state.config().await;
    minecraft::list_versions(&state, config.show_snapshots, force.unwrap_or(false)).await
}

#[tauri::command]
pub async fn java_detect(state: SharedState<'_>) -> AppResult<Vec<JavaRuntime>> {
    Ok(java::detect_all(&state)
        .await
        .into_iter()
        .map(|j| j.to_runtime())
        .collect())
}

#[tauri::command]
pub async fn java_probe(path: String) -> AppResult<JavaRuntime> {
    let mut info = java::probe_java(&PathBuf::from(path)).await?;
    info.managed = false;
    Ok(info.to_runtime())
}

#[tauri::command]
pub async fn java_install(state: SharedState<'_>, major: u32) -> AppResult<JavaRuntime> {
    let mut info = java::install_temurin(&state, major).await?;
    info.managed = true;
    Ok(info.to_runtime())
}

// ---------------------------------------------------------------------------
// Autenticación
// ---------------------------------------------------------------------------

#[tauri::command]
pub async fn accounts_list(state: SharedState<'_>) -> AppResult<AccountsState> {
    Ok(accounts::list(&state).await)
}

#[tauri::command]
pub async fn accounts_add_offline(
    state: SharedState<'_>,
    username: String,
) -> AppResult<AccountsState> {
    accounts::add_offline(&state, &username).await
}

#[tauri::command]
pub async fn accounts_rename_offline(
    state: SharedState<'_>,
    id: String,
    username: String,
) -> AppResult<AccountsState> {
    accounts::rename_offline(&state, &id, &username).await
}

#[tauri::command]
pub async fn accounts_set_active(state: SharedState<'_>, id: String) -> AppResult<AccountsState> {
    accounts::set_active(&state, &id).await
}

#[tauri::command]
pub async fn accounts_remove(state: SharedState<'_>, id: String) -> AppResult<AccountsState> {
    accounts::remove(&state, &id).await
}

#[tauri::command]
pub async fn auth_start(state: SharedState<'_>) -> AppResult<DeviceCode> {
    auth::start_device_flow(&state).await
}

#[tauri::command]
pub async fn auth_complete(
    state: SharedState<'_>,
    device_code: String,
) -> AppResult<AccountsState> {
    auth::complete_device_flow(&state, &device_code).await
}

// ---------------------------------------------------------------------------
// GitHub / administración
// ---------------------------------------------------------------------------

#[tauri::command]
pub async fn github_status(state: SharedState<'_>) -> AppResult<GithubStatus> {
    Ok(github::status(&state).await)
}

#[tauri::command]
pub async fn github_connect(state: SharedState<'_>, token: String) -> AppResult<GithubStatus> {
    github::connect(&state, &token).await
}

#[tauri::command]
pub async fn github_disconnect(state: SharedState<'_>) -> AppResult<GithubStatus> {
    github::disconnect(&state).await
}

#[tauri::command]
pub async fn github_update_config(
    state: SharedState<'_>,
    owner: String,
    repo: String,
    branch: String,
    catalog_path: String,
) -> AppResult<GithubStatus> {
    github::update_config(&state, owner, repo, branch, catalog_path).await
}

#[tauri::command]
pub async fn catalog_publish(
    state: SharedState<'_>,
    request: PublishRequest,
) -> AppResult<PublishResult> {
    github::publish(&state, request).await
}

#[tauri::command]
pub async fn catalog_set_retired(
    state: SharedState<'_>,
    id: String,
    retired: bool,
) -> AppResult<PublishResult> {
    validate_slug(&id, "El ID del modpack")?;
    github::set_retired(&state, &id, retired).await
}

#[tauri::command]
pub async fn hash_file(path: String) -> AppResult<HashResult> {
    github::hash_file(&path).await
}

#[tauri::command]
pub async fn read_icon(path: String) -> AppResult<crate::models::IconUpload> {
    use base64::Engine as _;
    let path = PathBuf::from(path.trim());
    if !path.is_file() {
        return Err(AppError::Validation("El icono indicado no existe.".into()));
    }
    let file_name = path
        .file_name()
        .map(|name| name.to_string_lossy().to_ascii_lowercase())
        .unwrap_or_default();
    let extension = file_name.rsplit('.').next().unwrap_or_default();
    if !matches!(extension, "png" | "jpg" | "jpeg" | "webp" | "svg") {
        return Err(AppError::Validation(
            "El icono debe ser PNG, JPEG, WebP o SVG.".into(),
        ));
    }
    let metadata = std::fs::metadata(&path)?;
    if metadata.len() == 0 || metadata.len() > 3 * 1024 * 1024 {
        return Err(AppError::Validation(
            "El icono debe pesar entre 1 byte y 3 MB.".into(),
        ));
    }
    let bytes = tokio::fs::read(&path).await?;
    Ok(crate::models::IconUpload {
        file_name,
        data_base64: base64::engine::general_purpose::STANDARD.encode(bytes),
    })
}

// ---------------------------------------------------------------------------
// Descargas
// ---------------------------------------------------------------------------

#[tauri::command]
pub async fn download_cancel(state: SharedState<'_>, id: String) -> AppResult<()> {
    state.downloads.cancel(&id);
    Ok(())
}

#[tauri::command]
pub async fn download_cancel_all(state: SharedState<'_>) -> AppResult<()> {
    state.downloads.cancel_all();
    Ok(())
}

// ---------------------------------------------------------------------------
// Versiones instaladas y actualizaciones del launcher
// ---------------------------------------------------------------------------

#[tauri::command]
pub async fn installed_versions(state: SharedState<'_>) -> AppResult<Vec<InstalledVersion>> {
    let config = state.config().await;
    let shared = state.paths.shared_dir(&config);
    let versions_dir = shared.join("versions");
    if !versions_dir.is_dir() {
        return Ok(Vec::new());
    }
    let mut result = Vec::new();
    for entry in std::fs::read_dir(&versions_dir)? {
        let Ok(entry) = entry else { continue };
        if !entry.file_type().map(|t| t.is_dir()).unwrap_or(false) {
            continue;
        }
        let id = entry.file_name().to_string_lossy().to_string();
        let json = entry.path().join(format!("{id}.json"));
        if json.is_file() {
            let installed_at = std::fs::metadata(&json)
                .and_then(|m| m.modified())
                .ok()
                .map(|t| chrono::DateTime::<chrono::Utc>::from(t).to_rfc3339())
                .unwrap_or_default();
            let size = crate::util::dir_size(&entry.path());
            result.push(InstalledVersion {
                id,
                size,
                installed_at,
            });
        }
    }
    result.sort_by(|a, b| b.installed_at.cmp(&a.installed_at));
    Ok(result)
}

#[derive(Debug, serde::Deserialize)]
struct GithubRelease {
    #[serde(default)]
    tag_name: String,
    #[serde(default)]
    html_url: String,
    #[serde(default)]
    body: String,
    #[serde(default)]
    published_at: String,
}

#[tauri::command]
pub async fn launcher_update_check(state: SharedState<'_>) -> AppResult<UpdateCheck> {
    let config = state.config().await;
    let repo = config.updates_repo.trim().to_string();
    if repo.is_empty() {
        return Err(AppError::Validation(
            "Configura el repositorio de actualizaciones (propietario/repositorio) en Ajustes → Actualizaciones."
                .into(),
        ));
    }
    let parts: Vec<&str> = repo.split('/').collect();
    if parts.len() != 2 || parts.iter().any(|p| p.trim().is_empty()) {
        return Err(AppError::Validation(
            "El repositorio de actualizaciones debe usar el formato propietario/repositorio.".into(),
        ));
    }
    let response = state
        .http
        .get(format!(
            "https://api.github.com/repos/{}/{}/releases/latest",
            parts[0], parts[1]
        ))
        .header(reqwest::header::USER_AGENT, crate::util::USER_AGENT)
        .header(reqwest::header::ACCEPT, "application/vnd.github+json")
        .timeout(std::time::Duration::from_secs(30))
        .send()
        .await?;
    if response.status() == reqwest::StatusCode::NOT_FOUND {
        return Err(AppError::NotFound(
            "El repositorio de actualizaciones no existe o no tiene releases publicadas.".into(),
        ));
    }
    if !response.status().is_success() {
        return Err(AppError::Network(format!(
            "GitHub respondió HTTP {} al buscar actualizaciones.",
            response.status()
        )));
    }
    let release: GithubRelease = response.json().await?;
    let latest = release.tag_name.trim_start_matches(['v', 'V']).to_string();
    let current = env!("CARGO_PKG_VERSION").to_string();
    if latest.is_empty() {
        return Err(AppError::Validation(
            "La última release no tiene una etiqueta de versión válida.".into(),
        ));
    }
    Ok(UpdateCheck {
        current_version: current.clone(),
        latest_version: latest.clone(),
        available: crate::util::is_version_newer(&current, &latest),
        url: release.html_url,
        notes: release.body.chars().take(4000).collect(),
        published_at: release.published_at,
    })
}
