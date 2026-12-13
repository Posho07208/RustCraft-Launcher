use crate::catalog;
use crate::error::{AppError, AppResult};
use crate::models::{
    GithubConfig, GithubStatus, HashResult, IconUpload, PublishRequest, PublishResult,
};
use crate::secrets;
use crate::state::AppState;
use crate::util::{
    now_rfc3339, safe_relative_path, sha256_file, validate_slug, USER_AGENT,
};
use base64::engine::general_purpose::STANDARD as BASE64;
use base64::Engine as _;
use serde::Deserialize;
use std::path::Path;

const API: &str = "https://api.github.com";
const MAX_ICON_BYTES: usize = 3 * 1024 * 1024;

#[derive(Debug, Deserialize)]
struct GhUser {
    login: String,
    #[serde(default)]
    name: Option<String>,
}

#[derive(Debug, Deserialize)]
struct GhRepo {
    #[serde(default)]
    permissions: Option<GhPermissions>,
    #[serde(default)]
    full_name: Option<String>,
}

#[derive(Debug, Deserialize, Default)]
struct GhPermissions {
    #[serde(default)]
    push: bool,
    #[serde(default)]
    admin: bool,
}

#[derive(Debug, Deserialize)]
struct GhRef {
    object: GhRefObject,
}

#[derive(Debug, Deserialize)]
struct GhRefObject {
    sha: String,
}

#[derive(Debug, Deserialize)]
struct GhCommit {
    tree: GhRefObject,
}

#[derive(Debug, Deserialize)]
struct GhContent {
    #[serde(default)]
    content: String,
    #[serde(default)]
    sha: String,
}

#[derive(Debug, Deserialize)]
struct GhBlob {
    sha: String,
}

#[derive(Debug, Deserialize)]
struct GhTree {
    sha: String,
}

#[derive(Debug, Deserialize)]
struct GhCreatedCommit {
    sha: String,
}

#[derive(Debug, Deserialize)]
struct GhError {
    #[serde(default)]
    message: String,
}

struct GhClient<'a> {
    http: &'a reqwest::Client,
    token: String,
}

impl GhClient<'_> {
    async fn request(
        &self,
        method: reqwest::Method,
        path: &str,
        body: Option<serde_json::Value>,
    ) -> AppResult<reqwest::Response> {
        let url = format!("{API}{path}");
        let mut request = self
            .http
            .request(method, url)
            .header(reqwest::header::USER_AGENT, USER_AGENT)
            .header(reqwest::header::ACCEPT, "application/vnd.github+json")
            .header("X-GitHub-Api-Version", "2022-11-28")
            .bearer_auth(&self.token)
            .timeout(std::time::Duration::from_secs(60));
        if let Some(body) = body {
            request = request.json(&body);
        }
        let response = request.send().await?;
        if !response.status().is_success() {
            let status = response.status();
            let text = response.text().await.unwrap_or_default();
            let message = serde_json::from_str::<GhError>(&text)
                .map(|e| e.message)
                .unwrap_or_else(|_| text.chars().take(300).collect());
            let hint = match status.as_u16() {
                401 => " Token de GitHub inválido o expirado.",
                403 => " El token no tiene permisos de escritura o se agotó el límite de la API.",
                404 => " Repositorio, rama o ruta no encontrada. Revisa la configuración.",
                409 => " Conflicto de rama; actualiza e inténtalo de nuevo.",
                _ => "",
            };
            return Err(AppError::Github(format!(
                "GitHub respondió HTTP {status}: {message}{hint}"
            )));
        }
        Ok(response)
    }

    async fn user(&self) -> AppResult<GhUser> {
        Ok(self
            .request(reqwest::Method::GET, "/user", None)
            .await?
            .json()
            .await?)
    }

    async fn repo(&self, owner: &str, repo: &str) -> AppResult<GhRepo> {
        Ok(self
            .request(
                reqwest::Method::GET,
                &format!("/repos/{owner}/{repo}"),
                None,
            )
            .await?
            .json()
            .await?)
    }

    async fn contents(
        &self,
        owner: &str,
        repo: &str,
        path: &str,
        branch: &str,
    ) -> AppResult<Option<(String, String)>> {
        let encoded_path = encode_path(path);
        let response = self
            .http
            .get(format!(
                "{API}/repos/{owner}/{repo}/contents/{encoded_path}?ref={branch}"
            ))
            .header(reqwest::header::USER_AGENT, USER_AGENT)
            .header(reqwest::header::ACCEPT, "application/vnd.github+json")
            .header("X-GitHub-Api-Version", "2022-11-28")
            .bearer_auth(&self.token)
            .send()
            .await?;
        if response.status() == reqwest::StatusCode::NOT_FOUND {
            return Ok(None);
        }
        if !response.status().is_success() {
            return Err(AppError::Github(format!(
                "No se pudo leer {path} del repositorio (HTTP {}).",
                response.status()
            )));
        }
        let content: GhContent = response.json().await?;
        let cleaned: String = content.content.chars().filter(|c| !c.is_whitespace()).collect();
        let bytes = BASE64
            .decode(cleaned)
            .map_err(|e| AppError::Github(format!("Contenido base64 inválido de GitHub: {e}")))?;
        let text = String::from_utf8(bytes)
            .map_err(|_| AppError::Github("El archivo remoto no es UTF-8.".into()))?;
        Ok(Some((text, content.sha)))
    }
}

