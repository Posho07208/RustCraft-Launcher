mod accounts;
mod archive;
mod auth;
mod catalog;
mod commands;
mod config;
mod download;
mod error;
mod github;
mod instances;
mod java;
mod minecraft;
mod models;
mod mrpack;
mod paths;
mod permissions;
mod secrets;
mod state;
mod util;

use crate::models::AppConfig;
use crate::paths::AppPaths;
use crate::state::AppState;
use crate::util::USER_AGENT;
use std::time::Duration;
use tauri::Manager;

fn build_http_client() -> Result<reqwest::Client, reqwest::Error> {
    reqwest::Client::builder()
        .user_agent(USER_AGENT)
        .https_only(true)
        .connect_timeout(Duration::from_secs(25))
        .pool_idle_timeout(Duration::from_secs(90))
        .redirect(reqwest::redirect::Policy::limited(10))
        .build()
}

#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn run() {
    let _ = env_logger::Builder::from_env(env_logger::Env::default().default_filter_or("info"))
        .try_init();

    tauri::Builder::default()
        .plugin(tauri_plugin_dialog::init())
        .plugin(tauri_plugin_opener::init())
        .plugin(tauri_plugin_process::init())
        .setup(|app| {
            let data_dir = app.path().app_data_dir()?;
            let paths = AppPaths::new(data_dir)?;
            let mut config = AppConfig::load(&paths)?;
            paths.ensure_game_dirs(&config)?;
            instances::recover_interrupted(&paths, &config);

            if config.first_run {
                config.first_run = false;
                config.save(&paths)?;
            }
            let catalog = catalog::load_cached(&paths);
            let client = build_http_client()?;
            let state = AppState::new(
                app.handle().clone(),
                paths,
                config,
                catalog,
                client,
            );
            app.manage(state);
            log::info!("RustCraft Launcher iniciado");
            Ok(())
        })
        .invoke_handler(tauri::generate_handler![
            commands::get_bootstrap,
            commands::get_config,
            commands::save_config,
            commands::set_active_instance,
            commands::catalog_get,
            commands::catalog_refresh,
            commands::catalog_validate_entry,
            commands::instance_list,
            commands::instance_get,
            commands::instance_create,
            commands::instance_create_from_catalog,
            commands::instance_import,
            commands::instance_update_metadata,
            commands::instance_duplicate,
            commands::instance_delete,
            commands::instance_install,
            commands::instance_update,
            commands::instance_launch,
            commands::instance_stop,
            commands::instance_mods,
            commands::instance_mod_toggle,
            commands::instance_mod_delete,
            commands::instance_mod_add,
            commands::instance_export,
            commands::instance_refresh_size,
            commands::minecraft_versions,
            commands::java_detect,
            commands::java_probe,
            commands::java_install,
            commands::accounts_list,
            commands::accounts_add_offline,
            commands::accounts_rename_offline,
            commands::accounts_set_active,
            commands::accounts_remove,
            commands::auth_start,
            commands::auth_complete,
            commands::github_status,
            commands::github_connect,
            commands::github_disconnect,
            commands::github_update_config,
            commands::catalog_publish,
            commands::catalog_set_retired,
            commands::hash_file,
            commands::read_icon,
            commands::download_cancel,
            commands::download_cancel_all,
            commands::installed_versions,
            commands::launcher_update_check,
        ])
        .run(tauri::generate_context!())
        .expect("error al ejecutar RustCraft Launcher");
}
