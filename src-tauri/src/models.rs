use serde::{Deserialize, Serialize};
use std::collections::HashMap;

pub const CATALOG_SCHEMA_VERSION: u32 = 1;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum LoaderKind {
    Vanilla,
    Fabric,
    Forge,
    Neoforge,
    Quilt,
}

impl LoaderKind {
    pub fn label(self) -> &'static str {
        match self {
            Self::Vanilla => "Vanilla",
            Self::Fabric => "Fabric",
            Self::Forge => "Forge",
            Self::Neoforge => "NeoForge",
            Self::Quilt => "Quilt",
        }
    }

    pub fn as_str(self) -> &'static str {
        match self {
            Self::Vanilla => "vanilla",
            Self::Fabric => "fabric",
            Self::Forge => "forge",
            Self::Neoforge => "neoforge",
            Self::Quilt => "quilt",
        }
    }
}

impl Default for LoaderKind {
    fn default() -> Self {
        Self::Vanilla
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum PackFormat {
    None,
    Mrpack,
    Zip,
}

impl Default for PackFormat {
    fn default() -> Self {
        Self::None
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum InstanceState {
    Created,
    Installing,
    Ready,
    Error,
}

impl Default for InstanceState {
    fn default() -> Self {
        Self::Created
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum CatalogSource {
    Remote,
    Cache,
    Seed,
}

impl Default for CatalogSource {
    fn default() -> Self {
        Self::Seed
    }
}

// ---------------------------------------------------------------------------
// Configuración
// ---------------------------------------------------------------------------

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct GithubConfig {
    pub owner: String,
    pub repo: String,
    pub branch: String,
    pub catalog_path: String,
    /// Login de GitHub validado; se guarda para mostrar el estado. El token
    /// nunca se escribe en este archivo (vive en el Credential Manager).
    pub login: Option<String>,
    pub login_name: Option<String>,
}

impl Default for GithubConfig {
    fn default() -> Self {
        Self {
            owner: String::new(),
            repo: String::new(),
            branch: "main".into(),
            catalog_path: "catalog".into(),
            login: None,
            login_name: None,
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct AuthConfig {
    /// Application (client) ID de una app pública de Microsoft Entra.
    /// El usuario/administrador debe crear la suya; no se incluye en el binario.
    pub client_id: String,
    pub tenant: String,
}

impl Default for AuthConfig {
    fn default() -> Self {
        Self {
            client_id: String::new(),
            tenant: "consumers".into(),
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct AppConfig {
    pub schema_version: u32,
    pub active_instance: Option<String>,
    /// Directorio raíz para instancias y datos compartidos de Minecraft.
    /// Vacío significa `<datos de la app>/game`.
    pub game_dir: String,
    pub java_path: Option<String>,
    pub auto_java: bool,
    pub memory_mb: u32,
    pub min_memory_mb: u32,
    pub jvm_args: String,
    pub width: u32,
    pub height: u32,
    pub fullscreen: bool,
    pub close_on_launch: bool,
    pub download_concurrency: u8,
    /// 0 = sin límite. En KiB/s.
    pub download_limit_kbps: u32,
    pub catalog_url: String,
    pub catalog_auto_refresh: bool,
    pub last_catalog_check: Option<String>,
    pub show_snapshots: bool,
    pub language: String,
    pub github: GithubConfig,
    pub auth: AuthConfig,
    pub updates_repo: String,
    pub first_run: bool,
    /// Cuentas guardadas (Microsoft y No Premium). Nunca contiene tokens:
    /// los refresh tokens de Microsoft viven en el almacén seguro del sistema.
    pub accounts: Vec<StoredAccount>,
    /// Id de la cuenta activa (la que se usa al lanzar Minecraft).
    pub active_account: Option<String>,
}

impl Default for AppConfig {
    fn default() -> Self {
        Self {
            schema_version: 1,
            active_instance: None,
            game_dir: String::new(),
            java_path: None,
            auto_java: true,
            memory_mb: 4096,
            min_memory_mb: 1024,
            jvm_args: String::new(),
            width: 1280,
            height: 720,
            fullscreen: false,
            close_on_launch: false,
            download_concurrency: 8,
            download_limit_kbps: 0,
            catalog_url: String::new(),
            catalog_auto_refresh: true,
            last_catalog_check: None,
            show_snapshots: false,
            language: "es".into(),
            github: GithubConfig::default(),
            auth: AuthConfig::default(),
            updates_repo: String::new(),
            first_run: true,
            accounts: Vec::new(),
            active_account: None,
        }
    }
}

impl AppConfig {
    pub fn normalized(mut self) -> Self {
        self.memory_mb = self.memory_mb.clamp(512, 65536);
        self.min_memory_mb = self.min_memory_mb.clamp(256, self.memory_mb);
        self.width = self.width.clamp(640, 7680);
        self.height = self.height.clamp(480, 4320);
        self.download_concurrency = self.download_concurrency.clamp(1, 16);
        self.download_limit_kbps = self.download_limit_kbps.min(2_000_000);
        if self.auth.tenant.trim().is_empty() {
            self.auth.tenant = "consumers".into();
        }
        if self.github.branch.trim().is_empty() {
            self.github.branch = "main".into();
        }
        if self.github.catalog_path.trim().is_empty() {
            self.github.catalog_path = "catalog".into();
        }
        self.github.owner = self.github.owner.trim().to_string();
        self.github.repo = self.github.repo.trim().to_string();
        self.github.catalog_path = self
            .github
            .catalog_path
            .trim()
            .trim_matches('/')
            .to_string();
        self.game_dir = self.game_dir.trim().to_string();
        self.catalog_url = self.catalog_url.trim().to_string();
        self.jvm_args = self.jvm_args.trim().to_string();
        // La cuenta activa siempre debe existir; si no, se elige la primera guardada.
        let active_exists = self
            .active_account
            .as_ref()
            .map(|id| self.accounts.iter().any(|a| &a.id == id))
            .unwrap_or(false);
        if !active_exists {
            self.active_account = self.accounts.first().map(|a| a.id.clone());
        }
        self
    }

    /// URL del catálogo derivada de la configuración de GitHub, si es posible.
    pub fn derived_catalog_url(&self) -> Option<String> {
        if !self.github.owner.is_empty() && !self.github.repo.is_empty() {
            return Some(format!(
                "https://raw.githubusercontent.com/{}/{}/{}/{}/index.json",
                self.github.owner,
                self.github.repo,
                self.github.branch,
                self.github.catalog_path
            ));
        }
        None
    }
}

// ---------------------------------------------------------------------------
// Catálogo
// ---------------------------------------------------------------------------

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
#[serde(rename_all = "camelCase", default)]
pub struct NewsItem {
    pub id: String,
    pub title: String,
    pub body: String,
    pub date: String,
    pub url: Option<String>,
    pub pinned: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
#[serde(rename_all = "camelCase", default)]
pub struct CatalogLatest {
    pub version: String,
    pub minecraft: String,
    pub loader: LoaderKind,
    pub loader_version: Option<String>,
    pub updated_at: String,
    pub size: u64,
    pub java_major: Option<u32>,
}

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
#[serde(rename_all = "camelCase", default)]
pub struct CatalogSummary {
    pub id: String,
    pub name: String,
    pub summary: String,
    pub author: String,
    pub icon: Option<String>,
    pub tags: Vec<String>,
    pub featured: bool,
    pub retired: bool,
    pub latest: CatalogLatest,
    pub detail: String,
    pub updated_at: String,
}

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
#[serde(rename_all = "camelCase", default)]
pub struct CatalogIndex {
    pub schema_version: u32,
    pub generated_at: String,
    pub news: Vec<NewsItem>,
    pub modpacks: Vec<CatalogSummary>,
}

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
#[serde(rename_all = "camelCase", default)]
pub struct CatalogLink {
    pub label: String,
    pub url: String,
}

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
#[serde(rename_all = "camelCase", default)]
pub struct PackVersion {
    pub version: String,
    pub minecraft: String,
    pub loader: LoaderKind,
    pub loader_version: Option<String>,
    pub format: PackFormat,
    pub download_url: Option<String>,
    pub file_name: Option<String>,
    pub sha256: Option<String>,
    pub size: Option<u64>,
    pub changelog: String,
    pub released_at: String,
    pub java_major: Option<u32>,
}

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
#[serde(rename_all = "camelCase", default)]
pub struct CatalogEntry {
    pub id: String,
    pub name: String,
    pub description: String,
    pub author: String,
    pub icon: Option<String>,
    pub tags: Vec<String>,
    pub featured: bool,
    pub retired: bool,
    pub links: Vec<CatalogLink>,
    pub versions: Vec<PackVersion>,
}

impl CatalogEntry {
    pub fn latest_version(&self) -> Option<&PackVersion> {
        // Preferimos la primera versión publicada que no esté retirada.
        if self.retired {
            return None;
        }
        self.versions.first()
    }
}

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
#[serde(rename_all = "camelCase", default)]
pub struct CatalogData {
    pub schema_version: u32,
    pub source: CatalogSource,
    pub source_url: Option<String>,
    pub fetched_at: String,
    pub index: CatalogIndex,
    pub details: HashMap<String, CatalogEntry>,
    pub warning: Option<String>,
}

impl CatalogData {
    pub fn summary_for(&self, id: &str) -> Option<&CatalogSummary> {
        self.index.modpacks.iter().find(|m| m.id == id)
    }

    pub fn entry_for(&self, id: &str) -> Option<&CatalogEntry> {
        self.details.get(id)
    }
}

// ---------------------------------------------------------------------------
// Instancias
// ---------------------------------------------------------------------------

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
#[serde(rename_all = "camelCase", default)]
pub struct LaunchOverrides {
    pub memory_mb: Option<u32>,
    pub java_path: Option<String>,
    pub jvm_args: Option<String>,
    pub width: Option<u32>,
    pub height: Option<u32>,
    pub fullscreen: Option<bool>,
}

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
#[serde(rename_all = "camelCase", default)]
pub struct InstanceSource {
    pub format: PackFormat,
    pub catalog_id: Option<String>,
    pub catalog_version: Option<String>,
    pub download_url: Option<String>,
    pub file_name: Option<String>,
    pub sha256: Option<String>,
    pub size: Option<u64>,
    /// Copia local del paquete dentro del perfil (ruta relativa a instanceDir).
    /// Se usa para imports y para poder reinstalar sin volver a descargar.
    pub local_archive: Option<String>,
    /// Archivos gestionados por el modpack, relativos al gameDir. Permite
    /// actualizar sin borrar archivos del usuario.
    pub managed_files: Vec<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct Instance {
    pub id: String,
    pub name: String,
    pub description: String,
    pub author: String,
    pub version: String,
    pub mc_version: String,
    pub loader: LoaderKind,
    pub loader_version: Option<String>,
    /// Carpeta de versión resultante (vanilla o perfil del loader).
    pub minecraft_version_id: Option<String>,
    pub java_major_required: Option<u32>,
    pub icon: Option<String>,
    pub created_at: String,
    pub updated_at: String,
    pub state: InstanceState,
    pub last_error: Option<String>,
    pub game_dir: String,
    pub instance_dir: String,
    pub source: InstanceSource,
    pub overrides: LaunchOverrides,
    pub play_time_seconds: u64,
    pub last_played_at: Option<String>,
    pub size_bytes: u64,
}

impl Default for Instance {
    fn default() -> Self {
        Self {
            id: String::new(),
            name: String::new(),
            description: String::new(),
            author: String::new(),
            version: "1.0.0".into(),
            mc_version: String::new(),
            loader: LoaderKind::Vanilla,
            loader_version: None,
            minecraft_version_id: None,
            java_major_required: None,
            icon: None,
            created_at: String::new(),
            updated_at: String::new(),
            state: InstanceState::Created,
            last_error: None,
            game_dir: String::new(),
            instance_dir: String::new(),
            source: InstanceSource::default(),
            overrides: LaunchOverrides::default(),
            play_time_seconds: 0,
            last_played_at: None,
            size_bytes: 0,
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
#[serde(rename_all = "camelCase", default)]
pub struct UpdateInfo {
    pub latest_version: String,
    pub latest_mc: String,
    pub latest_loader: LoaderKind,
    pub latest_loader_version: Option<String>,
    pub changelog: String,
    pub released_at: String,
    pub sha256: Option<String>,
    pub size: Option<u64>,
}

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
#[serde(rename_all = "camelCase", default)]
pub struct InstanceView {
    #[serde(flatten)]
    pub instance: Instance,
    pub update: Option<UpdateInfo>,
    pub mods_count: usize,
}

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
#[serde(rename_all = "camelCase", default)]
pub struct CreateInstanceRequest {
    pub name: String,
    pub description: String,
    pub mc_version: String,
    pub loader: LoaderKind,
    pub loader_version: Option<String>,
    pub icon: Option<String>,
    pub memory_mb: Option<u32>,
}

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
#[serde(rename_all = "camelCase", default)]
pub struct ImportInstanceRequest {
    pub source_path: String,
    pub name: Option<String>,
    pub description: Option<String>,
    pub author: Option<String>,
    pub version: Option<String>,
    pub mc_version: Option<String>,
    pub loader: Option<LoaderKind>,
    pub loader_version: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
#[serde(rename_all = "camelCase", default)]
pub struct InstallCatalogRequest {
    pub modpack_id: String,
    pub version: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
#[serde(rename_all = "camelCase", default)]
pub struct UpdateInstanceMetadata {
    pub name: Option<String>,
    pub description: Option<String>,
    pub author: Option<String>,
    pub version: Option<String>,
    pub icon: Option<String>,
    pub memory_mb: Option<u32>,
    pub java_path: Option<String>,
    pub jvm_args: Option<String>,
    pub width: Option<u32>,
    pub height: Option<u32>,
    pub fullscreen: Option<bool>,
}

// ---------------------------------------------------------------------------
// Minecraft / Java
// ---------------------------------------------------------------------------

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
#[serde(rename_all = "camelCase")]
pub struct MinecraftVersion {
    pub id: String,
    pub kind: String,
    pub release_time: String,
    pub sha1: String,
    pub url: String,
}

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
#[serde(rename_all = "camelCase")]
pub struct JavaRuntime {
    pub path: String,
    pub version: String,
    pub major: u32,
    pub vendor: String,
    pub arch: String,
    pub managed: bool,
    pub compatible: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
#[serde(rename_all = "camelCase")]
pub struct Defaults {
    pub memory_mb: u32,
    pub min_memory_mb: u32,
    pub width: u32,
    pub height: u32,
    pub fullscreen: bool,
    pub jvm_args: String,
}

// ---------------------------------------------------------------------------
// Autenticación
// ---------------------------------------------------------------------------

/// Tipo de cuenta. `Microsoft` = Premium (licencia oficial verificada);
/// `Offline` = No Premium (cuenta local sin licencia, solo nombre y UUID).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "lowercase")]
pub enum AccountKind {
    #[default]
    Microsoft,
    Offline,
}

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
#[serde(rename_all = "camelCase")]
pub struct Account {
    pub id: String,
    pub name: String,
    pub skin_url: Option<String>,
    #[serde(default)]
    pub kind: AccountKind,
}

/// Cuenta persistida en `config.json` (sin ningún secreto).
#[derive(Debug, Clone, Serialize, Deserialize, Default)]
#[serde(rename_all = "camelCase", default)]
pub struct StoredAccount {
    pub id: String,
    pub name: String,
    pub kind: AccountKind,
    pub skin_url: Option<String>,
    pub added_at: String,
}

impl StoredAccount {
    pub fn to_account(&self) -> Account {
        Account {
            id: self.id.clone(),
            name: self.name.clone(),
            skin_url: self.skin_url.clone(),
            kind: self.kind,
        }
    }
}

/// Estado de una cuenta tal y como lo representa la interfaz.
#[derive(Debug, Clone, Serialize, Deserialize, Default)]
#[serde(rename_all = "camelCase")]
pub struct AccountView {
    pub id: String,
    pub name: String,
    pub kind: AccountKind,
    pub skin_url: Option<String>,
    pub added_at: String,
    pub active: bool,
    /// `verified` (licencia comprobada en esta sesión), `stored` (token guardado, aún
    /// sin comprobar), `signed-out` (hay que volver a iniciar sesión) y `local`
    /// (cuenta No Premium: no tiene licencia ni autenticación oficial).
    pub status: String,
}

/// Qué puede hacer el launcher con la cuenta activa. Se calcula en Rust.
#[derive(Debug, Clone, Serialize, Deserialize, Default)]
#[serde(rename_all = "camelCase")]
pub struct Capabilities {
    pub browse: bool,
    pub install: bool,
    pub download: bool,
    pub manage: bool,
    pub play: bool,
    pub play_blocked_reason: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
#[serde(rename_all = "camelCase")]
pub struct AccountsState {
    pub accounts: Vec<AccountView>,
    pub active_id: Option<String>,
    pub capabilities: Capabilities,
    pub client_id_configured: bool,
    /// Aviso no fatal para mostrar al usuario (por ejemplo, sesión caducada).
    pub notice: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
#[serde(rename_all = "camelCase")]
pub struct DeviceCode {
    pub device_code: String,
    pub user_code: String,
    pub verification_uri: String,
    pub expires_in: u64,
    pub interval: u64,
    pub message: String,
}

#[derive(Debug, Clone)]
pub struct AccountSession {
    pub account: Account,
    pub access_token: String,
    pub xuid: Option<String>,
    pub expires_at: chrono::DateTime<chrono::Utc>,
}

// ---------------------------------------------------------------------------
// GitHub / publicación
// ---------------------------------------------------------------------------

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
#[serde(rename_all = "camelCase")]
pub struct GithubStatus {
    pub configured: bool,
    pub connected: bool,
    pub login: Option<String>,
    pub owner: String,
    pub repo: String,
    pub branch: String,
    pub catalog_path: String,
    pub catalog_url: Option<String>,
    pub can_publish: bool,
    pub message: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
#[serde(rename_all = "camelCase")]
pub struct IconUpload {
    pub file_name: String,
    pub data_base64: String,
}

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
#[serde(rename_all = "camelCase")]
pub struct PublishRequest {
    pub entry: CatalogEntry,
    pub icon: Option<IconUpload>,
}

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
#[serde(rename_all = "camelCase")]
pub struct PublishResult {
    pub commit_sha: String,
    pub commit_url: String,
    pub files: Vec<String>,
    pub catalog_url: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
#[serde(rename_all = "camelCase")]
pub struct HashResult {
    pub sha256: String,
    pub size: u64,
    pub file_name: String,
}

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
#[serde(rename_all = "camelCase")]
pub struct UpdateCheck {
    pub current_version: String,
    pub latest_version: String,
    pub available: bool,
    pub url: String,
    pub notes: String,
    pub published_at: String,
}

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
#[serde(rename_all = "camelCase")]
pub struct InstalledVersion {
    pub id: String,
    pub size: u64,
    pub installed_at: String,
}

// ---------------------------------------------------------------------------
// Descargas / progreso / eventos
// ---------------------------------------------------------------------------

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
#[serde(rename_all = "camelCase")]
pub struct DownloadProgress {
    pub id: String,
    pub label: String,
    pub downloaded: u64,
    pub total: u64,
    pub percent: f64,
    pub speed_bps: u64,
    pub status: String,
    pub error: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
#[serde(rename_all = "camelCase")]
pub struct InstallProgress {
    pub instance_id: String,
    pub stage: String,
    pub message: String,
    pub current: u64,
    pub total: u64,
    pub percent: f64,
    pub done: bool,
    pub error: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
#[serde(rename_all = "camelCase")]
pub struct InstanceEvent {
    pub instance_id: String,
    pub state: String,
    pub message: String,
    pub pid: Option<u32>,
    pub exit_code: Option<i32>,
}

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
#[serde(rename_all = "camelCase")]
pub struct ModFile {
    pub name: String,
    pub relative_path: String,
    pub enabled: bool,
    pub size: u64,
    pub modified_at: String,
}

// ---------------------------------------------------------------------------
// Bootstrap
// ---------------------------------------------------------------------------

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
#[serde(rename_all = "camelCase")]
pub struct PathsInfo {
    pub data_dir: String,
    pub game_dir: String,
    pub instances_dir: String,
    pub java_dir: String,
    pub cache_dir: String,
    pub logs_dir: String,
}

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
#[serde(rename_all = "camelCase")]
pub struct Bootstrap {
    pub app_version: String,
    pub config: AppConfig,
    pub catalog: CatalogData,
    pub instances: Vec<InstanceView>,
    pub account: Option<Account>,
    pub accounts: AccountsState,
    pub paths: PathsInfo,
    pub defaults: Defaults,
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn config_antigua_sin_cuentas_sigue_cargando() {
        let config: AppConfig = serde_json::from_str(r#"{"memoryMb": 6144, "firstRun": false}"#).unwrap();
        assert!(config.accounts.is_empty());
        assert!(config.active_account.is_none());
        assert_eq!(config.memory_mb, 6144);
    }

    #[test]
    fn la_cuenta_activa_inexistente_se_corrige() {
        let mut config = AppConfig::default();
        config.accounts = vec![
            StoredAccount { id: "a".into(), name: "Uno".into(), kind: AccountKind::Offline, ..Default::default() },
            StoredAccount { id: "b".into(), name: "Dos".into(), kind: AccountKind::Microsoft, ..Default::default() },
        ];
        config.active_account = Some("zzz".into());
        assert_eq!(config.clone().normalized().active_account.as_deref(), Some("a"));
        config.active_account = Some("b".into());
        assert_eq!(config.clone().normalized().active_account.as_deref(), Some("b"));
        config.accounts.clear();
        assert_eq!(config.normalized().active_account, None);
    }

    #[test]
    fn cuenta_sin_kind_se_interpreta_como_microsoft() {
        let account: Account = serde_json::from_str(r#"{"id":"x","name":"N","skinUrl":null}"#).unwrap();
        assert_eq!(account.kind, AccountKind::Microsoft);
    }
}
