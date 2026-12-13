use crate::download::DownloadSpec;
use crate::error::{AppError, AppResult};
use crate::models::{AppConfig, JavaRuntime};
use crate::paths::AppPaths;
use crate::state::AppState;
use crate::util::{validate_https_url, USER_AGENT};
use serde::Deserialize;
use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::process::Stdio;
use std::sync::OnceLock;
use std::time::Duration;
use tokio::process::Command;

#[derive(Debug, Clone)]
pub struct JavaInfo {
    pub path: PathBuf,
    pub version: String,
    pub major: u32,
    pub vendor: String,
    pub arch: String,
    pub managed: bool,
}

impl JavaInfo {
    pub fn to_runtime(&self) -> JavaRuntime {
        JavaRuntime {
            path: self.path.to_string_lossy().to_string(),
            version: self.version.clone(),
            major: self.major,
            vendor: self.vendor.clone(),
            arch: self.arch.clone(),
            managed: self.managed,
            compatible: true,
        }
    }
}

static JAVA_INSTALL_LOCK: OnceLock<tokio::sync::Mutex<()>> = OnceLock::new();

fn hide_console(command: &mut Command) {
    #[cfg(windows)]
    {
        command.creation_flags(0x08000000); // CREATE_NO_WINDOW
    }
    #[cfg(not(windows))]
    {
        let _ = command;
    }
}

pub async fn probe_java(path: &Path) -> AppResult<JavaInfo> {
    if !path.is_file() {
        return Err(AppError::Validation(format!(
            "No se encontró el ejecutable de Java: {}",
            path.display()
        )));
    }
    let mut command = Command::new(path);
    command
        .arg("-XshowSettings:properties")
        .arg("-version")
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped());
    hide_console(&mut command);
    let output = tokio::time::timeout(Duration::from_secs(25), command.output())
        .await
        .map_err(|_| AppError::Message("Java tardó demasiado en responder.".into()))??;
    let mut text = String::from_utf8_lossy(&output.stderr).to_string();
    text.push('\n');
    text.push_str(&String::from_utf8_lossy(&output.stdout));

    let mut version = None;
    let mut major = None;
    let mut vendor = "Desconocido".to_string();
    let mut arch = "x64".to_string();
    for line in text.lines() {
        let line = line.trim();
        if let Some(value) = line.strip_prefix("java.specification.version = ") {
            let value = value.trim();
            major = parse_major(value);
            if version.is_none() {
                version = Some(value.to_string());
            }
        } else if let Some(value) = line.strip_prefix("java.version = ") {
            version = Some(value.trim().to_string());
        } else if let Some(value) = line.strip_prefix("java.vendor = ") {
            vendor = value.trim().to_string();
        } else if let Some(value) = line.strip_prefix("os.arch = ") {
            arch = value.trim().to_string();
        }
    }
    let major = major.ok_or_else(|| {
        AppError::Message(format!(
            "No se pudo determinar la versión de Java en {}.",
            path.display()
        ))
    })?;
    Ok(JavaInfo {
        path: path.to_path_buf(),
        version: version.unwrap_or_else(|| major.to_string()),
        major,
        vendor,
        arch,
        managed: false,
    })
}

fn parse_major(value: &str) -> Option<u32> {
    let value = value.trim();
    if let Some(rest) = value.strip_prefix("1.") {
        return rest.split('.').next()?.parse().ok();
    }
    value.split('.').next()?.parse().ok()
}

pub fn java_executable(home: &Path) -> PathBuf {
    #[cfg(windows)]
    {
        home.join("bin").join("java.exe")
    }
    #[cfg(not(windows))]
    {
        home.join("bin").join("java")
    }
}

fn candidate_roots(paths: &AppPaths, config: &AppConfig) -> Vec<PathBuf> {
    let mut roots = Vec::new();
    if let Some(java_home) = std::env::var_os("JAVA_HOME") {
        roots.push(PathBuf::from(java_home));
    }
    if let Some(path) = &config.java_path {
        let p = PathBuf::from(path);
        if p.is_file() {
            roots.push(p);
        } else {
            roots.push(p);
        }
    }
    roots.push(paths.java_dir());

    #[cfg(windows)]
    {
        for base in [
            "C:\\Program Files\\Java",
            "C:\\Program Files\\Eclipse Adoptium",
            "C:\\Program Files\\AdoptOpenJDK",
            "C:\\Program Files\\Microsoft",
            "C:\\Program Files\\Zulu",
            "C:\\Program Files\\BellSoft",
            "C:\\Program Files\\Amazon Corretto",
            "C:\\Program Files\\Semeru",
            "C:\\Program Files\\IBM\\Semeru",
            "C:\\Program Files (x86)\\Java",
            "C:\\Program Files (x86)\\Eclipse Adoptium",
            "C:\\Program Files (x86)\\Minecraft Launcher\\runtime",
        ] {
            roots.push(PathBuf::from(base));
        }
        if let Some(local) = std::env::var_os("LOCALAPPDATA") {
            let local = PathBuf::from(local);
            roots.push(local.join("Programs").join("Eclipse Adoptium"));
            roots.push(local.join("Programs").join("Microsoft"));
            roots.push(local.join("Programs").join("Zulu"));
        }
        if let Some(appdata) = std::env::var_os("APPDATA") {
            roots.push(PathBuf::from(appdata).join(".minecraft").join("runtime"));
        }
        if let Some(profile) = std::env::var_os("USERPROFILE") {
            roots.push(PathBuf::from(profile).join(".jdks"));
        }
    }
    #[cfg(target_os = "macos")]
    {
        roots.push(PathBuf::from("/Library/Java/JavaVirtualMachines"));
        roots.push(PathBuf::from("/System/Library/Java/JavaVirtualMachines"));
    }
    #[cfg(all(unix, not(target_os = "macos")))]
    {
        roots.push(PathBuf::from("/usr/lib/jvm"));
        roots.push(PathBuf::from("/opt/java"));
    }
    roots
}

