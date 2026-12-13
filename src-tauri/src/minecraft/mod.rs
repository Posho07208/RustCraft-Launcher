pub mod install;
pub mod launch;
pub mod loader;
pub mod version;

use crate::download::DownloadSpec;
use crate::error::{AppError, AppResult};
use crate::models::MinecraftVersion;
use crate::state::AppState;
use crate::util::{hash_matches, validate_https_url, write_bytes_atomic, USER_AGENT};
use serde::{Deserialize, Serialize};
use std::path::PathBuf;
use std::time::{Duration, SystemTime};

pub const VERSION_MANIFEST_URL: &str =
    "https://piston-meta.mojang.com/mc/game/version_manifest_v2.json";
const MANIFEST_MAX_AGE_SECS: u64 = 60 * 60;

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
#[serde(rename_all = "camelCase")]
pub struct VersionManifest {
    #[serde(default)]
    pub latest: LatestVersions,
    #[serde(default)]
    pub versions: Vec<ManifestEntry>,
}

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
#[serde(rename_all = "camelCase")]
pub struct LatestVersions {
    #[serde(default)]
    pub release: String,
    #[serde(default)]
    pub snapshot: String,
}

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
#[serde(rename_all = "camelCase")]
pub struct ManifestEntry {
    pub id: String,
    #[serde(rename = "type", default)]
    pub kind: String,
    #[serde(default)]
    pub url: String,
    #[serde(default)]
    pub sha1: String,
    #[serde(default)]
    pub release_time: String,
    #[serde(default)]
    pub compliance_level: u32,
}

pub async fn fetch_manifest(state: &AppState, force: bool) -> AppResult<VersionManifest> {
    let cache = state.paths.version_manifest_cache();
    if !force && cache.exists() {
        let fresh = std::fs::metadata(&cache)
            .and_then(|m| m.modified())
            .ok()
            .and_then(|modified| SystemTime::now().duration_since(modified).ok())
            .map(|age| age.as_secs() < MANIFEST_MAX_AGE_SECS)
            .unwrap_or(false);
        if fresh {
            if let Ok(manifest) = crate::util::read_json::<VersionManifest>(&cache) {
                return Ok(manifest);
            }
        }
    }

    let response = state
        .http
        .get(VERSION_MANIFEST_URL)
        .header(reqwest::header::USER_AGENT, USER_AGENT)
        .timeout(Duration::from_secs(45))
        .send()
        .await?;
    if !response.status().is_success() {
        return Err(AppError::Network(format!(
            "Mojang respondió HTTP {} al consultar versiones.",
            response.status()
        )));
    }
    let bytes = response.bytes().await?;
    if bytes.len() > 8 * 1024 * 1024 {
        return Err(AppError::Validation(
            "El manifiesto de Mojang excede el tamaño permitido.".into(),
        ));
    }
    let manifest: VersionManifest = serde_json::from_slice(&bytes)?;
    if manifest.versions.is_empty() {
        return Err(AppError::Validation(
            "El manifiesto de Mojang no contiene versiones.".into(),
        ));
    }
    write_bytes_atomic(&cache, &bytes)?;
    Ok(manifest)
}

pub async fn list_versions(state: &AppState, include_snapshots: bool, force: bool) -> AppResult<Vec<MinecraftVersion>> {
    let manifest = fetch_manifest(state, force).await?;
    let mut versions: Vec<MinecraftVersion> = manifest
        .versions
        .into_iter()
        .filter(|v| include_snapshots || v.kind == "release")
        .map(|v| MinecraftVersion {
            id: v.id,
            kind: v.kind,
            release_time: v.release_time,
            sha1: v.sha1,
            url: v.url,
        })
        .collect();
    versions.truncate(if include_snapshots { 600 } else { 400 });
    Ok(versions)
}

pub async fn ensure_version_json(state: &AppState, entry: &ManifestEntry) -> AppResult<PathBuf> {
    let config = state.config().await;
    let shared = state.paths.shared_dir(&config);
    let path = version::version_json_path(&shared, &entry.id);
    if hash_matches(&path, Some(&entry.sha1), None).await {
        return Ok(path);
    }
    validate_https_url(&entry.url, "La versión de Minecraft")?;
    let spec = DownloadSpec::new(
        format!("mojang:version:{}", entry.id),
        format!("Minecraft {} (metadatos)", entry.id),
        entry.url.clone(),
        path.clone(),
    )
    .sha1(Some(entry.sha1.clone()));
    state.downloads.download_file(spec).await?;
    Ok(path)
}

pub async fn find_manifest_entry(state: &AppState, id: &str) -> AppResult<ManifestEntry> {
    let manifest = fetch_manifest(state, false).await?;
    manifest
        .versions
        .into_iter()
        .find(|v| v.id == id)
        .ok_or_else(|| AppError::NotFound(format!("Minecraft {id} no existe en el manifiesto de Mojang.")))
}

pub async fn ensure_vanilla(state: &AppState, mc: &str) -> AppResult<version::ResolvedVersion> {
    let entry = find_manifest_entry(state, mc).await?;
    ensure_version_json(state, &entry).await?;
    let config = state.config().await;
    version::resolve_version(&state.paths.shared_dir(&config), mc)
}
