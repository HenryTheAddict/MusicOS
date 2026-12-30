use anyhow::{ensure, Context, Result};
use musicos_desktop::local::{
    ai_stems::{
        file_identity,
        progressive::{block_at, block_seconds, needs_render, Cache},
        Model, Variant, MAX_DURATION, SAMPLE_RATE,
    },
    stems::Stems,
    LocalPlaybackClient, LocalPlaybackCommand, LocalPlaybackSnapshot,
};
use serde::Serialize;
use sha2::{Digest, Sha256};
use std::{
    collections::HashMap,
    fs::{self, File, OpenOptions},
    io::{Read, Write},
    path::{Path, PathBuf},
    sync::{
        atomic::{AtomicBool, Ordering},
        mpsc, Arc, LazyLock, Mutex,
    },
    time::{Duration, Instant, SystemTime},
};

#[derive(Clone, Default, Serialize)]
pub struct Status {
    supported: bool,
    ready: bool,
    running: bool,
    downloaded: u64,
    total: u64,
    error: Option<String>,
}
#[derive(Default)]
struct Install {
    status: Status,
    cancelled: bool,
}
static INSTALL: LazyLock<Mutex<HashMap<Variant, Install>>> = LazyLock::new(Default::default);
type Identity = (u64, SystemTime);
static VERIFIED: LazyLock<Mutex<HashMap<Variant, Identity>>> = LazyLock::new(Default::default);

fn model_path(variant: Variant) -> PathBuf {
    model_path_in(&musicos_desktop::storage::desktop_data_dir(), variant)
}

fn model_path_in(data_dir: &Path, variant: Variant) -> PathBuf {
    data_dir.join("stems-v1").join(match variant {
        Variant::Htdemucs => "htdemucs.onnx",
        _ => variant.artifact().filename,
    })
}

pub(crate) fn legacy_htdemucs_installed(data_dir: &Path) -> bool {
    let variant = Variant::Htdemucs;
    fs::metadata(model_path_in(data_dir, variant))
        .is_ok_and(|metadata| metadata.is_file() && metadata.len() == variant.artifact().bytes)
}

struct Scratch {
    path: PathBuf,
    _lock: File,
}

impl Scratch {
    fn open(root: &Path) -> Result<Self> {
        fs::create_dir_all(root)?;
        let lock = OpenOptions::new()
            .create(true)
            .truncate(false)
            .write(true)
            .open(root.join("renders.lock"))?;
        fs2::FileExt::try_lock_exclusive(&lock).map_err(|error| {
            // Windows reports a held lock as a lock violation, not WouldBlock.
            if error.raw_os_error() == fs2::lock_contended_error().raw_os_error() {
                anyhow::anyhow!("Another MusicOS window is using stem storage.")
            } else {
                anyhow::Error::from(error)
            }
        })?;
        let path = root.join("renders");
        match fs::remove_dir_all(&path) {
            Ok(()) => {}
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => {}
            Err(error) => return Err(error.into()),
        }
        let cache = root.join("chunks-v1");
        let mut builder = fs::DirBuilder::new();
        builder.recursive(true);
        #[cfg(unix)]
        {
            use std::os::unix::fs::DirBuilderExt;
            builder.mode(0o700);
        }
        builder.create(&cache)?;
        Ok(Self {
            path: cache,
            _lock: lock,
        })
    }
}

fn verify(variant: Variant, path: &Path) -> Result<()> {
    let identity = file_identity(path)?;
    let artifact = variant.artifact();
    ensure!(
        identity.0 == artifact.bytes,
        "Stem model size check failed. Remove and download it again."
    );
    let mut verified = VERIFIED.lock().unwrap_or_else(|e| e.into_inner());
    if verified.get(&variant) != Some(&identity) {
        let mut hash = Sha256::new();
        std::io::copy(&mut File::open(path)?, &mut hash)?;
        ensure!(
            format!("{:x}", hash.finalize()) == artifact.sha256,
            "Stem model checksum failed. Remove and download it again."
        );
        ensure!(
            file_identity(path)? == identity,
            "Stem model changed during verification"
        );
        verified.insert(variant, identity);
    }
    Ok(())
}

