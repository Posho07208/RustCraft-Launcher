use crate::error::{AppError, AppResult};
use crate::models::DownloadProgress;
use crate::util::{hash_matches, validate_https_url};
use futures_util::stream::{self, StreamExt};
use parking_lot::Mutex;
use sha1::Sha1;
use sha2::{Digest, Sha256, Sha512};
use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU32, Ordering};
use std::sync::Arc;
use std::time::{Duration, Instant};
use tauri::{AppHandle, Emitter};
use tokio::io::AsyncWriteExt;
use tokio_util::sync::CancellationToken;

#[derive(Debug, Clone)]
pub struct DownloadSpec {
    pub id: String,
    pub label: String,
    pub url: String,
    pub dest: PathBuf,
    pub sha1: Option<String>,
    pub sha256: Option<String>,
    pub sha512: Option<String>,
    pub size: Option<u64>,
    pub max_attempts: u32,
}

impl DownloadSpec {
    pub fn new(id: impl Into<String>, label: impl Into<String>, url: impl Into<String>, dest: PathBuf) -> Self {
        Self {
            id: id.into(),
            label: label.into(),
            url: url.into(),
            dest,
            sha1: None,
            sha256: None,
            sha512: None,
            size: None,
            max_attempts: 3,
        }
    }

    pub fn sha1(mut self, value: Option<String>) -> Self {
        self.sha1 = value.map(|v| v.to_ascii_lowercase());
        self
    }

    pub fn sha256(mut self, value: Option<String>) -> Self {
        self.sha256 = value.map(|v| v.to_ascii_lowercase());
        self
    }

    pub fn sha512(mut self, value: Option<String>) -> Self {
        self.sha512 = value.map(|v| v.to_ascii_lowercase());
        self
    }

    pub fn size(mut self, value: Option<u64>) -> Self {
        self.size = value;
        self
    }

    pub fn attempts(mut self, value: u32) -> Self {
        self.max_attempts = value.max(1);
        self
    }
}

struct RateBucket {
    tokens: f64,
    last: Instant,
}

pub struct Downloader {
    client: reqwest::Client,
    app: AppHandle,
    limit_kbps: Arc<AtomicU32>,
    cancellations: Arc<Mutex<HashMap<String, CancellationToken>>>,
    last_emit: Arc<Mutex<HashMap<String, Instant>>>,
    bucket: Arc<tokio::sync::Mutex<RateBucket>>,
}

impl Clone for Downloader {
    fn clone(&self) -> Self {
        Self {
            client: self.client.clone(),
            app: self.app.clone(),
            limit_kbps: self.limit_kbps.clone(),
            cancellations: self.cancellations.clone(),
            last_emit: self.last_emit.clone(),
            bucket: self.bucket.clone(),
        }
    }
}

impl Downloader {
    pub fn new(app: AppHandle, client: reqwest::Client, limit_kbps: u32) -> Self {
        Self {
            client,
            app,
            limit_kbps: Arc::new(AtomicU32::new(limit_kbps)),
            cancellations: Arc::new(Mutex::new(HashMap::new())),
            last_emit: Arc::new(Mutex::new(HashMap::new())),
            bucket: Arc::new(tokio::sync::Mutex::new(RateBucket {
                tokens: 0.0,
                last: Instant::now(),
            })),
        }
    }

    pub fn set_limit_kbps(&self, value: u32) {
        self.limit_kbps.store(value, Ordering::Relaxed);
    }

    pub fn cancel(&self, id: &str) {
        if let Some(token) = self.cancellations.lock().get(id) {
            token.cancel();
        }
    }

    pub fn cancel_all(&self) {
        for token in self.cancellations.lock().values() {
            token.cancel();
        }
    }

    fn emit(&self, payload: DownloadProgress) {
        let _ = self.app.emit("download-progress", payload);
    }