fn find_java_in_root(root: &Path, max_depth: usize) -> Vec<PathBuf> {
    let mut found = Vec::new();
    if !root.exists() {
        return found;
    }
    if root.is_file() {
        found.push(root.to_path_buf());
        return found;
    }
    for entry in walkdir::WalkDir::new(root)
        .max_depth(max_depth)
        .follow_links(false)
        .into_iter()
        .filter_map(Result::ok)
    {
        if entry.file_type().is_file()
            && entry
                .file_name()
                .to_string_lossy()
                .eq_ignore_ascii_case(if cfg!(windows) { "java.exe" } else { "java" })
            && entry
                .path()
                .parent()
                .and_then(|p| p.file_name())
                .map(|n| n.eq_ignore_ascii_case("bin"))
                .unwrap_or(false)
        {
            found.push(entry.path().to_path_buf());
        }
    }
    found
}

fn path_java_candidates() -> Vec<PathBuf> {
    let mut result = Vec::new();
    let command = if cfg!(windows) { "where" } else { "which" };
    if let Ok(output) = std::process::Command::new(command).arg("java").output() {
        if output.status.success() {
            for line in String::from_utf8_lossy(&output.stdout).lines() {
                let trimmed = line.trim();
                if !trimmed.is_empty() {
                    result.push(PathBuf::from(trimmed));
                }
            }
        }
    }
    result
}

pub async fn detect_all(state: &AppState) -> Vec<JavaInfo> {
    let config = state.config().await;
    let mut candidates: Vec<PathBuf> = path_java_candidates();
    for root in candidate_roots(&state.paths, &config) {
        candidates.extend(find_java_in_root(&root, 5));
    }
    let managed_root = state.paths.java_dir();
    let mut seen = HashMap::new();
    for path in candidates {
        if !path.is_file() {
            continue;
        }
        let canonical = path.canonicalize().unwrap_or_else(|_| path.clone());
        if seen.contains_key(&canonical) {
            continue;
        }
        match probe_java(&path).await {
            Ok(mut info) => {
                info.managed = path.starts_with(&managed_root);
                seen.insert(canonical, info);
            }
            Err(error) => {
                log::debug!("Java descartado {}: {error}", path.display());
            }
        }
    }
    let mut runtimes: Vec<JavaInfo> = seen.into_values().collect();
    runtimes.sort_by(|a, b| b.major.cmp(&a.major).then_with(|| a.path.cmp(&b.path)));
    runtimes
}

pub async fn resolve_java(
    state: &AppState,
    required_major: u32,
    instance_override: Option<&str>,
) -> AppResult<JavaInfo> {
    let config = state.config().await;
    if let Some(path) = instance_override
        .map(str::trim)
        .filter(|p| !p.is_empty())
        .map(PathBuf::from)
    {
        let info = probe_java(&path).await?;
        if info.major < required_major {
            return Err(AppError::Validation(format!(
                "El Java seleccionado ({}) es la versión {} y este perfil necesita Java {}.",
                path.display(),
                info.major,
                required_major
            )));
        }
        return Ok(info);
    }
    if let Some(path) = config
        .java_path
        .as_deref()
        .map(str::trim)
        .filter(|p| !p.is_empty())
        .map(PathBuf::from)
    {
        if let Ok(info) = probe_java(&path).await {
            if info.major >= required_major {
                return Ok(info);
            }
        }
    }

    let runtimes = detect_all(state).await;
    if let Some(exact) = runtimes
        .iter()
        .find(|j| j.major == required_major && j.managed)
        .or_else(|| runtimes.iter().find(|j| j.major == required_major))
    {
        return Ok(exact.clone());
    }
    if let Some(compatible) = runtimes.iter().find(|j| j.major >= required_major) {
        return Ok(compatible.clone());
    }

    if config.auto_java {
        return install_temurin(state, required_major).await;
    }
    Err(AppError::Validation(format!(
        "No hay Java {required_major} instalado. Activa la descarga automática de Java en Configuración o selecciona un ejecutable manualmente."
    )))
}

