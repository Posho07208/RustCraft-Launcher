use crate::catalog;
use crate::config::save_config_file;
use crate::download::Downloader;
use crate::error::{AppError, AppResult};
use crate::models::{Account, AccountSession, AppConfig, CatalogData, DeviceCode};
use crate::paths::AppPaths;
use parking_lot::Mutex;
use reqwest::Client;
use std::collections::{HashMap, HashSet};
use std::sync::Arc;
use tauri::AppHandle;
use tokio::sync::RwLock;

pub struct AppState {
    pub app: AppHandle,
    pub paths: AppPaths,
    pub config: RwLock<AppConfig>,
    pub catalog: RwLock<CatalogData>,
    /// Sesiones de Microsoft verificadas en memoria, por id de cuenta.
    pub auth: RwLock<HashMap<String, AccountSession>>,
    pub device_flow: Mutex<Option<DeviceCode>>,
    pub installing: Mutex<HashSet<String>>,
    pub running: Mutex<HashMap<String, u32>>,
    pub downloads: Downloader,
    pub http: Client,
}

impl AppState {
    pub fn new(
        app: AppHandle,
        paths: AppPaths,
        config: AppConfig,
        catalog: CatalogData,
        http: Client,
    ) -> Arc<Self> {
        let downloads = Downloader::new(app.clone(), http.clone(), config.download_limit_kbps);
        Arc::new(Self {
            app,
            paths,
            config: RwLock::new(config),
            catalog: RwLock::new(catalog),
            auth: RwLock::new(HashMap::new()),
            device_flow: Mutex::new(None),
            installing: Mutex::new(HashSet::new()),
            running: Mutex::new(HashMap::new()),
            downloads,
            http,
        })
    }

    pub async fn config(&self) -> AppConfig {
        self.config.read().await.clone()
    }

    pub async fn save_config(&self, config: &AppConfig) -> AppResult<AppConfig> {
        let normalized = config.clone().normalized();
        save_config_file(&self.paths.config_file(), &normalized)?;
        *self.config.write().await = normalized.clone();
        self.downloads.set_limit_kbps(normalized.download_limit_kbps);
        Ok(normalized)
    }

    /// Aplica una modificación a la configuración y la persiste de forma atómica.
    pub async fn mutate_config<F>(&self, f: F) -> AppResult<AppConfig>
    where
        F: FnOnce(&mut AppConfig),
    {
        let mut next = self.config.read().await.clone();
        f(&mut next);
        self.save_config(&next).await
    }

    /// Cuenta activa según la configuración (puede ser Microsoft o No Premium).
    pub async fn account(&self) -> Option<Account> {
        let config = self.config.read().await;
        let id = config.active_account.as_ref()?;
        config
            .accounts
            .iter()
            .find(|a| &a.id == id)
            .map(|a| a.to_account())
    }

    pub async fn session(&self, account_id: &str) -> Option<AccountSession> {
        self.auth.read().await.get(account_id).cloned()
    }

    pub fn begin_install(&self, instance_id: &str) -> AppResult<()> {
        let mut set = self.installing.lock();
        if !set.insert(instance_id.to_string()) {
            return Err(AppError::Message(
                "Esta instancia ya se está instalando o actualizando.".into(),
            ));
        }
        Ok(())
    }

    pub fn end_install(&self, instance_id: &str) {
        self.installing.lock().remove(instance_id);
    }

    pub fn is_installing(&self, instance_id: &str) -> bool {
        self.installing.lock().contains(instance_id)
    }

    pub fn mark_running(&self, instance_id: &str, pid: u32) {
        self.running.lock().insert(instance_id.to_string(), pid);
    }

    pub fn mark_stopped(&self, instance_id: &str) {
        self.running.lock().remove(instance_id);
    }

    pub fn running_pid(&self, instance_id: &str) -> Option<u32> {
        self.running.lock().get(instance_id).copied()
    }

    pub async fn set_catalog(&self, catalog: CatalogData) {
        *self.catalog.write().await = catalog;
    }

    pub async fn reload_catalog_from_disk(&self) {
        let data = catalog::load_cached(&self.paths);
        *self.catalog.write().await = data;
    }
}