    fn emit_throttled(&self, payload: DownloadProgress, force: bool) {
        if force {
            self.emit(payload);
            return;
        }
        let now = Instant::now();
        let mut map = self.last_emit.lock();
        let due = map
            .get(&payload.id)
            .map(|last| now.duration_since(*last) >= Duration::from_millis(180))
            .unwrap_or(true);
        if due {
            map.insert(payload.id.clone(), now);
            drop(map);
            self.emit(payload);
        }
    }

    pub async fn download_many(&self, specs: Vec<DownloadSpec>, concurrency: usize) -> AppResult<()> {
        let results: Vec<AppResult<PathBuf>> = stream::iter(specs)
            .map(|spec| {
                let this = self.clone();
                async move { this.download_file(spec).await }
            })
            .buffer_unordered(concurrency.clamp(1, 16))
            .collect()
            .await;

        for result in results {
            result?;
        }
        Ok(())
    }

    pub async fn download_file(&self, spec: DownloadSpec) -> AppResult<PathBuf> {
        let url = validate_https_url(&spec.url, "La descarga")?;
        if spec.dest.as_os_str().is_empty() {
            return Err(AppError::Validation("Destino de descarga vacío.".into()));
        }
        if let Some(parent) = spec.dest.parent() {
            tokio::fs::create_dir_all(parent).await?;
        }

        let id = if spec.id.trim().is_empty() {
            uuid::Uuid::new_v4().to_string()
        } else {
            spec.id.clone()
        };

        if hash_matches(&spec.dest, spec.sha1.as_deref(), spec.sha256.as_deref()).await {
            let size = tokio::fs::metadata(&spec.dest).await.map(|m| m.len()).unwrap_or(0);
            self.emit(DownloadProgress {
                id: id.clone(),
                label: spec.label.clone(),
                downloaded: size,
                total: size,
                percent: 100.0,
                speed_bps: 0,
                status: "done".into(),
                error: None,
            });
            return Ok(spec.dest);
        }

        let token = CancellationToken::new();
        self.cancellations.lock().insert(id.clone(), token.clone());

        self.emit(DownloadProgress {
            id: id.clone(),
            label: spec.label.clone(),
            downloaded: 0,
            total: spec.size.unwrap_or(0),
            percent: 0.0,
            speed_bps: 0,
            status: "queued".into(),
            error: None,
        });

        let mut attempt = 0u32;
        let result = loop {
            attempt += 1;
            match self.attempt_download(&spec, &id, &url, &token).await {
                Ok(()) => break Ok(()),
                Err(AppError::Cancelled) => break Err(AppError::Cancelled),
                Err(error) => {
                    if attempt >= spec.max_attempts {
                        break Err(error);
                    }
                    log::warn!("Reintentando descarga {} ({}/{}): {error}", spec.label, attempt, spec.max_attempts);
                    let err_text = error.to_string();
                    if err_text.contains("hash") || err_text.contains("SHA") {
                        let _ = tokio::fs::remove_file(part_path(&spec.dest)).await;
                    }
                    tokio::time::sleep(Duration::from_secs(attempt as u64)).await;
                }
            }
        };

        self.cancellations.lock().remove(&id);
        match &result {
            Ok(()) => {
                self.last_emit.lock().remove(&id);
                let size = tokio::fs::metadata(&spec.dest).await.map(|m| m.len()).unwrap_or(0);
                self.emit(DownloadProgress {
                    id,
                    label: spec.label,
                    downloaded: size,
                    total: size,
                    percent: 100.0,
                    speed_bps: 0,
                    status: "done".into(),
                    error: None,
                });
            }
            Err(AppError::Cancelled) => {
                self.emit(DownloadProgress {
                    id,
                    label: spec.label,
                    downloaded: 0,
                    total: 0,
                    percent: 0.0,
                    speed_bps: 0,
                    status: "cancelled".into(),
                    error: None,
                });
            }
            Err(error) => {
                self.emit(DownloadProgress {
                    id,
                    label: spec.label,
                    downloaded: 0,
                    total: 0,
                    percent: 0.0,
                    speed_bps: 0,
                    status: "error".into(),
                    error: Some(error.to_string()),
                });
            }
        }
        result.map(|_| spec.dest)
    }

