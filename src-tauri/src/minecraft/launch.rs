use super::{install, version};
use crate::accounts;
use crate::error::{AppError, AppResult};
use crate::instances;
use crate::java;
use crate::models::{AccountKind, Instance, InstanceEvent};
use crate::state::AppState;
use crate::util::{now_rfc3339, split_args};
use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::process::Stdio;
use std::sync::Arc;
use std::time::Instant;
use tauri::{Emitter, Manager};
use tokio::io::{AsyncBufReadExt, AsyncWriteExt, BufReader};

pub async fn launch_instance(state: &Arc<AppState>, id: &str) -> AppResult<u32> {
    if let Some(pid) = state.running_pid(id) {
        return Err(AppError::Message(format!(
            "Minecraft ya se está ejecutando (PID {pid})."
        )));
    }
    // Una única decisión de identidad: Premium (token oficial verificado) o No Premium (offline).
    // Si no hay cuenta activa o la licencia no se puede verificar, no se lanza.
    let identity = accounts::launch_identity(state).await?;
    let config = state.config().await;
    let (mut instance, resolved) = install::ensure_ready(state, id).await?;

    let memory = instance
        .overrides
        .memory_mb
        .unwrap_or(config.memory_mb)
        .clamp(512, 65536);
    let min_memory = config.min_memory_mb.min(memory).max(256);
    let width = instance.overrides.width.unwrap_or(config.width);
    let height = instance.overrides.height.unwrap_or(config.height);
    let fullscreen = instance.overrides.fullscreen.unwrap_or(config.fullscreen);
    let custom_args = instance
        .overrides
        .jvm_args
        .as_deref()
        .unwrap_or(&config.jvm_args);
    let java_info = java::resolve_java(
        state,
        resolved.java_major,
        instance.overrides.java_path.as_deref(),
    )
    .await?;

    let shared = state.paths.shared_dir(&config);
    let game_dir = PathBuf::from(&instance.game_dir);
    let natives_dir = shared.join("natives").join(&resolved.id);
    let classpath = install::build_classpath(&shared, &resolved)?;
    let executable = java_info.path.clone();

    let mut features = HashMap::new();
    features.insert("is_demo_user".to_string(), false);
    features.insert("has_custom_resolution".to_string(), true);
    features.insert("has_quick_plays_support".to_string(), false);
    features.insert("is_quick_play_singleplayer".to_string(), false);
    features.insert("is_quick_play_multiplayer".to_string(), false);
    features.insert("is_quick_play_realms".to_string(), false);

    let mut substitutions: HashMap<&str, String> = HashMap::new();
    substitutions.insert("auth_player_name", identity.name.clone());
    substitutions.insert("version_name", resolved.id.clone());
    substitutions.insert("game_directory", game_dir.to_string_lossy().to_string());
    substitutions.insert("assets_root", shared.join("assets").to_string_lossy().to_string());
    substitutions.insert(
        "game_assets",
        shared
            .join("assets")
            .join("virtual")
            .join("legacy")
            .to_string_lossy()
            .to_string(),
    );
    substitutions.insert(
        "assets_index_name",
        resolved
            .asset_index
            .as_ref()
            .map(|a| a.id.clone())
            .or_else(|| resolved.assets.clone())
            .unwrap_or_else(|| "legacy".into()),
    );
    substitutions.insert("auth_uuid", identity.uuid.clone());
    substitutions.insert("auth_access_token", identity.access_token.clone());
    substitutions.insert("auth_session", identity.access_token.clone());
    substitutions.insert("user_type", identity.user_type.into());
    substitutions.insert("user_properties", "{}".into());
    // `clientid` y `xuid` solo existen en sesiones Microsoft; en las No Premium van vacíos.
    let is_microsoft = identity.kind == AccountKind::Microsoft;
    substitutions.insert(
        "clientid",
        if is_microsoft { config.auth.client_id.clone() } else { String::new() },
    );
    substitutions.insert("auth_xuid", identity.xuid.clone().unwrap_or_default());
    substitutions.insert("xuid", identity.xuid.clone().unwrap_or_default());
    substitutions.insert("version_type", resolved.version_type.clone());
    substitutions.insert("natives_directory", natives_dir.to_string_lossy().to_string());
    substitutions.insert("launcher_name", "RustCraft".into());
    substitutions.insert("launcher_version", env!("CARGO_PKG_VERSION").into());
    substitutions.insert("classpath", classpath.clone());
    substitutions.insert(
        "classpath_separator",
        if cfg!(windows) { ";".into() } else { ":".into() },
    );
    substitutions.insert(
        "library_directory",
        shared.join("libraries").to_string_lossy().to_string(),
    );
    substitutions.insert("resolution_width", width.to_string());
    substitutions.insert("resolution_height", height.to_string());

    let logging_path = resolved.logging.as_ref().map(|logging| {
        let log_name = logging
            .file
            .file_name()
            .trim_end_matches(".xml")
            .to_string()
            + ".xml";
        shared
            .join("assets")
            .join("log_configs")
            .join(log_name)
    });

    let mut jvm_args: Vec<String> = vec![
        format!("-Xmx{memory}M"),
        format!("-Xms{min_memory}M"),
        format!(
            "-Djava.library.path={}",
            natives_dir.to_string_lossy()
        ),
        "-Dfile.encoding=UTF-8".into(),
        "-Dstdout.encoding=UTF-8".into(),
        "-Dstderr.encoding=UTF-8".into(),
        "-Dminecraft.launcher.brand=RustCraft".into(),
        format!("-Dminecraft.launcher.version={}", env!("CARGO_PKG_VERSION")),
        "-Dlog4j2.formatMsgNoLookups=true".into(),
    ];
    jvm_args.extend(split_args(custom_args));

    let mut has_classpath = false;
    let mut has_library_path = false;
    if let Some(arguments) = &resolved.arguments {
        for raw in version::collect_arguments(&arguments.jvm, &features) {
            if raw == "-cp" || raw == "-classpath" || raw.contains("${classpath}") {
                has_classpath = true;
            }
            if raw.starts_with("-Djava.library.path") {
                has_library_path = true;
            }
            jvm_args.push(substitute(&raw, &substitutions));
        }
    }
    if !has_library_path {
        // El argumento ya está en la lista base; no se duplica.
    }
    if !has_classpath {
        jvm_args.push("-cp".into());
        jvm_args.push(classpath.clone());
    }
    if let (Some(logging), Some(path)) = (&resolved.logging, &logging_path) {
        if path.is_file() {
            jvm_args.push(logging.argument.replace("${path}", &path.to_string_lossy()));
        }
    }

    let mut game_args: Vec<String> = if let Some(arguments) = &resolved.arguments {
        version::collect_arguments(&arguments.game, &features)
            .into_iter()
            .map(|a| substitute(&a, &substitutions))
            .collect()
    } else if let Some(legacy) = &resolved.minecraft_arguments {
        split_args(legacy)
            .into_iter()
            .map(|a| substitute(&a, &substitutions))
            .collect()
    } else {
        return Err(AppError::Message(
            "La versión no declara argumentos de juego.".into(),
        ));
    };

    game_args = strip_empty_value_flags(game_args);

    if !game_args.iter().any(|a| a == "--width") {
        game_args.push("--width".into());
        game_args.push(width.to_string());
    }
    if !game_args.iter().any(|a| a == "--height") {
        game_args.push("--height".into());
        game_args.push(height.to_string());
    }
    if fullscreen && !game_args.iter().any(|a| a == "--fullscreen") {
        game_args.push("--fullscreen".into());
    }

    if resolved.main_class.trim().is_empty() {
        return Err(AppError::Message(
            "La versión no declara mainClass. Reinstala el perfil.".into(),
        ));
    }

    std::fs::create_dir_all(&game_dir)?;
    std::fs::create_dir_all(game_dir.join("logs"))?;
    let log_path = game_dir
        .join("logs")
        .join(format!("rustcraft-{}.log", chrono::Local::now().format("%Y%m%d-%H%M%S")));
    {
        let mut header = std::fs::OpenOptions::new()
            .create(true)
            .append(true)
            .open(&log_path)?;
        use std::io::Write;
        writeln!(
            header,
            "RustCraft Launcher {} · {} · Minecraft {} / {} · cuenta: {}",
            env!("CARGO_PKG_VERSION"),
            chrono::Local::now().to_rfc3339(),
            resolved.id,
            instance.loader.label(),
            crate::permissions::kind_label(identity.kind)
        )?;
    }

    let mut command = tokio::process::Command::new(&executable);
    command
        .args(&jvm_args)
        .arg(&resolved.main_class)
        .args(&game_args)
        .current_dir(&game_dir)
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped());
    #[cfg(windows)]
    {
        command.creation_flags(0x08000000); // CREATE_NO_WINDOW
    }

    let mut child = command.spawn().map_err(|e| {
        AppError::Message(format!(
            "No se pudo iniciar Minecraft con {}: {e}",
            executable.display()
        ))
    })?;
    let pid = child.id().ok_or_else(|| {
        AppError::Message("No se pudo obtener el PID de Minecraft.".into())
    })?;

    state.mark_running(id, pid);
    emit_instance(state, id, "running", "Minecraft iniciado.", Some(pid), None);

    let stdout = child.stdout.take();
    let stderr = child.stderr.take();
    let log_out = log_path.clone();
    let out_task = tokio::spawn(async move {
        if let Some(stdout) = stdout {
            let file = tokio::fs::OpenOptions::new()
                .create(true)
                .append(true)
                .open(&log_out)
                .await;
            let Ok(file) = file else { return };
            let mut writer = tokio::io::BufWriter::new(file);
            let mut lines = BufReader::new(stdout).lines();
            while let Ok(Some(line)) = lines.next_line().await {
                let _ = writer.write_all(format!("[out] {line}\n").as_bytes()).await;
            }
            let _ = writer.flush().await;
        }
    });
    let log_err = log_path.clone();
    let err_task = tokio::spawn(async move {
        if let Some(stderr) = stderr {
            let file = tokio::fs::OpenOptions::new()
                .create(true)
                .append(true)
                .open(&log_err)
                .await;
            let Ok(file) = file else { return };
            let mut writer = tokio::io::BufWriter::new(file);
            let mut lines = BufReader::new(stderr).lines();
            while let Ok(Some(line)) = lines.next_line().await {
                let _ = writer.write_all(format!("[err] {line}\n").as_bytes()).await;
            }
            let _ = writer.flush().await;
        }
    });

    instance.last_played_at = Some(now_rfc3339());
    let instance_dir = PathBuf::from(&instance.instance_dir);
    let _ = crate::util::write_json_atomic(&instance_dir.join("instance.json"), &instance);

    if config.close_on_launch {
        if let Some(window) = state.app.get_webview_window("main") {
            let _ = window.hide();
        }
    }

    let state_clone = state.clone();
    let instance_id = id.to_string();
    let started = Instant::now();
    let was_hidden = config.close_on_launch;
    tokio::spawn(async move {
        let status = child.wait().await;
        let _ = out_task.await;
        let _ = err_task.await;
        state_clone.mark_stopped(&instance_id);
        let exit_code = status.ok().and_then(|s| s.code());
        let elapsed = started.elapsed().as_secs();
        let config = state_clone.config().await;
        if let Ok(mut instance) = instances::load_instance(&state_clone.paths, &config, &instance_id) {
            instance.play_time_seconds = instance.play_time_seconds.saturating_add(elapsed);
            instance.last_played_at = Some(now_rfc3339());
            instance.size_bytes = crate::instances::instance_size(&instance);
            let path = PathBuf::from(&instance.instance_dir).join("instance.json");
            let _ = crate::util::write_json_atomic(&path, &instance);
        }
        emit_instance(
            &state_clone,
            &instance_id,
            "stopped",
            "Minecraft se cerró.",
            None,
            exit_code,
        );
        if was_hidden {
            if let Some(window) = state_clone.app.get_webview_window("main") {
                let _ = window.show();
                let _ = window.set_focus();
            }
        }
    });

    Ok(pid)
}