pub fn setup(action: &str, variant: Variant, runtime: &Path) -> Result<Status> {
    let path = model_path(variant);
    let supported = runtime.is_file();
    let mut state = INSTALL.lock().unwrap_or_else(|e| e.into_inner());
    let install = state.entry(variant).or_default();
    let status = &mut install.status;
    match action {
        "status" => {}
        "install" => {
            ensure!(supported, "The bundled ONNX Runtime is unavailable");
            ensure!(!status.running, "Stem model download already in progress");
            if !path.is_file() || verify(variant, &path).is_err() {
                install.cancelled = false;
                status.running = true;
                status.downloaded = 0;
                status.error = None;
                if let Err(error) = std::thread::Builder::new()
                    .name("musicos-stem-install".into())
                    .spawn(move || {
                        let result = download(variant, &model_path(variant));
                        let mut state = INSTALL.lock().unwrap_or_else(|e| e.into_inner());
                        let install = state.entry(variant).or_default();
                        install.status.running = false;
                        install.status.error = result
                            .err()
                            .filter(|_| !install.cancelled)
                            .map(|error| error.to_string());
                    })
                {
                    status.running = false;
                    return Err(error.into());
                }
            }
        }
        "cancel" => install.cancelled = true,
        "remove" => {
            ensure!(
                !status.running,
                "Cancel the download before removing the model"
            );
            match fs::remove_file(&path) {
                Ok(()) => {}
                Err(error) if error.kind() == std::io::ErrorKind::NotFound => {}
                Err(error) => return Err(error.into()),
            }
            VERIFIED
                .lock()
                .unwrap_or_else(|e| e.into_inner())
                .remove(&variant);
            status.error = None;
            status.downloaded = 0;
        }
        _ => anyhow::bail!("Unknown stem model action"),
    }
    let mut status = status.clone();
    drop(state);
    status.supported = supported;
    status.total = variant.artifact().bytes;
    if !status.running && supported && path.is_file() {
        match verify(variant, &path) {
            Ok(()) => status.ready = true,
            Err(error) => status.error = Some(error.to_string()),
        }
    }
    Ok(status)
}

fn download(variant: Variant, path: &Path) -> Result<()> {
    let dir = path.parent().context("Missing stem model directory")?;
    fs::create_dir_all(dir)?;
    let mut staged = tempfile::NamedTempFile::new_in(dir)?;
    let artifact = variant.artifact();
    let url = format!(
        "https://huggingface.co/{}/resolve/{}/{}",
        artifact.repository, artifact.revision, artifact.filename
    );
    let client = reqwest::blocking::Client::builder()
        .connect_timeout(Duration::from_secs(15))
        .timeout(Duration::from_secs(600))
        .build()?;
    let mut response = client.get(url).send()?.error_for_status()?;
    let mut buffer = [0_u8; 65536];
    let mut hash = Sha256::new();
    let mut downloaded = 0;
    loop {
        let count = response.read(&mut buffer)?;
        if count == 0 {
            break;
        }
        downloaded += count as u64;
        ensure!(
            downloaded <= artifact.bytes,
            "Stem model exceeded its pinned download size"
        );
        hash.update(&buffer[..count]);
        staged.write_all(&buffer[..count])?;
        let mut state = INSTALL.lock().unwrap_or_else(|e| e.into_inner());
        let install = state.entry(variant).or_default();
        ensure!(!install.cancelled, "Stem model download canceled");
        install.status.downloaded = downloaded;
    }
    ensure!(
        downloaded == artifact.bytes && format!("{:x}", hash.finalize()) == artifact.sha256,
        "Stem model checksum failed. Retry the download."
    );
    staged.as_file().sync_all()?;
    let mut state = INSTALL.lock().unwrap_or_else(|e| e.into_inner());
    ensure!(
        !state.entry(variant).or_default().cancelled,
        "Stem model download canceled"
    );
    staged.persist(path)?;
    Ok(())
}

#[derive(Clone, PartialEq, Eq)]
struct RenderKey {
    variant: Variant,
    path: PathBuf,
    audio: Identity,
    model: Identity,
}