    async fn attempt_download(
        &self,
        spec: &DownloadSpec,
        id: &str,
        url: &url::Url,
        token: &CancellationToken,
    ) -> AppResult<()> {
        let part = part_path(&spec.dest);
        let existing = tokio::fs::metadata(&part).await.map(|m| m.len()).unwrap_or(0);
        let resume_from = existing;

        let mut request = self
            .client
            .get(url.clone())
            .header(reqwest::header::ACCEPT_ENCODING, "identity");
        if resume_from > 0 {
            request = request.header(reqwest::header::RANGE, format!("bytes={resume_from}-"));
        }

        let response = tokio::select! {
            _ = token.cancelled() => return Err(AppError::Cancelled),
            r = request.send() => r?,
        };

        let status = response.status();
        if status == reqwest::StatusCode::RANGE_NOT_SATISFIABLE && resume_from > 0 {
            let _ = tokio::fs::remove_file(&part).await;
            return Err(AppError::Network("Rango de reanudación inválido.".into()));
        }
        if !status.is_success() {
            return Err(AppError::Network(format!(
                "HTTP {status} al descargar {}",
                spec.label
            )));
        }

        let resumed = status == reqwest::StatusCode::PARTIAL_CONTENT && resume_from > 0;
        let start = if resumed { resume_from } else { 0 };
        if !resumed {
            let _ = tokio::fs::remove_file(&part).await;
        }

        let content_length = response.content_length().unwrap_or(0);
        let total = if resumed {
            content_length.saturating_add(start)
        } else {
            content_length
        };
        if let Some(expected) = spec.size {
            if total > 0 && total != expected {
                return Err(AppError::Network(format!(
                    "Tamaño inesperado para {}: {total} != {expected}",
                    spec.label
                )));
            }
        }

        let mut hasher = MultiHasher::new(
            spec.sha1.as_deref(),
            spec.sha256.as_deref(),
            spec.sha512.as_deref(),
        );
        if resumed {
            hasher.feed_file(&part).await?;
        }

        let mut file = if resumed {
            tokio::fs::OpenOptions::new().append(true).open(&part).await?
        } else {
            tokio::fs::File::create(&part).await?
        };

        let mut downloaded = start;
        let mut stream = response.bytes_stream();
        let session_start = Instant::now();
        let mut session_bytes = 0u64;

        loop {
            let next = tokio::select! {
                _ = token.cancelled() => return Err(AppError::Cancelled),
                chunk = stream.next() => chunk,
            };
            let Some(chunk) = next else { break };
            let chunk = chunk?;
            file.write_all(&chunk).await?;
            hasher.update(&chunk);
            downloaded += chunk.len() as u64;
            session_bytes += chunk.len() as u64;

            self.throttle(chunk.len() as u64).await;

            let elapsed = session_start.elapsed().as_secs_f64().max(0.001);
            let speed = (session_bytes as f64 / elapsed) as u64;
            let percent = if total > 0 {
                (downloaded as f64 / total as f64 * 100.0).clamp(0.0, 100.0)
            } else {
                0.0
            };
            self.emit_throttled(
                DownloadProgress {
                    id: id.to_string(),
                    label: spec.label.clone(),
                    downloaded,
                    total,
                    percent,
                    speed_bps: speed,
                    status: "running".into(),
                    error: None,
                },
                false,
            );
        }

        file.flush().await?;
        file.sync_all().await?;
        drop(file);

        if let Some(expected) = spec.size {
            if downloaded != expected {
                return Err(AppError::Network(format!(
                    "Descarga incompleta para {}: {downloaded} de {expected} bytes",
                    spec.label
                )));
            }
        }

        hasher.verify(&spec.label)?;

        if spec.dest.exists() {
            tokio::fs::remove_file(&spec.dest).await?;
        }
        tokio::fs::rename(&part, &spec.dest).await?;
        Ok(())
    }

