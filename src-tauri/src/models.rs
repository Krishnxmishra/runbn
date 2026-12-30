//! Installed models and the downloads that produce them.
//!
//! Each model has a folder with its files and a `model.json`. The record is written when the
//! download starts, so an interrupted one can be picked up again after a restart.

use crate::catalog::{Model, ModelFile, Variant};
use crate::store;
use futures_util::StreamExt;
use reqwest::{header, StatusCode};
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU8, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};
use tokio::io::{AsyncReadExt, AsyncWriteExt};

const HUB: &str = "https://huggingface.co";
const RETRIES: u32 = 6;

#[derive(Serialize, Deserialize, Clone, Debug)]
#[serde(rename_all = "camelCase")]
pub struct Installed {
    pub id: String,
    pub name: String,
    pub creator: String,
    pub description: String,
    pub categories: Vec<String>,
    pub quant: String,
    pub size: u64,
    pub params: u64,
    pub context: u64,
    pub can_think: bool,
    pub files: Vec<ModelFile>,
    pub complete: bool,
}

impl Installed {
    pub fn makes_pictures(&self) -> bool {
        self.categories.iter().any(|c| c == crate::images::CATEGORY)
    }

    pub fn makes_videos(&self) -> bool {
        self.categories.iter().any(|c| c == crate::images::VIDEO)
    }

    /// The rest make pictures or videos instead of words.
    pub fn chats(&self) -> bool {
        !self.makes_pictures() && !self.makes_videos()
    }
}

#[derive(Serialize, Clone, Copy, Debug, PartialEq, Eq)]
#[serde(rename_all = "lowercase")]
pub enum State {
    Downloading,
    Verifying,
    Paused,
    Done,
    Cancelled,
    Failed,
}

#[derive(Serialize, Clone, Debug)]
#[serde(rename_all = "camelCase")]
pub struct Progress {
    pub id: String,
    pub name: String,
    pub state: State,
    pub received: u64,
    pub total: u64,
    pub bytes_per_second: f64,
    pub seconds_left: Option<u64>,
    pub error: Option<String>,
}

const RUN: u8 = 0;
const PAUSE: u8 = 1;
const CANCEL: u8 = 2;

type Listener = Arc<dyn Fn(Progress) + Send + Sync>;

enum Stop {
    Paused,
    Cancelled,
    Failed(String),
    /// Worth another try, e.g. a dropped connection.
    Retry(String),
}

pub struct Library {
    dir: PathBuf,
    http: reqwest::Client,
    active: Mutex<HashMap<String, Arc<AtomicU8>>>,
    listener: Listener,
}

impl Library {
    pub fn new(dir: PathBuf, http: reqwest::Client, listener: Listener) -> Arc<Self> {
        Arc::new(Self {
            dir,
            http,
            active: Mutex::default(),
            listener,
        })
    }

    fn folder(&self, id: &str) -> Result<PathBuf, String> {
        let valid = id.split('/').count() == 2
            && id.split('/').all(|part| {
                !part.is_empty()
                    && !part.starts_with('.')
                    && part
                        .chars()
                        .all(|c| c.is_ascii_alphanumeric() || "-_.".contains(c))
            });
        valid
            .then(|| self.dir.join(id.replace('/', "--")))
            .ok_or_else(|| "Unknown model".to_string())
    }

    fn records(&self) -> Vec<Installed> {
        let mut all: Vec<Installed> = std::fs::read_dir(&self.dir)
            .into_iter()
            .flatten()
            .flatten()
            .filter_map(|e| store::read_json(&e.path().join("model.json")))
            .collect();
        all.sort_by(|a, b| a.name.cmp(&b.name));
        all
    }

    pub fn installed(&self) -> Vec<Installed> {
        self.records().into_iter().filter(|m| m.complete).collect()
    }

    pub fn get(&self, id: &str) -> Option<Installed> {
        store::read_json(&self.folder(id).ok()?.join("model.json"))
    }