enum Update {
    Cache(Arc<Cache>),
    Complete(Result<(Option<Model>, usize)>),
}

struct Job {
    key: RenderKey,
    cancelled: Arc<AtomicBool>,
    started: Instant,
    updates: mpsc::Receiver<Update>,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize)]
#[serde(tag = "state", rename_all = "snake_case")]
pub enum RenderStatus {
    #[default]
    Idle,
    Preparing,
    Rendering {
        seconds: usize,
    },
    Ready,
    Unavailable {
        reason: &'static str,
    },
    Failed {
        reason: &'static str,
    },
}

pub struct PlaybackRenderer {
    runtime: PathBuf,
    cache_root: PathBuf,
    scratch: Option<Arc<Scratch>>,
    scratch_error: &'static str,
    scratch_retry_at: Instant,
    active: Option<RenderKey>,
    failed: Option<RenderKey>,
    caches: Vec<(RenderKey, Arc<Cache>)>,
    published: Arc<[Arc<Cache>]>,
    model: Option<(Variant, Identity, Model)>,
    current: Option<Job>,
    seek_revision: u64,
    priority: Option<usize>,
    prefetch_failed: Option<RenderKey>,
    chunk_time: f32,
}

fn stem_cache_root() -> PathBuf {
    let data = musicos_desktop::storage::desktop_data_dir();
    // Debug builds share installed models but keep a separate render lock and chunk cache
    // so `tauri dev` can separate stems while the installed app is open.
    if cfg!(debug_assertions) {
        data.join("stems-v1-debug")
    } else {
        data.join("stems-v1")
    }
}

fn scratch_reason(error: &anyhow::Error) -> &'static str {
    if error.to_string().contains("Another MusicOS window is using stem storage.") {
        "Another MusicOS window is using stem storage."
    } else {
        "Stem storage is unavailable."
    }
}

impl PlaybackRenderer {
    pub fn new(runtime: PathBuf) -> Self {
        Self::open(runtime, &stem_cache_root())
    }

    fn open(runtime: PathBuf, cache_root: &Path) -> Self {
        let mut renderer = Self {
            runtime,
            cache_root: cache_root.to_path_buf(),
            scratch: None,
            scratch_error: "Stem storage is unavailable.",
            scratch_retry_at: Instant::now(),
            active: None,
            failed: None,
            caches: Vec::new(),
            published: Arc::new([]),
            model: None,
            current: None,
            seek_revision: 0,
            priority: None,
            prefetch_failed: None,
            chunk_time: 0.,
        };
        renderer.reopen_scratch();
        renderer
    }

    fn reopen_scratch(&mut self) {
        if self.scratch.is_some() || Instant::now() < self.scratch_retry_at {
            return;
        }
        self.scratch_retry_at = Instant::now() + Duration::from_secs(2);
        match Scratch::open(&self.cache_root) {
            Ok(scratch) => {
                self.scratch = Some(Arc::new(scratch));
                self.scratch_error = "Stem storage is unavailable.";
            }
            Err(error) => {
                self.scratch_error = scratch_reason(&error);
                eprintln!("AI stem cache unavailable: {error:#}");
            }
        }
    }

