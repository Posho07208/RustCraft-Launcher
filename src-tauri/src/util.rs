use crate::error::{AppError, AppResult};
use regex::Regex;
use serde::Serialize;
use sha2::{Digest, Sha256};
use std::path::{Component, Path, PathBuf};
use std::sync::OnceLock;
use std::time::{SystemTime, UNIX_EPOCH};
use url::Url;

pub const USER_AGENT: &str = concat!(
    "RustCraftLauncher/",
    env!("CARGO_PKG_VERSION"),
    " (+https://github.com/rustcraft-launcher/rustcraft-launcher)"
);

pub fn now_rfc3339() -> String {
    chrono::Utc::now().to_rfc3339_opts(chrono::SecondsFormat::Secs, true)
}

pub fn unix_now() -> i64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_secs() as i64)
        .unwrap_or(0)
}

pub fn id_regex() -> &'static Regex {
    static RE: OnceLock<Regex> = OnceLock::new();
    RE.get_or_init(|| Regex::new(r"^[a-z0-9][a-z0-9._-]{1,63}$").expect("regex válido"))
}

pub fn validate_slug(value: &str, what: &str) -> AppResult<()> {
    if !id_regex().is_match(value) {
        return Err(AppError::Validation(format!(
            "{what} no válido: usa minúsculas, números, punto, guion o guion bajo (2-64 caracteres)."
        )));
    }
    Ok(())
}

/// Limpia un nombre legible y lo convierte en un slug estable.
pub fn slugify(value: &str) -> String {
    let mut out = String::with_capacity(value.len());
    let mut last_dash = false;
    for ch in value.chars().flat_map(char::to_lowercase) {
        if let Some(folded) = fold_ascii(ch) {
            out.push(folded);
            last_dash = false;
        } else if !last_dash && !out.is_empty() {
            out.push('-');
            last_dash = true;
        }
    }
    while out.ends_with('-') {
        out.pop();
    }
    if out.len() < 2 {
        out.push_str("-pack");
    }
    out.truncate(56);
    out
}

/// Convierte letras latinas acentuadas a su equivalente ASCII para generar IDs
/// estables y legibles (por ejemplo, «Clásico» → `clasico`).
fn fold_ascii(ch: char) -> Option<char> {
    Some(match ch {
        'a'..='z' | '0'..='9' => return Some(ch),
        'á' | 'à' | 'â' | 'ä' | 'ã' | 'å' | 'ā' | 'ă' | 'ą' | 'æ' => 'a',
        'é' | 'è' | 'ê' | 'ë' | 'ē' | 'ė' | 'ę' | 'ě' => 'e',
        'í' | 'ì' | 'î' | 'ï' | 'ī' | 'į' => 'i',
        'ó' | 'ò' | 'ô' | 'ö' | 'õ' | 'ō' | 'ő' | 'ø' | 'œ' => 'o',
        'ú' | 'ù' | 'û' | 'ü' | 'ū' | 'ű' | 'ů' => 'u',
        'ñ' | 'ń' | 'ň' => 'n',
        'ç' | 'ć' | 'č' => 'c',
        'ý' | 'ÿ' => 'y',
        'š' | 'ß' => 's',
        'ž' => 'z',
        'ď' | 'đ' | 'ð' => 'd',
        'ľ' | 'ł' => 'l',
        'ť' | 'þ' => 't',
        'ř' => 'r',
        _ => return None,
    })
}

pub fn sanitize_file_name(value: &str) -> AppResult<String> {
    let value = value.replace('\\', "/");
    let candidate = value.rsplit('/').next().unwrap_or_default();
    if candidate.is_empty()
        || candidate == "."
        || candidate == ".."
        || candidate.contains('\0')
        || candidate.contains(':')
    {
        return Err(AppError::Validation(format!(
            "Nombre de archivo no válido: {value}"
        )));
    }
    if candidate.len() > 180 {
        return Err(AppError::Validation(
            "El nombre de archivo es demasiado largo.".into(),
        ));
    }
    Ok(candidate.to_string())
}