fn encode_path(path: &str) -> String {
    path.split('/')
        .map(|segment| {
            segment
                .bytes()
                .map(|b| {
                    if b.is_ascii_alphanumeric() || matches!(b, b'-' | b'_' | b'.' | b'~') {
                        (b as char).to_string()
                    } else {
                        format!("%{b:02X}")
                    }
                })
                .collect::<String>()
        })
        .collect::<Vec<_>>()
        .join("/")
}

pub async fn status(state: &AppState) -> GithubStatus {
    let config = state.config().await;
    let has_token = secrets::get_github_token().ok().flatten().is_some();
    let configured = !config.github.owner.is_empty() && !config.github.repo.is_empty();
    let connected = has_token && config.github.login.is_some();
    GithubStatus {
        configured,
        connected,
        login: config.github.login.clone(),
        owner: config.github.owner.clone(),
        repo: config.github.repo.clone(),
        branch: config.github.branch.clone(),
        catalog_path: config.github.catalog_path.clone(),
        catalog_url: crate::catalog::catalog_url(&config),
        can_publish: connected && configured,
        message: if !has_token {
            Some("Conecta un token de GitHub con permiso Contents: write.".into())
        } else if !configured {
            Some("Indica el propietario y el repositorio del catálogo.".into())
        } else {
            None
        },
    }
}

pub async fn connect(state: &AppState, token: &str) -> AppResult<GithubStatus> {
    let token = token.trim();
    if token.len() < 20 || token.len() > 255 || token.chars().any(|c| c.is_whitespace()) {
        return Err(AppError::Validation(
            "El token de GitHub no tiene un formato válido.".into(),
        ));
    }
    let config = state.config().await;
    if config.github.owner.is_empty() || config.github.repo.is_empty() {
        return Err(AppError::Validation(
            "Configura primero el propietario y el repositorio de GitHub.".into(),
        ));
    }
    let client = GhClient {
        http: &state.http,
        token: token.to_string(),
    };
    let user = client.user().await?;
    let repo = client.repo(&config.github.owner, &config.github.repo).await?;
    let permissions = repo.permissions.unwrap_or_default();
    if !permissions.push && !permissions.admin {
        return Err(AppError::Github(
            "El token no tiene permiso de escritura (Contents: write) sobre este repositorio.".into(),
        ));
    }
    secrets::set_github_token(token)?;
    let next = state
        .mutate_config(|c| {
            c.github.login = Some(user.login.clone());
            c.github.login_name = user.name.clone();
            if c.catalog_url.trim().is_empty() {
                c.catalog_url = c.derived_catalog_url().unwrap_or_default();
            }
        })
        .await?;
    drop(next);
    Ok(status(state).await)
}