    /// Where the model's files are, in order. For split models the engine only needs the first.
    pub fn paths(&self, model: &Installed) -> Result<Vec<PathBuf>, String> {
        let folder = self.folder(&model.id)?;
        let paths: Vec<PathBuf> = model
            .files
            .iter()
            .map(|f| folder.join(file_name(&f.path)))
            .collect();
        if paths.is_empty() || !paths.iter().all(|p| p.exists()) {
            return Err("This model's files are missing. Delete it and install it again.".into());
        }
        Ok(paths)
    }

    /// Downloads left unfinished by an earlier session, shown as paused.
    pub fn unfinished(&self) -> Vec<Progress> {
        let active = self.active.lock().unwrap();
        self.records()
            .into_iter()
            .filter(|m| !m.complete && !active.contains_key(&m.id))
            .map(|m| {
                let received = self.received(&m);
                progress(&m, State::Paused, received)
            })
            .collect()
    }

    fn received(&self, model: &Installed) -> u64 {
        let Ok(folder) = self.folder(&model.id) else {
            return 0;
        };
        let size = |p: PathBuf| std::fs::metadata(p).map(|m| m.len()).ok();
        model
            .files
            .iter()
            .filter_map(|f| {
                let path = folder.join(file_name(&f.path));
                size(path.clone()).or_else(|| size(partial(&path)))
            })
            .sum()
    }

    pub fn install(self: &Arc<Self>, model: &Model, variant: &Variant) -> Result<(), String> {
        self.start(Installed {
            id: model.id.clone(),
            name: model.name.clone(),
            creator: model.creator.clone(),
            description: model.description.clone(),
            categories: model.categories.clone(),
            quant: variant.quant.clone(),
            size: variant.size,
            params: model.params,
            context: model.context,
            can_think: model.can_think,
            files: variant.files.clone(),
            complete: false,
        })
    }

    pub fn resume(self: &Arc<Self>, id: &str) -> Result<(), String> {
        let record = self.get(id).ok_or("There is no download to resume")?;
        self.start(record)
    }

    fn start(self: &Arc<Self>, model: Installed) -> Result<(), String> {
        let folder = self.folder(&model.id)?;
        let signal = {
            let mut active = self.active.lock().unwrap();
            if active.contains_key(&model.id) {
                return Ok(());
            }
            let signal = Arc::new(AtomicU8::new(RUN));
            active.insert(model.id.clone(), signal.clone());
            signal
        };
        let release = |e: String| {
            self.active.lock().unwrap().remove(&model.id);
            e
        };
        let (free, _) = crate::hardware::disk_space(&self.dir);
        let missing = model.size.saturating_sub(self.received(&model));
        if free > 0 && free < missing + (1 << 30) {
            return Err(release(format!(
                "Not enough disk space. {} needs {:.1} GB free, and this drive has {:.1} GB.",
                model.name,
                (missing + (1 << 30)) as f64 / 1e9,
                free as f64 / 1e9
            )));
        }
        store::write_json(&folder.join("model.json"), &model).map_err(release)?;

        let library = self.clone();
        tauri::async_runtime::spawn(async move {
            let result = library.download(&model, &folder, &signal).await;
            // Cancelled files go before the slot is released, so a quick reinstall is safe.
            if matches!(result, Err(Stop::Cancelled)) {
                let _ = tokio::fs::remove_dir_all(&folder).await;
            }
            library.active.lock().unwrap().remove(&model.id);
            let received = library.received(&model);
            let update = match result {
                Ok(()) => progress(&model, State::Done, model.size),
                Err(Stop::Paused) => progress(&model, State::Paused, received),
                Err(Stop::Cancelled) => progress(&model, State::Cancelled, 0),
                Err(Stop::Failed(e) | Stop::Retry(e)) => Progress {
                    error: Some(e),
                    ..progress(&model, State::Failed, received)
                },
            };
            (library.listener)(update);
        });
        Ok(())
    }

    pub fn pause(&self, id: &str) {
        if let Some(signal) = self.active.lock().unwrap().get(id) {
            let _ = signal.compare_exchange(RUN, PAUSE, Ordering::SeqCst, Ordering::SeqCst);
        }
    }