/// Elimina `--clientId`/`--xuid` cuando su valor quedó vacío (sesiones No Premium),
/// para no pasar argumentos vacíos que algunas versiones del cliente rechazan.
fn strip_empty_value_flags(args: Vec<String>) -> Vec<String> {
    const FLAGS: [&str; 2] = ["--clientId", "--xuid"];
    let mut result = Vec::with_capacity(args.len());
    let mut iter = args.into_iter().peekable();
    while let Some(arg) = iter.next() {
        if FLAGS.contains(&arg.as_str()) {
            if let Some(next) = iter.peek() {
                if next.is_empty() {
                    iter.next();
                    continue;
                }
            }
        }
        result.push(arg);
    }
    result
}

fn substitute(value: &str, map: &HashMap<&str, String>) -> String {
    let mut result = value.to_string();
    for (key, replacement) in map {
        result = result.replace(&format!("${{{key}}}"), replacement);
    }
    result
}

fn emit_instance(
    state: &AppState,
    id: &str,
    status: &str,
    message: &str,
    pid: Option<u32>,
    exit_code: Option<i32>,
) {
    let _ = state.app.emit(
        "instance-event",
        InstanceEvent {
            instance_id: id.to_string(),
            state: status.to_string(),
            message: message.to_string(),
            pid,
            exit_code,
        },
    );
}