pub async fn disconnect(state: &AppState) -> AppResult<GithubStatus> {
    let _ = secrets::delete_github_token();
    state
        .mutate_config(|c| {
            c.github.login = None;
            c.github.login_name = None;
        })
        .await?;
    Ok(status(state).await)
}

pub async fn update_config(
    state: &AppState,
    owner: String,
    repo: String,
    branch: String,
    catalog_path: String,
) -> AppResult<GithubStatus> {
    let owner = owner.trim().to_string();
    let repo = repo.trim().to_string();
    let branch = branch.trim().to_string();
    let catalog_path = catalog_path.trim().trim_matches('/').to_string();
    if owner.is_empty() || repo.is_empty() {
        return Err(AppError::Validation(
            "Propietario y repositorio son obligatorios.".into(),
        ));
    }
    if !owner
        .chars()
        .all(|c| c.is_ascii_alphanumeric() || matches!(c, '-' | '_' | '.'))
        || !repo
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || matches!(c, '-' | '_' | '.'))
    {
        return Err(AppError::Validation(
            "Propietario o repositorio no válidos.".into(),
        ));
    }
    if branch.is_empty() || branch.len() > 200 || branch.contains("..") {
        return Err(AppError::Validation("Rama no válida.".into()));
    }
    if catalog_path.is_empty() {
        return Err(AppError::Validation(
            "La ruta del catálogo no puede estar vacía.".into(),
        ));
    }
    safe_relative_path(&catalog_path)?;

    state
        .mutate_config(|c| {
            c.github = GithubConfig {
                owner: owner.clone(),
                repo: repo.clone(),
                branch: branch.clone(),
                catalog_path: catalog_path.clone(),
                login: c.github.login.clone(),
                login_name: c.github.login_name.clone(),
            };
            c.catalog_url = format!(
                "https://raw.githubusercontent.com/{owner}/{repo}/{branch}/{catalog_path}/index.json"
            );
        })
        .await?;
    Ok(status(state).await)
}

pub async fn publish(state: &AppState, request: PublishRequest) -> AppResult<PublishResult> {
    let config = state.config().await;
    let token = secrets::get_github_token()?.ok_or_else(|| {
        AppError::Github("Conecta tu cuenta de GitHub en Administración.".into())
    })?;
    if config.github.owner.is_empty() || config.github.repo.is_empty() {
        return Err(AppError::Validation(
            "Configura el repositorio del catálogo antes de publicar.".into(),
        ));
    }
    let mut entry = request.entry;
    catalog::validate_entry(&entry)?;

    let mut files: Vec<(String, Vec<u8>)> = Vec::new();
    if let Some(icon) = request.icon {
        let (relative, bytes) = validate_icon_upload(&entry.id, &icon)?;
        entry.icon = Some(relative.clone());
        files.push((
            format!("{}/{}", config.github.catalog_path, relative),
            bytes,
        ));
    }
    // Revalidar después de fijar la ruta del icono.
    catalog::validate_entry(&entry)?;

    let detail_path = format!(
        "{}/modpacks/{}.json",
        config.github.catalog_path, entry.id
    );
    let index_path = format!("{}/index.json", config.github.catalog_path);
    let client = GhClient {
        http: &state.http,
        token,
    };
    let existing = client
        .contents(
            &config.github.owner,
            &config.github.repo,
            &index_path,
            &config.github.branch,
        )
        .await?;
    let mut index: crate::models::CatalogIndex = match existing {
        Some((text, _)) => {
            let parsed: crate::models::CatalogIndex = serde_json::from_str(&text).map_err(|e| {
                AppError::Validation(format!(
                    "El index.json remoto no es válido; no se sobrescribirá: {e}"
                ))
            })?;
            catalog::validate_index(&parsed)?;
            parsed
        }
        None => crate::models::CatalogIndex {
            schema_version: crate::models::CATALOG_SCHEMA_VERSION,
            generated_at: now_rfc3339(),
            news: Vec::new(),
            modpacks: Vec::new(),
        },
    };

    let summary = catalog::summary_from_entry(&entry, &format!("modpacks/{}.json", entry.id))?;
    if let Some(existing) = index.modpacks.iter_mut().find(|m| m.id == entry.id) {
        *existing = summary;
    } else {
        index.modpacks.push(summary);
    }
    index.schema_version = crate::models::CATALOG_SCHEMA_VERSION;
    index.generated_at = now_rfc3339();

    files.push((detail_path.clone(), serde_json::to_vec_pretty(&entry)?));
    files.push((index_path.clone(), serde_json::to_vec_pretty(&index)?));

    let result = commit_files(
        &client,
        &config.github,
        &format!("catalog: publicar {} {}", entry.id, entry.name),
        &files,
    )
    .await?;

    Ok(PublishResult {
        commit_sha: result.0,
        commit_url: result.1,
        files: files.into_iter().map(|(path, _)| path).collect(),
        catalog_url: crate::catalog::catalog_url(&config),
    })
}