    /// Stops a download and removes what was fetched so far.
    pub fn cancel(&self, id: &str) -> Result<(), String> {
        if let Some(signal) = self.active.lock().unwrap().get(id) {
            signal.store(CANCEL, Ordering::SeqCst);
            return Ok(());
        }
        self.delete(id)
    }

    pub fn delete(&self, id: &str) -> Result<(), String> {
        match std::fs::remove_dir_all(self.folder(id)?) {
            Err(e) if e.kind() != std::io::ErrorKind::NotFound => {
                Err(format!("Couldn't delete the model: {e}"))
            }
            _ => Ok(()),
        }
    }

    async fn download(
        &self,
        model: &Installed,
        folder: &Path,
        signal: &AtomicU8,
    ) -> Result<(), Stop> {
        let mut meter = Meter::new(model, self.listener.clone());
        for file in &model.files {
            let target = folder.join(file_name(&file.path));
            if std::fs::metadata(&target).is_ok_and(|m| m.len() == file.size) {
                meter.done += file.size;
                continue;
            }
            let mut attempt = 0;
            loop {
                let before = std::fs::metadata(partial(&target)).map_or(0, |m| m.len());
                match self.fetch(model, file, &target, signal, &mut meter).await {
                    Ok(()) => break,
                    Err(Stop::Retry(error)) => {
                        let after = std::fs::metadata(partial(&target)).map_or(0, |m| m.len());
                        attempt = if after > before { 1 } else { attempt + 1 };
                        if attempt > RETRIES {
                            return Err(Stop::Failed(error));
                        }
                        // Wait a little longer each time, but react to pause and cancel.
                        for _ in 0..(4 << attempt.min(5)) {
                            check(signal)?;
                            tokio::time::sleep(Duration::from_millis(250)).await;
                        }
                    }
                    Err(stop) => return Err(stop),
                }
            }
            meter.done += file.size;
        }
        let record = Installed {
            complete: true,
            ..model.clone()
        };
        store::write_json(&folder.join("model.json"), &record).map_err(Stop::Failed)
    }

    async fn fetch(
        &self,
        model: &Installed,
        file: &ModelFile,
        target: &Path,
        signal: &AtomicU8,
        meter: &mut Meter,
    ) -> Result<(), Stop> {
        check(signal)?;
        let disk = |e: std::io::Error| Stop::Failed(format!("Couldn't write to disk: {e}"));
        let lost = |_| {
            Stop::Retry(
                "The connection dropped. Check your internet and resume the download.".into(),
            )
        };
        let part = partial(target);

        // The checksum has to cover bytes from earlier sessions too, so read those back first.
        let mut hash = Sha256::new();
        let mut received = std::fs::metadata(&part).map_or(0, |m| m.len());
        if received > file.size {
            tokio::fs::remove_file(&part).await.map_err(disk)?;
            received = 0;
        }
        if received > 0 {
            meter.report(State::Verifying, received, true);
            let mut existing = tokio::fs::File::open(&part).await.map_err(disk)?;
            let mut buffer = vec![0; 1 << 20];
            loop {
                check(signal)?;
                let n = existing.read(&mut buffer).await.map_err(disk)?;
                if n == 0 {
                    break;
                }
                hash.update(&buffer[..n]);
            }
        }

        if received < file.size {
            let mut request = self.http.get(format!(
                "{HUB}/{}/resolve/main/{}",
                file.repo.as_ref().unwrap_or(&model.id),
                file.path
            ));
            if received > 0 {
                request = request.header(header::RANGE, format!("bytes={received}-"));
            }
            let response = tokio::time::timeout(Duration::from_secs(30), request.send())
                .await
                .map_err(|_| lost(()))?
                .map_err(|_| lost(()))?;
            match response.status() {
                StatusCode::PARTIAL_CONTENT => {}
                StatusCode::OK => {
                    // The server ignored the range: start this file over.
                    received = 0;
                    hash = Sha256::new();
                }
                s if s.is_server_error() || s == StatusCode::TOO_MANY_REQUESTS => {
                    return Err(Stop::Retry(
                        "Hugging Face is busy right now. Resume the download in a few minutes."
                            .into(),
                    ));
                }
                s => {
                    return Err(Stop::Failed(format!(
                        "Hugging Face no longer offers this file (error {}). Refresh the model list and try again.",
                        s.as_u16()
                    )));
                }
            }
            let mut output = tokio::fs::OpenOptions::new()
                .create(true)
                .write(true)
                .append(received > 0)
                .truncate(received == 0)
                .open(&part)
                .await
                .map_err(disk)?;
            meter.report(State::Downloading, received, true);
            let mut stream = response.bytes_stream();
            let outcome = loop {
                if let Err(stop) = check(signal) {
                    break Err(stop);
                }
                match tokio::time::timeout(Duration::from_secs(30), stream.next()).await {
                    Ok(Some(Ok(chunk))) => {
                        if let Err(e) = output.write_all(&chunk).await {
                            break Err(disk(e));
                        }
                        hash.update(&chunk);
                        received += chunk.len() as u64;
                        meter.report(State::Downloading, received, false);
                    }
                    Ok(None) => break Ok(()),
                    _ => break Err(lost(())),
                }
            };
            output.flush().await.map_err(disk)?;
            outcome?;
        }

        if received < file.size {
            return Err(lost(()));
        }
        let digest = format!("{:x}", hash.finalize());
        if received != file.size
            || file
                .sha256
                .as_ref()
                .is_some_and(|expected| *expected != digest)
        {
            let _ = tokio::fs::remove_file(&part).await;
            return Err(Stop::Failed(
                "The downloaded file was damaged or has changed. Refresh the model list and install it again.".into(),
            ));
        }
        tokio::fs::rename(&part, target).await.map_err(disk)
    }
}