pub async fn stop_instance(state: &Arc<AppState>, id: &str) -> AppResult<()> {
    let pid = state
        .running_pid(id)
        .ok_or_else(|| AppError::Message("Minecraft no está en ejecución.".into()))?;
    #[cfg(windows)]
    {
        let status = tokio::process::Command::new("taskkill")
            .args(["/PID", &pid.to_string(), "/T", "/F"])
            .creation_flags(0x08000000)
            .status()
            .await?;
        if !status.success() {
            return Err(AppError::Message(format!(
                "No se pudo detener el proceso {pid}."
            )));
        }
    }
    #[cfg(not(windows))]
    {
        let status = tokio::process::Command::new("kill")
            .args(["-TERM", &pid.to_string()])
            .status()
            .await?;
        if !status.success() {
            return Err(AppError::Message(format!(
                "No se pudo detener el proceso {pid}."
            )));
        }
    }
    Ok(())
}

pub fn log_path_for(instance: &Instance) -> PathBuf {
    Path::new(&instance.game_dir).join("logs")
}

#[cfg(test)]
mod tests {
    use super::*;

    fn v(items: &[&str]) -> Vec<String> {
        items.iter().map(|s| s.to_string()).collect()
    }

    #[test]
    fn quita_flags_vacios_y_conserva_el_resto() {
        let args = v(&[
            "--username", "Steve", "--clientId", "", "--xuid", "", "--uuid", "abc", "--userType", "legacy",
        ]);
        assert_eq!(
            strip_empty_value_flags(args),
            v(&["--username", "Steve", "--uuid", "abc", "--userType", "legacy"])
        );
    }