    async fn throttle(&self, bytes: u64) {
        let kbps = self.limit_kbps.load(Ordering::Relaxed);
        if kbps == 0 || bytes == 0 {
            return;
        }
        let rate = kbps as f64 * 1024.0;
        let mut bucket = self.bucket.lock().await;
        let now = Instant::now();
        let elapsed = now.duration_since(bucket.last).as_secs_f64();
        bucket.last = now;
        bucket.tokens = (bucket.tokens + elapsed * rate).min(rate);
        bucket.tokens -= bytes as f64;
        if bucket.tokens < 0.0 {
            let wait = -bucket.tokens / rate;
            tokio::time::sleep(Duration::from_secs_f64(wait.min(5.0))).await;
        }
    }
}

fn part_path(dest: &Path) -> PathBuf {
    let mut name = dest
        .file_name()
        .map(|n| n.to_string_lossy().to_string())
        .unwrap_or_else(|| "download".into());
    name.push_str(".part");
    dest.with_file_name(name)
}

struct MultiHasher {
    sha1: Option<Sha1>,
    sha256: Option<Sha256>,
    sha512: Option<Sha512>,
    expected_sha1: Option<String>,
    expected_sha256: Option<String>,
    expected_sha512: Option<String>,
}

impl MultiHasher {
    fn new(sha1: Option<&str>, sha256: Option<&str>, sha512: Option<&str>) -> Self {
        Self {
            sha1: sha1.map(|_| <Sha1 as sha1::Digest>::new()),
            sha256: sha256.map(|_| <Sha256 as Digest>::new()),
            sha512: sha512.map(|_| <Sha512 as Digest>::new()),
            expected_sha1: sha1.map(|s| s.to_ascii_lowercase()),
            expected_sha256: sha256.map(|s| s.to_ascii_lowercase()),
            expected_sha512: sha512.map(|s| s.to_ascii_lowercase()),
        }
    }

    fn update(&mut self, bytes: &[u8]) {
        if let Some(hasher) = self.sha1.as_mut() {
            sha1::Digest::update(hasher, bytes);
        }
        if let Some(hasher) = self.sha256.as_mut() {
            Digest::update(hasher, bytes);
        }
        if let Some(hasher) = self.sha512.as_mut() {
            Digest::update(hasher, bytes);
        }
    }

    async fn feed_file(&mut self, path: &Path) -> AppResult<()> {
        use tokio::io::AsyncReadExt;
        let mut file = tokio::fs::File::open(path).await?;
        let mut buf = vec![0u8; 512 * 1024];
        loop {
            let n = file.read(&mut buf).await?;
            if n == 0 {
                break;
            }
            self.update(&buf[..n]);
        }
        Ok(())
    }

    fn verify(self, label: &str) -> AppResult<()> {
        if let (Some(hasher), Some(expected)) = (self.sha1, self.expected_sha1) {
            let actual = hex::encode(sha1::Digest::finalize(hasher));
            if actual != expected {
                return Err(AppError::Validation(format!(
                    "El SHA-1 de {label} no coincide. Archivo descartado."
                )));
            }
        }
        if let (Some(hasher), Some(expected)) = (self.sha256, self.expected_sha256) {
            let actual = hex::encode(Digest::finalize(hasher));
            if actual != expected {
                return Err(AppError::Validation(format!(
                    "El SHA-256 de {label} no coincide. Archivo descartado."
                )));
            }
        }
        if let (Some(hasher), Some(expected)) = (self.sha512, self.expected_sha512) {
            let actual = hex::encode(Digest::finalize(hasher));
            if actual != expected {
                return Err(AppError::Validation(format!(
                    "El SHA-512 de {label} no coincide. Archivo descartado."
                )));
            }
        }
        Ok(())
    }
}