    pub fn update(
        &mut self,
        snapshot: &LocalPlaybackSnapshot,
        mode: Stems,
        variant: Variant,
        player: &LocalPlaybackClient,
    ) -> RenderStatus {
        self.reopen_scratch();
        let Some(scratch) = self.scratch.clone() else {
            return RenderStatus::Unavailable {
                reason: self.scratch_error,
            };
        };
        let model_path = model_path(variant);
        let target = snapshot
            .track
            .as_ref()
            .filter(|_| mode != Stems::Mix)
            .map(|track| self.render_key(&model_path, track.duration, &track.path, variant));
        let key = target.as_ref().and_then(|target| target.as_ref().ok());
        let changed = self.active.as_ref() != key;
        if changed {
            self.active = key.cloned();
            self.failed = None;
        }
        let position = snapshot.position;
        let (seek_revision, seek_position) = snapshot.last_seek;
        let seek = self.seek_revision != seek_revision;
        self.seek_revision = seek_revision;
        if changed || seek {
            self.priority = key.map(|_| block_at(if seek { seek_position } else { position }));
        }
        let next = snapshot
            .queue_index
            .filter(|_| snapshot.repeat != "one")
            .and_then(|index| snapshot.queue.get(index + 1))
            .and_then(|track| {
                self.render_key(&model_path, track.duration, &track.path, variant)
                    .ok()
            });

        if let Some(job) = self.current.take() {
            if changed || seek || (Some(&job.key) != key && next.as_ref() != Some(&job.key)) {
                job.cancelled.store(true, Ordering::Release);
            }
            loop {
                match job.updates.try_recv() {
                    Ok(Update::Cache(cache)) => {
                        self.caches.retain(|(key, _)| key != &job.key);
                        self.caches.push((job.key.clone(), cache.clone()));
                        if self.caches.len() > 8 {
                            self.caches.remove(0);
                        }
                    }
                    Ok(Update::Complete(Ok((model, frames)))) => {
                        if let Some(model) = model {
                            self.model = Some((job.key.variant, job.key.model, model));
                            if frames != 0 {
                                let elapsed = job.started.elapsed().as_secs_f32();
                                self.chunk_time = if self.chunk_time == 0. {
                                    elapsed
                                } else {
                                    self.chunk_time * 0.75 + elapsed * 0.25
                                };
                            }
                        }
                        break;
                    }
                    Ok(Update::Complete(Err(error))) => {
                        if !job.cancelled.load(Ordering::Acquire) {
                            if Some(&job.key) == key {
                                self.failed = Some(job.key.clone());
                            } else {
                                self.prefetch_failed = Some(job.key.clone());
                            }
                            eprintln!("AI stem separation unavailable: {error:#}");
                        }
                        break;
                    }
                    Err(mpsc::TryRecvError::Disconnected) => {
                        if Some(&job.key) == key && !job.cancelled.load(Ordering::Acquire) {
                            self.failed = Some(job.key.clone());
                        }
                        break;
                    }
                    Err(mpsc::TryRecvError::Empty) => {
                        self.current = Some(job);
                        break;
                    }
                }
            }
        }

        self.publish_caches(variant, &model_path, player);
        let key = match target {
            Some(Ok(key)) if snapshot.audition.is_none() => key,
            Some(Err(reason)) => return RenderStatus::Unavailable { reason },
            _ => return RenderStatus::Idle,
        };
        if self.failed.as_ref() == Some(&key) {
            return RenderStatus::Failed {
                reason: "The selected model could not separate this song.",
            };
        }
        let cache = self.cache(&key);
        let start = block_at(position);
        let duration = snapshot.track.as_ref().unwrap().duration.max(0) as f32;
        let limit = block_at(MAX_DURATION.as_secs_f32()).saturating_sub(1);
        let end = if duration == 0. {
            limit
        } else {
            block_at(duration).min(limit)
        };
        let ready = cache.as_ref().map_or(0, |cache| {
            (start..=end)
                .take(8)
                .map_while(|block| cache.frames(block))
                .sum::<usize>()
        });
        let prediction = if !snapshot.is_playing {
            start
        } else {
            block_at(position + self.chunk_time * snapshot.listening.speed + 3.)
                .clamp(start, end.max(start))
        };
        let desired = next_block(self.priority, prediction, end, |block| {
            cache
                .as_ref()
                .is_none_or(|cache| {
                    !cache.eof_before(block)
                        && (needs_render(cache.frames(block))
                            && !(cache.frames(block) == Some(SAMPLE_RATE as usize * 6)
                                && cache.eof_before(block + 1)))
                })
        });
        if let Some(job) = &self.current {
            if job.key != key && desired.is_some() {
                job.cancelled.store(true, Ordering::Release);
            }
        } else if let Some(block) = desired {
            self.priority = None;
            self.start(key.clone(), model_path, scratch, cache.clone(), block);
        } else if let Some(next) =
            next.filter(|next| next != &key && self.prefetch_failed.as_ref() != Some(next))
        {
            self.priority = None;
            let cache = self.cache(&next);
            let end = snapshot
                .queue_index
                .and_then(|i| snapshot.queue.get(i + 1))
                .map_or(0, |track| block_at(track.duration.max(0) as f32).min(limit));
            if let Some(block) = (0..=end).find(|block| {
                cache
                    .as_ref()
                    .is_none_or(|cache| {
                        !cache.eof_before(*block)
                            && needs_render(cache.frames(*block))
                            && !(cache.frames(*block) == Some(SAMPLE_RATE as usize * 6)
                                && cache.eof_before(*block + 1))
                    })
            }) {
                self.start(next, model_path, scratch, cache, block);
            }
        }
        if ready != 0 && desired.is_none() {
            RenderStatus::Ready
        } else if ready != 0 {
            RenderStatus::Rendering {
                seconds: ready / SAMPLE_RATE as usize,
            }
        } else {
            RenderStatus::Preparing
        }
    }