pub async fn set_retired(state: &AppState, id: &str, retired: bool) -> AppResult<PublishResult> {
    validate_slug(id, "El ID del modpack")?;
    let config = state.config().await;
    let token = secrets::get_github_token()?.ok_or_else(|| {
        AppError::Github("Conecta tu cuenta de GitHub en Administración.".into())
    })?;
    let client = GhClient {
        http: &state.http,
        token,
    };
    let index_path = format!("{}/index.json", config.github.catalog_path);
    let detail_path = format!("{}/modpacks/{id}.json", config.github.catalog_path);
    let (index_text, _) = client
        .contents(
            &config.github.owner,
            &config.github.repo,
            &index_path,
            &config.github.branch,
        )
        .await?
        .ok_or_else(|| AppError::NotFound("No existe index.json en el repositorio.".into()))?;
    let mut index: crate::models::CatalogIndex = serde_json::from_str(&index_text)?;
    catalog::validate_index(&index)?;
    let Some(summary) = index.modpacks.iter_mut().find(|m| m.id == id) else {
        return Err(AppError::NotFound("El modpack no está en el índice.".into()));
    };
    summary.retired = retired;
    index.generated_at = now_rfc3339();

    let (detail_text, _) = client
        .contents(
            &config.github.owner,
            &config.github.repo,
            &detail_path,
            &config.github.branch,
        )
        .await?
        .ok_or_else(|| AppError::NotFound("No existe la ficha del modpack.".into()))?;
    let mut detail: crate::models::CatalogEntry = serde_json::from_str(&detail_text)?;
    detail.retired = retired;

    let files = vec![
        (detail_path.clone(), serde_json::to_vec_pretty(&detail)?),
        (index_path.clone(), serde_json::to_vec_pretty(&index)?),
    ];
    let (sha, url) = commit_files(
        &client,
        &config.github,
        &format!(
            "catalog: {} {}",
            if retired { "retirar" } else { "reactivar" },
            id
        ),
        &files,
    )
    .await?;
    Ok(PublishResult {
        commit_sha: sha,
        commit_url: url,
        files: files.into_iter().map(|(p, _)| p).collect(),
        catalog_url: crate::catalog::catalog_url(&config),
    })
}