/// Convierte una ruta relativa de un ZIP o de un modpack en una ruta segura.
/// Rechaza rutas absolutas, unidades de Windows, `..`, enlaces simbólicos y
/// cualquier componente que intente escapar del directorio destino.
pub fn safe_relative_path(value: &str) -> AppResult<PathBuf> {
    let normalized = value.replace('\\', "/");
    if normalized.is_empty()
        || normalized.starts_with('/')
        || normalized.starts_with("//")
        || normalized.contains('\0')
        || normalized.contains(':')
    {
        return Err(AppError::Validation(format!(
            "Ruta insegura dentro del paquete: {value}"
        )));
    }

    let path = Path::new(&normalized);
    let mut clean = PathBuf::new();
    for component in path.components() {
        match component {
            Component::Normal(part) => {
                let part = part.to_string_lossy();
                if part.is_empty() {
                    continue;
                }
                clean.push(part.as_ref());
            }
            _ => {
                return Err(AppError::Validation(format!(
                    "Ruta insegura dentro del paquete: {value}"
                )));
            }
        }
    }

    if clean.as_os_str().is_empty() {
        return Err(AppError::Validation("Ruta vacía dentro del paquete.".into()));
    }
    Ok(clean)
}

/// Une una ruta relativa validada a una raíz, comprobando el resultado final.
pub fn safe_join(root: &Path, relative: &str) -> AppResult<PathBuf> {
    let rel = safe_relative_path(relative)?;
    let joined = root.join(rel);
    let canonical_root = normalize_for_compare(root);
    let canonical_joined = normalize_for_compare(&joined);
    if !canonical_joined.starts_with(&canonical_root) {
        return Err(AppError::Validation(format!(
            "La ruta escapa del directorio permitido: {relative}"
        )));
    }
    Ok(joined)
}

/// Normalización léxica (sin tocar el disco) para comparar rutas.
pub fn normalize_for_compare(path: &Path) -> PathBuf {
    let mut out = PathBuf::new();
    for component in path.components() {
        match component {
            Component::CurDir => {}
            Component::ParentDir => {
                out.pop();
            }
            other => out.push(other.as_os_str()),
        }
    }
    if out.as_os_str().is_empty() {
        PathBuf::from(".")
    } else {
        out
    }
}

pub fn validate_https_url(value: &str, what: &str) -> AppResult<Url> {
    let url = Url::parse(value)?;
    let secure = url.scheme() == "https";
    let local_debug = cfg!(debug_assertions)
        && url.scheme() == "http"
        && matches!(url.host_str(), Some("localhost") | Some("127.0.0.1"));
    if !secure && !local_debug {
        return Err(AppError::Validation(format!(
            "{what} debe usar HTTPS: {value}"
        )));
    }
    if url.username() != "" || url.password().is_some() {
        return Err(AppError::Validation(format!(
            "{what} no puede incluir credenciales en la URL."
        )));
    }
    Ok(url)
}

pub fn validate_sha256(value: &str) -> AppResult<()> {
    if value.len() != 64 || !value.chars().all(|c| c.is_ascii_hexdigit()) {
        return Err(AppError::Validation(
            "El SHA-256 debe ser una cadena hexadecimal de 64 caracteres.".into(),
        ));
    }
    Ok(())
}

pub fn sha256_hex(bytes: &[u8]) -> String {
    let mut hasher = Sha256::new();
    hasher.update(bytes);
    hex::encode(hasher.finalize())
}

pub async fn sha256_file(path: &Path) -> AppResult<(String, u64)> {
    let mut file = tokio::fs::File::open(path).await?;
    let mut hasher = Sha256::new();
    let mut size = 0u64;
    let mut buf = vec![0u8; 1024 * 1024];
    use tokio::io::AsyncReadExt;
    loop {
        let n = file.read(&mut buf).await?;
        if n == 0 {
            break;
        }
        hasher.update(&buf[..n]);
        size += n as u64;
    }
    Ok((hex::encode(hasher.finalize()), size))
}

pub fn write_json_atomic<T: Serialize>(path: &Path, value: &T) -> AppResult<()> {
    let bytes = serde_json::to_vec_pretty(value)?;
    write_bytes_atomic(path, &bytes)
}

pub fn read_json<T: serde::de::DeserializeOwned>(path: &Path) -> AppResult<T> {
    let bytes = std::fs::read(path)?;
    Ok(serde_json::from_slice(&bytes)?)
}

