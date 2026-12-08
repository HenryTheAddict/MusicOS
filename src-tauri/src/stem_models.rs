use anyhow::{ensure, Context, Result};
use musicos_desktop::local::{
    ai_stems::{file_identity, preflight, Model, Render, Variant, MAX_DURATION, SAMPLE_RATE},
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
        atomic::{AtomicBool, AtomicUsize, Ordering},
        mpsc, Arc, LazyLock, Mutex,
    },
    time::{Duration, SystemTime},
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
        fs2::FileExt::try_lock_exclusive(&lock)?;
        let path = root.join("renders");
        match fs::remove_dir_all(&path) {
            Ok(()) => {}
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => {}
            Err(error) => return Err(error.into()),
        }
        fs::create_dir(&path)?;
        Ok(Self { path, _lock: lock })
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

struct Job {
    key: RenderKey,
    cancelled: Arc<AtomicBool>,
    frames: Arc<AtomicUsize>,
    result: mpsc::Receiver<std::result::Result<Render, &'static str>>,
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
    scratch: Option<Arc<Scratch>>,
    ready: Option<RenderKey>,
    failed: Option<(RenderKey, &'static str)>,
    current: Option<Job>,
}

impl PlaybackRenderer {
    pub fn new(runtime: PathBuf) -> Self {
        let scratch = Scratch::open(&musicos_desktop::storage::desktop_data_dir().join("stems-v1"))
            .map_err(|error| eprintln!("AI stem scratch unavailable: {error:#}"))
            .ok()
            .map(Arc::new);
        Self {
            runtime,
            scratch,
            ready: None,
            failed: None,
            current: None,
        }
    }

    pub fn update(
        &mut self,
        snapshot: &LocalPlaybackSnapshot,
        mode: Stems,
        variant: Variant,
        player: &LocalPlaybackClient,
    ) -> RenderStatus {
        let Some(scratch) = &self.scratch else {
            return RenderStatus::Unavailable {
                reason: "Stem storage is unavailable.",
            };
        };
        let model_path = model_path(variant);
        let target = snapshot
            .track
            .as_ref()
            .map(|track| self.render_key(&model_path, track.duration, &track.path, variant));
        let key = target.as_ref().and_then(|target| target.as_ref().ok());
        if self.ready.is_some() && self.ready.as_ref() != key {
            self.ready = None;
            let _ = player.send(LocalPlaybackCommand::SetStemRender(None));
        }
        if mode == Stems::Mix || self.failed.as_ref().map(|(key, _)| key) != key {
            self.failed = None;
        }
        if let Some(job) = &self.current {
            if mode == Stems::Mix || Some(&job.key) != key {
                job.cancelled.store(true, Ordering::Release);
            }
            let result = match job.result.try_recv() {
                Ok(result) => result,
                Err(mpsc::TryRecvError::Empty) => {
                    return if mode == Stems::Mix || snapshot.audition.is_some() {
                        RenderStatus::Idle
                    } else if let Some(Err(reason)) = target {
                        RenderStatus::Unavailable { reason }
                    } else if job.cancelled.load(Ordering::Acquire) {
                        RenderStatus::Preparing
                    } else {
                        match job.frames.load(Ordering::Relaxed) {
                            0 => RenderStatus::Preparing,
                            frames => RenderStatus::Rendering {
                                seconds: frames / SAMPLE_RATE as usize,
                            },
                        }
                    };
                }
                Err(mpsc::TryRecvError::Disconnected) => {
                    Err("The AI stem worker stopped unexpectedly.")
                }
            };
            if !job.cancelled.load(Ordering::Acquire) {
                match result {
                    Ok(render) => {
                        match player
                            .send(LocalPlaybackCommand::SetStemRender(Some(Arc::new(render))))
                        {
                            Ok(()) => self.ready = Some(job.key.clone()),
                            Err(error) => {
                                self.failed = Some((
                                    job.key.clone(),
                                    "Playback could not load the separated audio.",
                                ));
                                eprintln!("Could not deliver AI stem render: {error:#}");
                            }
                        }
                    }
                    Err(reason) => {
                        self.failed = Some((job.key.clone(), reason));
                    }
                }
            }
            self.current = None;
        }
        if mode == Stems::Mix || snapshot.audition.is_some() {
            return RenderStatus::Idle;
        }
        let key = match target {
            Some(Ok(key)) => key,
            Some(Err(reason)) => return RenderStatus::Unavailable { reason },
            None => return RenderStatus::Idle,
        };
        if let Some((_, reason)) = &self.failed {
            return RenderStatus::Failed { reason };
        }
        if self.ready.as_ref() == Some(&key) {
            return RenderStatus::Ready;
        }
        let (send, result) = mpsc::sync_channel(1);
        let cancelled = Arc::new(AtomicBool::new(false));
        let token = cancelled.clone();
        let frames = Arc::new(AtomicUsize::new(0));
        let progress = frames.clone();
        let path = key.path.clone();
        let runtime = self.runtime.clone();
        let scratch = scratch.clone();
        match std::thread::Builder::new()
            .name("musicos-stem-render".into())
            .spawn(move || {
                let mut reason = "The song could not be prepared for AI separation.";
                let result = (|| -> Result<Render> {
                    preflight(&path, || !token.load(Ordering::Acquire))?;
                    reason = "Remove and reinstall the selected stem model in Settings → Models.";
                    verify(variant, &model_path)?;
                    ensure!(!token.load(Ordering::Acquire), "Stem separation cancelled");
                    reason = "The AI stem model could not be loaded.";
                    let mut model = Model::load(variant, &model_path, &runtime)?;
                    reason = "AI separation could not finish this song.";
                    Render::create(
                        &mut model,
                        &path,
                        &scratch.path,
                        || !token.load(Ordering::Acquire),
                        |written| progress.store(written, Ordering::Relaxed),
                    )
                })();
                let _ = send.send(result.map_err(|error| {
                    if !token.load(Ordering::Acquire) {
                        eprintln!("AI stem separation unavailable: {error:#}");
                    }
                    reason
                }));
            }) {
            Ok(_) => {
                self.current = Some(Job {
                    key,
                    cancelled,
                    frames,
                    result,
                });
                RenderStatus::Preparing
            }
            Err(error) => {
                let reason = "The AI stem worker could not start.";
                self.failed = Some((key, reason));
                eprintln!("Could not start AI stem separation: {error}");
                RenderStatus::Failed { reason }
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
    fn render_requirements_explain_missing_and_invalid_files() {
        let root = tempfile::tempdir().unwrap();
        let runtime = root.path().join("runtime");
        let renderer = PlaybackRenderer {
            runtime: runtime.clone(),
            scratch: None,
            ready: None,
            failed: None,
            current: None,
        };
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
        let scratch = Scratch::open(root.path()).unwrap();
        let file = scratch.path.join("leftover.wav");
        fs::write(&file, b"test").unwrap();
        assert!(Scratch::open(root.path()).is_err());
        assert!(file.is_file());
        drop(scratch);
        let fresh = Scratch::open(root.path()).unwrap();
        assert!(fresh.path.is_dir());
        assert!(!file.exists());
    }
}