async fn commit_files(
    client: &GhClient<'_>,
    config: &GithubConfig,
    message: &str,
    files: &[(String, Vec<u8>)],
) -> AppResult<(String, String)> {
    let ref_response: GhRef = client
        .request(
            reqwest::Method::GET,
            &format!(
                "/repos/{}/{}/git/ref/heads/{}",
                config.owner, config.repo, config.branch
            ),
            None,
        )
        .await?
        .json()
        .await?;
    let head = ref_response.object.sha;
    let commit: GhCommit = client
        .request(
            reqwest::Method::GET,
            &format!(
                "/repos/{}/{}/git/commits/{head}",
                config.owner, config.repo
            ),
            None,
        )
        .await?
        .json()
        .await?;
    let base_tree = commit.tree.sha;

    let mut tree_entries = Vec::new();
    for (path, bytes) in files {
        let safe = safe_relative_path(path)?;
        let safe_path = safe.to_string_lossy().replace('\\', "/");
        let blob: GhBlob = client
            .request(
                reqwest::Method::POST,
                &format!("/repos/{}/{}/git/blobs", config.owner, config.repo),
                Some(serde_json::json!({
                    "content": BASE64.encode(bytes),
                    "encoding": "base64"
                })),
            )
            .await?
            .json()
            .await?;
        tree_entries.push(serde_json::json!({
            "path": safe_path,
            "mode": "100644",
            "type": "blob",
            "sha": blob.sha
        }));
    }

    let tree: GhTree = client
        .request(
            reqwest::Method::POST,
            &format!("/repos/{}/{}/git/trees", config.owner, config.repo),
            Some(serde_json::json!({
                "base_tree": base_tree,
                "tree": tree_entries
            })),
        )
        .await?
        .json()
        .await?;

    let created: GhCreatedCommit = client
        .request(
            reqwest::Method::POST,
            &format!("/repos/{}/{}/git/commits", config.owner, config.repo),
            Some(serde_json::json!({
                "message": message,
                "tree": tree.sha,
                "parents": [head]
            })),
        )
        .await?
        .json()
        .await?;

    client
        .request(
            reqwest::Method::PATCH,
            &format!(
                "/repos/{}/{}/git/refs/heads/{}",
                config.owner, config.repo, config.branch
            ),
            Some(serde_json::json!({ "sha": created.sha, "force": false })),
        )
        .await?;

    Ok((
        created.sha.clone(),
        format!(
            "https://github.com/{}/{}/commit/{}",
            config.owner, config.repo, created.sha
        ),
    ))
}

fn validate_icon_upload(id: &str, icon: &IconUpload) -> AppResult<(String, Vec<u8>)> {
    let file_name = icon.file_name.trim().to_ascii_lowercase();
    let ext = file_name
        .rsplit('.')
        .next()
        .filter(|e| matches!(*e, "png" | "jpg" | "jpeg" | "webp" | "svg"))
        .ok_or_else(|| {
            AppError::Validation(
                "El icono debe ser PNG, JPEG, WebP o SVG.".into(),
            )
        })?;
    let cleaned: String = icon
        .data_base64
        .chars()
        .filter(|c| !c.is_whitespace())
        .collect();
    let decoded = BASE64
        .decode(cleaned)
        .map_err(|_| AppError::Validation("El icono no es base64 válido.".into()))?;
    if decoded.len() > MAX_ICON_BYTES || decoded.is_empty() {
        return Err(AppError::Validation(
            "El icono debe pesar menos de 3 MB.".into(),
        ));
    }
    let valid_magic = match ext {
        "png" => decoded.starts_with(&[0x89, b'P', b'N', b'G']),
        "jpg" | "jpeg" => decoded.starts_with(&[0xFF, 0xD8, 0xFF]),
        "webp" => decoded.starts_with(b"RIFF") && decoded.get(8..12) == Some(b"WEBP"),
        "svg" => {
            let start = String::from_utf8_lossy(&decoded[..decoded.len().min(512)]).to_lowercase();
            start.contains("<svg") || start.contains("<?xml")
        }
        _ => false,
    };
    if !valid_magic {
        return Err(AppError::Validation(
            "El contenido del icono no coincide con su extensión.".into(),
        ));
    }
    validate_slug(id, "El ID del modpack")?;
    Ok((format!("assets/modpacks/{id}.{ext}"), decoded))
}

pub async fn hash_file(path: &str) -> AppResult<HashResult> {
    let path = Path::new(path.trim());
    if !path.is_file() {
        return Err(AppError::Validation(
            "El archivo indicado no existe.".into(),
        ));
    }
    let (sha256, size) = sha256_file(path).await?;
    Ok(HashResult {
        sha256,
        size,
        file_name: path
            .file_name()
            .map(|n| n.to_string_lossy().to_string())
            .unwrap_or_default(),
    })
}

pub fn validate_config_for_admin(config: &GithubConfig) -> AppResult<()> {
    if config.owner.is_empty() || config.repo.is_empty() {
        return Err(AppError::Validation(
            "Configura el repositorio de GitHub.".into(),
        ));
    }
    safe_relative_path(&config.catalog_path)?;
    Ok(())
}