/// Escritura atómica en Windows: escribe a un temporal en el mismo volumen,
/// reemplaza el destino y conserva un respaldo si el reemplazo falla.
pub fn write_bytes_atomic(path: &Path, bytes: &[u8]) -> AppResult<()> {
    if let Some(parent) = path.parent() {
        std::fs::create_dir_all(parent)?;
    }
    let tmp = path.with_extension(format!(
        "{}.tmp-{}",
        path.extension()
            .and_then(|e| e.to_str())
            .unwrap_or("data"),
        uuid::Uuid::new_v4().simple()
    ));
    {
        use std::io::Write;
        let mut file = std::fs::File::create(&tmp)?;
        file.write_all(bytes)?;
        file.sync_all()?;
    }

    let backup = path.with_extension("bak-rustcraft");
    if path.exists() {
        let _ = std::fs::remove_file(&backup);
        if let Err(e) = std::fs::rename(path, &backup) {
            let _ = std::fs::remove_file(&tmp);
            return Err(AppError::Io(e));
        }
    }
    match std::fs::rename(&tmp, path) {
        Ok(()) => {
            let _ = std::fs::remove_file(&backup);
            Ok(())
        }
        Err(e) => {
            let _ = std::fs::rename(&backup, path);
            let _ = std::fs::remove_file(&tmp);
            Err(AppError::Io(e))
        }
    }
}

pub fn copy_dir_filtered(
    source: &Path,
    dest: &Path,
    skip_top: &[&str],
) -> AppResult<()> {
    let source = source.to_path_buf();
    let dest = dest.to_path_buf();
    for entry in walkdir::WalkDir::new(&source).follow_links(false) {
        let entry = entry.map_err(|e| AppError::Message(format!("No se pudo leer {source:?}: {e}")))?;
        let rel = entry
            .path()
            .strip_prefix(&source)
            .map_err(|_| AppError::Message("Ruta de origen inválida.".into()))?;
        if rel.as_os_str().is_empty() {
            continue;
        }
        if rel
            .components()
            .next()
            .and_then(|c| c.as_os_str().to_str())
            .map(|first| skip_top.iter().any(|s| s.eq_ignore_ascii_case(first)))
            .unwrap_or(false)
        {
            continue;
        }
        let target = dest.join(rel);
        if entry.file_type().is_dir() {
            std::fs::create_dir_all(&target)?;
        } else if entry.file_type().is_file() {
            if let Some(parent) = target.parent() {
                std::fs::create_dir_all(parent)?;
            }
            std::fs::copy(entry.path(), &target)?;
        }
    }
    Ok(())
}

pub fn dir_size(path: &Path) -> u64 {
    if !path.exists() {
        return 0;
    }
    walkdir::WalkDir::new(path)
        .follow_links(false)
        .into_iter()
        .filter_map(Result::ok)
        .filter(|e| e.file_type().is_file())
        .filter_map(|e| e.metadata().ok().map(|m| m.len()))
        .sum()
}

pub fn human_bytes(bytes: u64) -> String {
    const UNITS: [&str; 5] = ["B", "KB", "MB", "GB", "TB"];
    let mut value = bytes as f64;
    let mut unit = 0;
    while value >= 1024.0 && unit < UNITS.len() - 1 {
        value /= 1024.0;
        unit += 1;
    }
    if unit == 0 {
        format!("{} {}", bytes, UNITS[unit])
    } else {
        format!("{value:.1} {}", UNITS[unit])
    }
}

/// Copia el hash de un archivo existente sin cargarlo en memoria.
pub async fn hash_matches(path: &Path, expected_sha1: Option<&str>, expected_sha256: Option<&str>) -> bool {
    if !path.exists() {
        return false;
    }
    if expected_sha1.is_none() && expected_sha256.is_none() {
        return true;
    }
    if let Some(expected) = expected_sha1 {
        use sha1::Digest as _;
        let mut file = match tokio::fs::File::open(path).await {
            Ok(f) => f,
            Err(_) => return false,
        };
        let mut hasher = sha1::Sha1::new();
        let mut buf = vec![0u8; 256 * 1024];
        use tokio::io::AsyncReadExt;
        loop {
            match file.read(&mut buf).await {
                Ok(0) => break,
                Ok(n) => hasher.update(&buf[..n]),
                Err(_) => return false,
            }
        }
        if hex::encode(hasher.finalize()) != expected.to_ascii_lowercase() {
            return false;
        }
    }
    if let Some(expected) = expected_sha256 {
        match sha256_file(path).await {
            Ok((hash, _)) => {
                if hash != expected.to_ascii_lowercase() {
                    return false;
                }
            }
            Err(_) => return false,
        }
    }
    true
}

