use crate::error::AppResult;
use crate::models::AppConfig;
use crate::paths::AppPaths;
use crate::util::{read_json, write_json_atomic};
use std::path::Path;

impl AppConfig {
    pub fn load(paths: &AppPaths) -> AppResult<Self> {
        let path = paths.config_file();
        let mut config = if path.exists() {
            match read_json::<AppConfig>(&path) {
                Ok(config) => config,
                Err(error) => {
                    // Un JSON corrupto no debe impedir abrir el launcher:
                    // se conserva una copia para diagnóstico.
                    let backup = path.with_extension(format!(
                        "corrupt-{}.json",
                        chrono::Utc::now().format("%Y%m%d-%H%M%S")
                    ));
                    let _ = std::fs::rename(&path, backup);
                    log::warn!("Configuración corrupta, usando valores por defecto: {error}");
                    AppConfig::default()
                }
            }
        } else {
            AppConfig::default()
        };

        if config.game_dir.trim().is_empty() {
            config.game_dir = paths.default_game_dir().to_string_lossy().to_string();
        }
        config = config.normalized();
        let config = config;
        if !path.exists() {
            save_config_file(&path, &config)?;
        }
        Ok(config)
    }

    pub fn save(&self, paths: &AppPaths) -> AppResult<()> {
        save_config_file(&paths.config_file(), self)
    }
}

pub fn save_config_file(path: &Path, config: &AppConfig) -> AppResult<()> {
    write_json_atomic(path, &config.clone().normalized())
}