    fn cache(&self, key: &RenderKey) -> Option<Arc<Cache>> {
        self.caches
            .iter()
            .find(|(candidate, _)| key == candidate)
            .map(|(_, cache)| cache.clone())
    }

    fn publish_caches(
        &mut self,
        variant: Variant,
        model_path: &Path,
        player: &LocalPlaybackClient,
    ) {
        let model = file_identity(model_path).ok();
        let caches: Vec<_> = self
            .caches
            .iter()
            .filter(|(key, _)| key.variant == variant && Some(key.model) == model)
            .map(|(_, cache)| cache.clone())
            .collect();
        if caches.len() == self.published.len()
            && caches
                .iter()
                .zip(self.published.iter())
                .all(|(new, old)| Arc::ptr_eq(new, old))
        {
            return;
        }
        let caches: Arc<[_]> = caches.into();
        if player
            .send(LocalPlaybackCommand::SetStemCaches(caches.clone()))
            .is_ok()
        {
            self.published = caches;
        }
    }

    fn start(
        &mut self,
        key: RenderKey,
        model_path: PathBuf,
        scratch: Arc<Scratch>,
        cache: Option<Arc<Cache>>,
        block: usize,
    ) {
        let (send, updates) = mpsc::channel();
        let cancelled = Arc::new(AtomicBool::new(false));
        let token = cancelled.clone();
        let runtime = self.runtime.clone();
        let worker_key = key.clone();
        let model = self
            .model
            .take()
            .filter(|(variant, identity, _)| (*variant, *identity) == (key.variant, key.model))
            .map(|(_, _, model)| model);
        let spawn = std::thread::Builder::new()
            .name("musicos-stem-render".into())
            .spawn(move || {
                let keep_going = || !token.load(Ordering::Acquire);
                let result = (|| {
                    let cache = match cache {
                        Some(cache) => cache,
                        None => {
                            let cache = Arc::new(Cache::open(
                                &scratch.path,
                                &worker_key.path,
                                worker_key.variant,
                                keep_going,
                            )?);
                            let _ = send.send(Update::Cache(cache.clone()));
                            cache
                        }
                    };
                    if !keep_going()
                        || cache.eof_before(block)
                        || block_seconds(block) >= MAX_DURATION.as_secs() as usize
                    {
                        return Ok((model, 0));
                    }
                    if !needs_render(cache.frames(block))
                        || cache.frames(block) == Some(SAMPLE_RATE as usize * 6)
                            && cache.eof_before(block + 1)
                    {
                        return Ok((model, cache.frames(block).unwrap_or(0)));
                    }
                    let mut model = match model {
                        Some(model) => model,
                        None => {
                            verify(worker_key.variant, &model_path)?;
                            ensure!(keep_going(), "Stem separation cancelled");
                            Model::load(worker_key.variant, &model_path, &runtime)?
                        }
                    };
                    let frames = cache.render(&mut model, block, keep_going)?;
                    Ok((Some(model), frames))
                })();
                let _ = send.send(Update::Complete(result));
            });
        match spawn {
            Ok(_) => {
                self.current = Some(Job {
                    key,
                    cancelled,
                    updates,
                    started: Instant::now(),
                })
            }
            Err(error) => {
                self.failed = Some(key);
                eprintln!("Could not start AI stem separation: {error}");
            }
        }
    }