fn check(signal: &AtomicU8) -> Result<(), Stop> {
    match signal.load(Ordering::SeqCst) {
        PAUSE => Err(Stop::Paused),
        CANCEL => Err(Stop::Cancelled),
        _ => Ok(()),
    }
}

fn file_name(path: &str) -> &str {
    path.rsplit(['/', '\\']).next().unwrap_or(path)
}

fn partial(target: &Path) -> PathBuf {
    let mut name = target.as_os_str().to_owned();
    name.push(".part");
    name.into()
}

fn progress(model: &Installed, state: State, received: u64) -> Progress {
    Progress {
        id: model.id.clone(),
        name: model.name.clone(),
        state,
        received,
        total: model.size,
        bytes_per_second: 0.0,
        seconds_left: None,
        error: None,
    }
}

/// Turns raw byte counts into a steady speed and time estimate, a few times a second.
struct Meter {
    template: Progress,
    listener: Listener,
    done: u64,
    last: Option<(Instant, u64)>,
    speed: f64,
}

impl Meter {
    fn new(model: &Installed, listener: Listener) -> Self {
        Self {
            template: progress(model, State::Downloading, 0),
            listener,
            done: 0,
            last: None,
            speed: 0.0,
        }
    }

    fn report(&mut self, state: State, received: u64, force: bool) {
        let received = self.done + received;
        let now = Instant::now();
        if force {
            self.last = None;
        }
        if let Some((then, bytes)) = self.last {
            let elapsed = now.duration_since(then).as_secs_f64();
            if elapsed < 0.3 {
                return;
            }
            let current = received.saturating_sub(bytes) as f64 / elapsed;
            self.speed = if self.speed == 0.0 {
                current
            } else {
                self.speed * 0.85 + current * 0.15
            };
        }
        self.last = Some((now, received));
        let left = self.template.total.saturating_sub(received) as f64;
        (self.listener)(Progress {
            state,
            received,
            bytes_per_second: self.speed,
            seconds_left: (self.speed > 1.0).then(|| (left / self.speed).ceil() as u64),
            ..self.template.clone()
        });
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn model_ids_cannot_escape_the_folder() {
        let library = Library::new("models".into(), reqwest::Client::new(), Arc::new(|_| {}));
        assert!(library.folder("Qwen/Qwen3-4B-GGUF").is_ok());
        for bad in ["../x", "a/../b", "a", "a/b/c", "a/..", "a\\b/c", ""] {
            assert!(library.folder(bad).is_err(), "{bad}");
        }
    }
}
