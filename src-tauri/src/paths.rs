use crate::error::AppResult;
use crate::models::{AppConfig, PathsInfo};
use std::path::{Path, PathBuf};

#[derive(Debug, Clone)]
pub struct AppPaths {
    pub data: PathBuf,
}

impl AppPaths {
    pub fn new(data: PathBuf) -> AppResult<Self> {
        let instance = Self { data };
        instance.ensure()?;
        Ok(instance)
    }

    pub fn ensure(&self) -> AppResult<()> {
        for dir in [
            &self.data,
            &self.cache_dir(),
            &self.logs_dir(),
            &self.java_dir(),
            &self.temp_dir(),
        ] {
            std::fs::create_dir_all(dir)?;
        }
        Ok(())
    }

    pub fn config_file(&self) -> PathBuf {
        self.data.join("config.json")
    }

    pub fn cache_dir(&self) -> PathBuf {
        self.data.join("cache")
    }

    pub fn catalog_cache_file(&self) -> PathBuf {
        self.cache_dir().join("catalog.json")
    }

    pub fn version_manifest_cache(&self) -> PathBuf {
        self.cache_dir().join("mojang-version-manifest.json")
    }

    pub fn logs_dir(&self) -> PathBuf {
        self.data.join("logs")
    }

    pub fn java_dir(&self) -> PathBuf {
        self.data.join("java")
    }

    pub fn temp_dir(&self) -> PathBuf {
        self.data.join("temp")
    }

    pub fn exports_dir(&self) -> PathBuf {
        self.data.join("exports")
    }

    pub fn default_game_dir(&self) -> PathBuf {
        self.data.join("game")
    }

    pub fn game_root(&self, config: &AppConfig) -> PathBuf {
        if config.game_dir.trim().is_empty() {
            self.default_game_dir()
        } else {
            PathBuf::from(config.game_dir.trim())
        }
    }

    pub fn shared_dir(&self, config: &AppConfig) -> PathBuf {
        self.game_root(config).join("shared")
    }

    pub fn instances_root(&self, config: &AppConfig) -> PathBuf {
        self.game_root(config).join("instances")
    }

    pub fn instance_dir(&self, config: &AppConfig, id: &str) -> PathBuf {
        self.instances_root(config).join(id)
    }

    pub fn instance_game_dir(&self, config: &AppConfig, id: &str) -> PathBuf {
        self.instance_dir(config, id).join("game")
    }

    pub fn ensure_game_dirs(&self, config: &AppConfig) -> AppResult<()> {
        std::fs::create_dir_all(self.shared_dir(config))?;
        std::fs::create_dir_all(self.instances_root(config))?;
        std::fs::create_dir_all(self.game_root(config).join("shared").join("libraries"))?;
        std::fs::create_dir_all(self.game_root(config).join("shared").join("assets"))?;
        std::fs::create_dir_all(self.game_root(config).join("shared").join("versions"))?;
        Ok(())
    }

    pub fn info(&self, config: &AppConfig) -> PathsInfo {
        PathsInfo {
            data_dir: display(&self.data),
            game_dir: display(&self.game_root(config)),
            instances_dir: display(&self.instances_root(config)),
            java_dir: display(&self.java_dir()),
            cache_dir: display(&self.cache_dir()),
            logs_dir: display(&self.logs_dir()),
        }
    }
}

pub fn display(path: &Path) -> String {
    path.to_string_lossy().to_string()
}
