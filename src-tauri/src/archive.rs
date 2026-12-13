use crate::error::{AppError, AppResult};
use crate::util::{safe_join, safe_relative_path};
use std::collections::HashSet;
use std::io::{Read, Write};
use std::path::{Path, PathBuf};

const MAX_ENTRIES: usize = 100_000;
const MAX_TOTAL_BYTES: u64 = 16 * 1024 * 1024 * 1024;

#[derive(Debug, Clone, Default)]
pub struct ExtractOptions {
    /// Solo se extraen rutas que empiecen por alguno de estos prefijos.
    /// El prefijo se elimina de la ruta final.
    pub strip_prefixes: Vec<String>,
    /// Rutas (relativas al destino) que no se sobrescriben si ya existen.
    pub protect: Vec<String>,
    /// Si se indica, se elimina este prefijo inicial de todas las rutas.
    pub strip_top: Option<String>,
}

impl ExtractOptions {
    pub fn overrides() -> Self {
        Self {
            strip_prefixes: vec!["overrides/".into(), "client-overrides/".into()],
            ..Default::default()
        }
    }

    pub fn with_protection(mut self) -> Self {
        self.protect = vec![
            "saves".into(),
            "logs".into(),
            "options.txt".into(),
            "servers.dat".into(),
            "screenshots".into(),
            "backups".into(),
        ];
        self
    }
}

pub async fn extract_zip_async(
    archive: PathBuf,
    destination: PathBuf,
    options: ExtractOptions,
) -> AppResult<Vec<String>> {
    tokio::task::spawn_blocking(move || extract_zip(&archive, &destination, &options))
        .await
        .map_err(|e| AppError::Message(format!("La extracción se interrumpió: {e}")))?
}

pub fn extract_zip(archive: &Path, destination: &Path, options: &ExtractOptions) -> AppResult<Vec<String>> {
    let file = std::fs::File::open(archive)?;
    let mut zip = zip::ZipArchive::new(file)?;
    if zip.len() > MAX_ENTRIES {
        return Err(AppError::Validation(
            "El ZIP contiene demasiadas entradas.".into(),
        ));
    }
    std::fs::create_dir_all(destination)?;
    let mut written = Vec::new();
    let mut seen = HashSet::new();
    let mut total: u64 = 0;

    for index in 0..zip.len() {
        let mut entry = zip.by_index(index)?;
        let raw_name = entry.name().to_string();
        if raw_name.ends_with('/') {
            continue;
        }
        if entry.is_symlink() {
            log::warn!("Ignorando enlace simbólico en ZIP: {raw_name}");
            continue;
        }
        if let Some(mode) = entry.unix_mode() {
            if mode & 0o170000 == 0o120000 {
                log::warn!("Ignorando enlace simbólico en ZIP: {raw_name}");
                continue;
            }
        }

        let normalized = raw_name.replace('\\', "/");
        let stripped = match apply_prefixes(&normalized, &options.strip_prefixes, options.strip_top.as_deref()) {
            Some(value) => value,
            None => continue,
        };
        if stripped.is_empty() {
            continue;
        }
        let relative = safe_relative_path(&stripped)?;
        let relative_string = relative.to_string_lossy().replace('\\', "/");
        if !seen.insert(relative_string.clone()) {
            return Err(AppError::Validation(format!(
                "El ZIP contiene una ruta duplicada: {relative_string}"
            )));
        }
        if is_protected(&relative_string, &options.protect) {
            let target = destination.join(&relative);
            if target.exists() {
                continue;
            }
        }

        total = total.saturating_add(entry.size());
        if total > MAX_TOTAL_BYTES {
            return Err(AppError::Validation(
                "El ZIP descomprimido excede el límite de seguridad.".into(),
            ));
        }

        let target = safe_join(destination, &relative_string)?;
        if let Some(parent) = target.parent() {
            std::fs::create_dir_all(parent)?;
        }
        let mut out = std::fs::File::create(&target)?;
        let mut buffer = [0u8; 64 * 1024];
        let mut entry_total: u64 = 0;
        loop {
            let read = entry.read(&mut buffer)?;
            if read == 0 {
                break;
            }
            entry_total += read as u64;
            if entry_total > entry.size().saturating_add(1024 * 1024) {
                return Err(AppError::Validation(format!(
                    "Entrada ZIP corrupta o sobredimensionada: {raw_name}"
                )));
            }
            out.write_all(&buffer[..read])?;
        }
        out.flush()?;
        written.push(relative_string);
    }

    Ok(written)
}