/// Comparación natural de versiones tipo `1.21.1`, `21.1.268` o `0.16.10`.
/// No depende de semver porque los loaders y modpacks usan formatos variados.
pub fn version_cmp(a: &str, b: &str) -> std::cmp::Ordering {
    fn parts(value: &str) -> (Vec<u64>, String) {
        let cleaned = value.trim().trim_start_matches(['v', 'V']);
        let core = cleaned
            .split(['-', '+'])
            .next()
            .unwrap_or(cleaned)
            .to_string();
        let nums = core
            .split('.')
            .map(|p| p.parse::<u64>().unwrap_or(0))
            .collect::<Vec<_>>();
        let suffix = cleaned
            .split_once('-')
            .map(|(_, s)| s.to_string())
            .unwrap_or_default();
        (nums, suffix)
    }
    let (nums_a, suffix_a) = parts(a);
    let (nums_b, suffix_b) = parts(b);
    let max = nums_a.len().max(nums_b.len());
    for i in 0..max {
        let x = nums_a.get(i).copied().unwrap_or(0);
        let y = nums_b.get(i).copied().unwrap_or(0);
        match x.cmp(&y) {
            std::cmp::Ordering::Equal => {}
            other => return other,
        }
    }
    // Una versión con sufijo (pre-release) es anterior a la estable.
    match (suffix_a.is_empty(), suffix_b.is_empty()) {
        (true, true) => std::cmp::Ordering::Equal,
        (true, false) => std::cmp::Ordering::Greater,
        (false, true) => std::cmp::Ordering::Less,
        (false, false) => suffix_a.cmp(&suffix_b),
    }
}

pub fn is_version_newer(current: &str, candidate: &str) -> bool {
    version_cmp(candidate, current) == std::cmp::Ordering::Greater
}

/// Divide argumentos respetando comillas simples y dobles.
pub fn split_args(input: &str) -> Vec<String> {
    let mut args = Vec::new();
    let mut current = String::new();
    let mut quote: Option<char> = None;
    let mut escaped = false;
    for ch in input.chars() {
        if escaped {
            current.push(ch);
            escaped = false;
            continue;
        }
        if ch == '\\' && quote == Some('"') {
            escaped = true;
            continue;
        }
        if let Some(q) = quote {
            if ch == q {
                quote = None;
            } else {
                current.push(ch);
            }
        } else if ch == '"' || ch == '\'' {
            quote = Some(ch);
        } else if ch.is_whitespace() {
            if !current.is_empty() {
                args.push(std::mem::take(&mut current));
            }
        } else {
            current.push(ch);
        }
    }
    if !current.is_empty() {
        args.push(current);
    }
    args
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::cmp::Ordering;

    #[test]
    fn rejects_traversal() {
        assert!(safe_relative_path("mods/ok.jar").is_ok());
        assert!(safe_relative_path("../evil.jar").is_err());
        assert!(safe_relative_path("mods/../../evil.jar").is_err());
        assert!(safe_relative_path("C:\\Windows\\evil.dll").is_err());
        assert!(safe_relative_path("/etc/passwd").is_err());
        assert!(safe_relative_path("mods\\sub\\ok.jar").is_ok());
    }

    #[test]
    fn slug_is_safe() {
        let slug = slugify("Mi Modpack Increíble!!");
        assert!(id_regex().is_match(&slug));
        assert_eq!(slug, "mi-modpack-incre-ble");
    }

    #[test]
    fn urls_require_https() {
        assert!(validate_https_url("https://example.com/pack.mrpack", "Descarga").is_ok());
        assert!(validate_https_url("http://example.com/pack.mrpack", "Descarga").is_err());
        assert!(validate_https_url("https://user:pass@example.com/x", "Descarga").is_err());
    }
}