    fn render_key(
        &self,
        model_path: &Path,
        duration: i32,
        track_path: &str,
        variant: Variant,
    ) -> std::result::Result<RenderKey, &'static str> {
        if i64::from(duration) > MAX_DURATION.as_secs() as i64 {
            return Err("AI stems support songs up to 30 minutes.");
        }
        if !self.runtime.is_file() {
            return Err("The bundled AI runtime is unavailable.");
        }
        let model = file_identity(model_path)
            .map_err(|_| "Install the selected stem model in Settings → Models.")?;
        if model.0 != variant.artifact().bytes {
            return Err("Remove and reinstall the selected stem model in Settings → Models.");
        }
        let path = PathBuf::from(track_path);
        let audio = file_identity(&path).map_err(|_| "The song file is unavailable.")?;
        Ok(RenderKey {
            variant,
            path,
            audio,
            model,
        })
    }
}

fn next_block(
    priority: Option<usize>,
    prediction: usize,
    end: usize,
    mut missing: impl FnMut(usize) -> bool,
) -> Option<usize> {
    (priority.unwrap_or(prediction)..=end).find(|&block| missing(block))
}

impl Drop for PlaybackRenderer {
    fn drop(&mut self) {
        if let Some(job) = &self.current {
            job.cancelled.store(true, Ordering::Release);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn seek_prioritizes_the_requested_region_and_skips_resumed_chunks() {
        let missing = |block| block != 4 && block != 5;
        assert_eq!(next_block(None, 9, 12, missing), Some(9));
        assert_eq!(next_block(Some(3), 9, 12, missing), Some(3));
        assert_eq!(next_block(Some(4), 9, 12, missing), Some(6));
    }

    #[test]
    fn render_requirements_explain_missing_and_invalid_files() {
        let root = tempfile::tempdir().unwrap();
        let runtime = root.path().join("runtime");
        let renderer = PlaybackRenderer::open(runtime.clone(), root.path());
        let model = root.path().join("model.onnx");
        let audio = root.path().join("audio.wav");
        let path = audio.to_str().unwrap();
        let variant = Variant::default();
        let reason = || renderer.render_key(&model, 20, path, variant).err();
        assert_eq!(reason(), Some("The bundled AI runtime is unavailable."));
        fs::write(runtime, []).unwrap();
        assert_eq!(
            reason(),
            Some("Install the selected stem model in Settings → Models.")
        );
        fs::write(&model, []).unwrap();
        assert_eq!(
            reason(),
            Some("Remove and reinstall the selected stem model in Settings → Models.")
        );
    }

    #[test]
    fn scratch_sweeps_stale_renders_without_touching_live_ones() {
        let root = tempfile::tempdir().unwrap();
        let old = root.path().join("renders");
        fs::create_dir(&old).unwrap();
        let stale = old.join("leftover.wav");
        fs::write(&stale, b"test").unwrap();
        let scratch = Scratch::open(root.path()).unwrap();
        assert!(!stale.exists());
        let file = scratch.path.join("partial.pcm");
        fs::write(&file, b"test").unwrap();
        let busy = match Scratch::open(root.path()) {
            Ok(_) => panic!("second stem storage open should fail while the lock is held"),
            Err(error) => error,
        };
        assert_eq!(scratch_reason(&busy), "Another MusicOS window is using stem storage.");
        assert!(file.is_file());
        drop(scratch);
        let fresh = Scratch::open(root.path()).unwrap();
        assert!(fresh.path.is_dir());
        assert!(file.is_file());
    }

    #[test]
    fn renderer_retries_stem_storage_after_the_lock_is_released() {
        let root = tempfile::tempdir().unwrap();
        let held = Scratch::open(root.path()).unwrap();
        let mut renderer = PlaybackRenderer::open(root.path().join("runtime"), root.path());
        assert!(renderer.scratch.is_none());
        assert_eq!(renderer.scratch_error, "Another MusicOS window is using stem storage.");
        drop(held);
        renderer.scratch_retry_at = Instant::now();
        renderer.reopen_scratch();
        assert!(renderer.scratch.is_some());
    }
}
