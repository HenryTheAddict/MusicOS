use anyhow::{ensure, Context, Result};
use musicos_desktop::local::{
    ai_stems::{file_identity, preflight, Model, Render, Variant, MAX_DURATION},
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
    result: mpsc::Receiver<Result<Render>>,
}

pub struct PlaybackRenderer {
    runtime: PathBuf,
    scratch: Option<Arc<Scratch>>,
    ready: Option<RenderKey>,
    attempted: Option<RenderKey>,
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
            attempted: None,
            current: None,
        }
    }

    pub fn update(
        &mut self,
        snapshot: &LocalPlaybackSnapshot,
        mode: Stems,
        variant: Variant,
        player: &LocalPlaybackClient,
    ) {
        let Some(scratch) = &self.scratch else {
            return;
        };
        let model_path = model_path(variant);
        let key = snapshot.track.as_ref().and_then(|track| {
            if i64::from(track.duration) > MAX_DURATION.as_secs() as i64 {
                return None;
            }
            let model = file_identity(&model_path).ok()?;
            if model.0 != variant.artifact().bytes || !self.runtime.is_file() {
                return None;
            }
            let path = PathBuf::from(&track.path);
            let audio = file_identity(&path).ok()?;
            Some(RenderKey {
                variant,
                path,
                audio,
                model,
            })
        });
        if self.ready.is_some() && self.ready != key {
            self.ready = None;
            let _ = player.send(LocalPlaybackCommand::SetStemRender(None));
        }
        if self.attempted != key {
            self.attempted = None;
        }
        if let Some(job) = &self.current {
            if mode == Stems::Mix || Some(&job.key) != key.as_ref() {
                job.cancelled.store(true, Ordering::Release);
            }
            let result = match job.result.try_recv() {
                Ok(result) => result,
                Err(mpsc::TryRecvError::Empty) => return,
                Err(mpsc::TryRecvError::Disconnected) => {
                    Err(anyhow::anyhow!("AI stem worker stopped"))
                }
            };
            if !job.cancelled.load(Ordering::Acquire) {
                self.attempted = Some(job.key.clone());
                match result {
                    Ok(render) => {
                        self.ready = Some(job.key.clone());
                        let _ = player
                            .send(LocalPlaybackCommand::SetStemRender(Some(Arc::new(render))));
                    }
                    Err(error) => eprintln!("AI stem separation unavailable: {error:#}"),
                }
            }
            self.current = None;
        }
        let Some(key) = key else {
            return;
        };
        if mode == Stems::Mix
            || snapshot.audition.is_some()
            || self.attempted.as_ref() == Some(&key)
            || self.ready.as_ref() == Some(&key)
        {
            return;
        }
        let (send, result) = mpsc::sync_channel(1);
        let cancelled = Arc::new(AtomicBool::new(false));
        let token = cancelled.clone();
        let path = key.path.clone();
        let runtime = self.runtime.clone();
        let scratch = scratch.clone();
        match std::thread::Builder::new()
            .name("musicos-stem-render".into())
            .spawn(move || {
                let result = (|| {
                    preflight(&path, || !token.load(Ordering::Acquire))?;
                    verify(variant, &model_path)?;
                    ensure!(!token.load(Ordering::Acquire), "Stem separation cancelled");
                    let mut model = Model::load(variant, &model_path, &runtime)?;
                    Render::create(&mut model, &path, &scratch.path, || {
                        !token.load(Ordering::Acquire)
                    })
                })();
                let _ = send.send(result);
            }) {
            Ok(_) => {
                self.current = Some(Job {
                    key,
                    cancelled,
                    result,
                })
            }
            Err(error) => {
                self.attempted = Some(key);
                eprintln!("Could not start AI stem separation: {error}");
            }
        }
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