pub async fn install_temurin(state: &AppState, major: u32) -> AppResult<JavaInfo> {
    if !(8..=30).contains(&major) {
        return Err(AppError::Validation(format!(
            "Versión de Java no admitida para descarga automática: {major}"
        )));
    }
    let lock = JAVA_INSTALL_LOCK.get_or_init(|| tokio::sync::Mutex::new(()));
    let _guard = lock.lock().await;

    // Otra tarea pudo terminar la instalación mientras esperábamos el lock.
    let target = state.paths.java_dir().join(format!("temurin-{major}"));
    let executable = java_executable(&target);
    if executable.is_file() {
        if let Ok(mut info) = probe_java(&executable).await {
            info.managed = true;
            return Ok(info);
        }
    }

    emit_java_progress(state, major, "Consultando Adoptium...", 0.0);
    let url = format!(
        "https://api.adoptium.net/v3/assets/latest/{major}/hotspot?architecture=x64&image_type=jre&os=windows&vendor=eclipse&project=jdk"
    );
    let response = state
        .http
        .get(&url)
        .header(reqwest::header::USER_AGENT, USER_AGENT)
        .header(reqwest::header::ACCEPT, "application/json")
        .send()
        .await?;
    if !response.status().is_success() {
        return Err(AppError::Network(format!(
            "Adoptium respondió HTTP {} al buscar Java {major}.",
            response.status()
        )));
    }
    let assets: Vec<AdoptiumAsset> = response.json().await?;
    let asset = assets
        .into_iter()
        .find(|a| {
            a.binary.image_type.eq_ignore_ascii_case("jre")
                && a.binary.os.eq_ignore_ascii_case("windows")
                && (a.binary.architecture.eq_ignore_ascii_case("x64")
                    || a.binary.architecture.eq_ignore_ascii_case("x86_64"))
        })
        .ok_or_else(|| {
            AppError::NotFound(format!(
                "Adoptium no ofrece un JRE {major} para Windows x64."
            ))
        })?;
    validate_https_url(&asset.binary.package.link, "La descarga de Java")?;

    let downloads = state.paths.java_dir().join("downloads");
    std::fs::create_dir_all(&downloads)?;
    let archive = downloads.join(format!("temurin-{major}.zip"));
    emit_java_progress(state, major, "Descargando Java...", 5.0);
    let spec = DownloadSpec::new(
        format!("java:{major}"),
        format!("Temurin JRE {major}"),
        asset.binary.package.link.clone(),
        archive.clone(),
    )
    .sha256(Some(asset.binary.package.checksum.clone()))
    .size(Some(asset.binary.package.size));
    state.downloads.download_file(spec).await?;

    emit_java_progress(state, major, "Extrayendo Java...", 80.0);
    let temp = state
        .paths
        .java_dir()
        .join(format!(".install-{major}-{}", uuid::Uuid::new_v4().simple()));
    let _ = std::fs::remove_dir_all(&temp);
    std::fs::create_dir_all(&temp)?;
    crate::archive::extract_zip_async(archive.clone(), temp.clone(), crate::archive::ExtractOptions::default())
        .await?;

    let mut found_home = None;
    for entry in walkdir::WalkDir::new(&temp)
        .max_depth(4)
        .follow_links(false)
        .into_iter()
        .filter_map(Result::ok)
    {
        if entry.file_type().is_dir() && java_executable(entry.path()).is_file() {
            found_home = Some(entry.path().to_path_buf());
            break;
        }
    }
    let found_home = found_home.ok_or_else(|| {
        AppError::Message("El JRE descargado no contiene bin/java.exe.".into())
    })?;

    if target.exists() {
        tokio::fs::remove_dir_all(&target).await?;
    }
    tokio::fs::rename(&found_home, &target).await.or_else(|_| {
        std::fs::rename(&found_home, &target)
    })?;
    let _ = tokio::fs::remove_dir_all(&temp).await;
    let _ = tokio::fs::remove_file(&archive).await;

    let mut info = probe_java(&executable).await?;
    info.managed = true;
    emit_java_progress(state, major, "Java listo.", 100.0);
    Ok(info)
}

fn emit_java_progress(state: &AppState, major: u32, message: &str, percent: f64) {
    use tauri::Emitter;
    let _ = state.app.emit(
        "java-progress",
        serde_json::json!({
            "major": major,
            "message": message,
            "percent": percent,
        }),
    );
}

#[derive(Debug, Deserialize)]
struct AdoptiumAsset {
    binary: AdoptiumBinary,
}

#[derive(Debug, Deserialize)]
struct AdoptiumBinary {
    package: AdoptiumPackage,
    image_type: String,
    os: String,
    architecture: String,
}

#[derive(Debug, Deserialize)]
struct AdoptiumPackage {
    checksum: String,
    #[allow(dead_code)]
    name: String,
    link: String,
    size: u64,
}