    #[test]
    fn conserva_flags_con_valor() {
        let args = v(&["--clientId", "123", "--xuid", "999", "--userType", "msa"]);
        assert_eq!(strip_empty_value_flags(args.clone()), args);
    }

    #[test]
    fn sustituye_variables_de_sesion() {
        let mut map: HashMap<&str, String> = HashMap::new();
        map.insert("auth_player_name", "Steve".into());
        map.insert("user_type", "legacy".into());
        assert_eq!(
            substitute("--username ${auth_player_name} --userType ${user_type}", &map),
            "--username Steve --userType legacy"
        );
    }

    #[test]
    fn argumentos_modernos_de_sesion_offline() {
        // Forma habitual de `arguments.game` en versiones modernas.
        let template = v(&[
            "--username", "${auth_player_name}", "--uuid", "${auth_uuid}",
            "--accessToken", "${auth_access_token}", "--clientId", "${clientid}",
            "--xuid", "${auth_xuid}", "--userType", "${user_type}", "--version", "${version_name}",
        ]);
        let mut map: HashMap<&str, String> = HashMap::new();
        map.insert("auth_player_name", "Jugador_1".into());
        map.insert("auth_uuid", crate::accounts::offline_uuid("Jugador_1"));
        map.insert("auth_access_token", "0".into());
        map.insert("clientid", String::new());
        map.insert("auth_xuid", String::new());
        map.insert("user_type", "legacy".into());
        map.insert("version_name", "1.20.1".into());
        let args = strip_empty_value_flags(template.iter().map(|a| substitute(a, &map)).collect());
        let uuid = crate::accounts::offline_uuid("Jugador_1");
        assert_eq!(
            args,
            v(&[
                "--username", "Jugador_1", "--uuid", uuid.as_str(), "--accessToken", "0",
                "--userType", "legacy", "--version", "1.20.1",
            ])
        );
        assert!(!args.iter().any(|a| a.is_empty() || a.contains("${")));
    }
}