fn apply_prefixes(name: &str, prefixes: &[String], strip_top: Option<&str>) -> Option<String> {
    let mut current = name.replace('\\', "/");
    if let Some(top) = strip_top {
        let top = top.trim_end_matches('/');
        let with_slash = format!("{top}/");
        if let Some(rest) = current.strip_prefix(&with_slash) {
            current = rest.to_string();
        } else {
            return None;
        }
    }
    if prefixes.is_empty() {
        return Some(current);
    }
    for prefix in prefixes {
        let normalized = prefix.replace('\\', "/");
        if let Some(rest) = current.strip_prefix(&normalized) {
            return Some(rest.to_string());
        }
    }
    None
}

fn is_protected(relative: &str, protect: &[String]) -> bool {
    protect.iter().any(|p| {
        let p = p.replace('\\', "/");
        relative == p || relative.starts_with(&format!("{p}/"))
    })
}

/// Inspecciona el ZIP para detectar un único directorio raíz (por ejemplo
/// `.minecraft/`) y poder quitar ese prefijo de forma segura.
pub fn detect_single_root(archive: &Path) -> AppResult<Option<String>> {
    let file = std::fs::File::open(archive)?;
    let mut zip = zip::ZipArchive::new(file)?;
    let mut roots = HashSet::new();
    let mut has_root_file = false;
    for index in 0..zip.len().min(5000) {
        let entry = zip.by_index(index)?;
        let name = entry.name().replace('\\', "/");
        if name.ends_with('/') || name.is_empty() {
            continue;
        }
        let mut parts = name.split('/');
        let first = parts.next().unwrap_or_default();
        if parts.next().is_none() {
            has_root_file = true;
            break;
        }
        roots.insert(first.to_string());
    }
    if !has_root_file && roots.len() == 1 {
        let root = roots.into_iter().next().unwrap();
        if root == ".minecraft" || root == "minecraft" {
            return Ok(Some(root));
        }
    }
    Ok(None)
}

pub fn write_zip(
    destination: &Path,
    base_dir: &Path,
    prefix: Option<&str>,
    skip_top: &[&str],
    extra_files: &[(String, Vec<u8>)],
) -> AppResult<()> {
    if let Some(parent) = destination.parent() {
        std::fs::create_dir_all(parent)?;
    }
    let file = std::fs::File::create(destination)?;
    let mut zip = zip::ZipWriter::new(file);
    let options = zip::write::SimpleFileOptions::default()
        .compression_method(zip::CompressionMethod::Deflated)
        .unix_permissions(0o644);

    for (name, bytes) in extra_files {
        let clean = safe_relative_path(name)?;
        let name = clean.to_string_lossy().replace('\\', "/");
        zip.start_file(name, options)?;
        zip.write_all(bytes)?;
    }

    if base_dir.exists() {
        let base = base_dir.to_path_buf();
        for entry in walkdir::WalkDir::new(&base).follow_links(false) {
            let entry = entry.map_err(|e| AppError::Message(format!("Error al recorrer el perfil: {e}")))?;
            if !entry.file_type().is_file() {
                continue;
            }
            let rel = entry
                .path()
                .strip_prefix(&base)
                .map_err(|_| AppError::Message("Ruta de exportación inválida.".into()))?;
            let rel_string = rel.to_string_lossy().replace('\\', "/");
            let first = rel_string.split('/').next().unwrap_or_default();
            if skip_top.iter().any(|s| s.eq_ignore_ascii_case(first)) {
                continue;
            }
            let name = match prefix {
                Some(prefix) => format!("{}/{}", prefix.trim_end_matches('/'), rel_string),
                None => rel_string,
            };
            let clean = safe_relative_path(&name)?;
            let name = clean.to_string_lossy().replace('\\', "/");
            zip.start_file(name, options)?;
            let mut input = std::fs::File::open(entry.path())?;
            let mut buffer = [0u8; 64 * 1024];
            loop {
                let read = input.read(&mut buffer)?;
                if read == 0 {
                    break;
                }
                zip.write_all(&buffer[..read])?;
            }
        }
    }

    zip.finish()?;
    Ok(())
}

pub fn zip_entry_names(archive: &Path) -> AppResult<Vec<String>> {
    let file = std::fs::File::open(archive)?;
    let mut zip = zip::ZipArchive::new(file)?;
    let mut names = Vec::new();
    for index in 0..zip.len().min(2000) {
        let entry = zip.by_index(index)?;
        if !entry.is_dir() {
            names.push(entry.name().replace('\\', "/"));
        }
    }
    Ok(names)
}
