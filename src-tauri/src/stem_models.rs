use anyhow::{ensure, Context, Result};
use musicos_desktop::local::{
    ai_stems::{file_identity, Model, Render, BYTES, REVISION, SHA256},
    stems::Stems,
    LocalPlaybackClient, LocalPlaybackCommand, LocalPlaybackSnapshot,
};
use serde::Serialize;
use sha2::{Digest, Sha256};
use std::{
    fs::{self, File},
    io::{Read, Write},
    path::{Path, PathBuf},
    sync::{
        atomic::{AtomicBool, Ordering},
        mpsc, Arc, Mutex,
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
static INSTALL: Mutex<Option<Status>> = Mutex::new(None);
static CANCEL: AtomicBool = AtomicBool::new(false);
type Identity = (u64, SystemTime);
static VERIFIED: Mutex<Option<Identity>> = Mutex::new(None);

fn model_path() -> PathBuf {
    musicos_desktop::storage::desktop_data_dir()
        .join("stems-v1")
        .join("htdemucs.onnx")
}

fn verify(path: &Path) -> Result<()> {
    let identity = file_identity(path)?;
    ensure!(
        identity.0 == BYTES,
        "Stem model size check failed. Remove and download it again."
    );
    let mut verified = VERIFIED.lock().unwrap_or_else(|e| e.into_inner());
    if *verified != Some(identity) {
        let mut hash = Sha256::new();
        std::io::copy(&mut File::open(path)?, &mut hash)?;
        ensure!(
            format!("{:x}", hash.finalize()) == SHA256,
            "Stem model checksum failed. Remove and download it again."
        );
        ensure!(
            file_identity(path)? == identity,
            "Stem model changed during verification"
        );
        *verified = Some(identity);
    }
    Ok(())
}

pub fn setup(action: &str, runtime: &Path) -> Result<Status> {
    let path = model_path();
    let supported = runtime.is_file();
    let mut state = INSTALL.lock().unwrap_or_else(|e| e.into_inner());
    let status = state.get_or_insert_with(Status::default);
    match action {
        "status" => {}
        "install" => {
            ensure!(supported, "The bundled ONNX Runtime is unavailable");
            ensure!(!status.running, "Stem model download already in progress");
            if !path.is_file() || verify(&path).is_err() {
                CANCEL.store(false, Ordering::Release);
                status.running = true;
                status.downloaded = 0;
                status.error = None;
                if let Err(error) = std::thread::Builder::new()
                    .name("musicos-stem-install".into())
                    .spawn(move || {
                        let result = download(&model_path());
                        let mut state = INSTALL.lock().unwrap_or_else(|e| e.into_inner());
                        let status = state.get_or_insert_with(Status::default);
                        status.running = false;
                        status.error = result
                            .err()
                            .filter(|_| !CANCEL.load(Ordering::Acquire))
                            .map(|error| error.to_string());
                    })
                {
                    status.running = false;
                    return Err(error.into());
                }
            }
        }
        "cancel" => CANCEL.store(true, Ordering::Release),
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
            *VERIFIED.lock().unwrap_or_else(|e| e.into_inner()) = None;
            status.error = None;
            status.downloaded = 0;
        }
        _ => anyhow::bail!("Unknown stem model action"),
    }
    let mut status = status.clone();
    drop(state);
    status.supported = supported;
    status.total = BYTES;
    if !status.running && supported && path.is_file() {
        match verify(&path) {
            Ok(()) => status.ready = true,
            Err(error) => status.error = Some(error.to_string()),
        }
    }
    Ok(status)
}

fn download(path: &Path) -> Result<()> {
    let dir = path.parent().context("Missing stem model directory")?;
    fs::create_dir_all(dir)?;
    let mut staged = tempfile::NamedTempFile::new_in(dir)?;
    let url = format!(
        "https://huggingface.co/timcsy/demucs-web-onnx/resolve/{REVISION}/htdemucs_embedded.onnx"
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
        ensure!(
            !CANCEL.load(Ordering::Acquire),
            "Stem model download canceled"
        );
        let count = response.read(&mut buffer)?;
        if count == 0 {
            break;
        }
        downloaded += count as u64;
        ensure!(
            downloaded <= BYTES,
            "Stem model exceeded its pinned download size"
        );
        hash.update(&buffer[..count]);
        staged.write_all(&buffer[..count])?;
        INSTALL
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .get_or_insert_with(Status::default)
            .downloaded = downloaded;
    }
    ensure!(
        downloaded == BYTES && format!("{:x}", hash.finalize()) == SHA256,
        "Stem model checksum failed. Retry the download."
    );
    staged.as_file().sync_all()?;
    let _lock = INSTALL.lock().unwrap_or_else(|e| e.into_inner());
    ensure!(
        !CANCEL.load(Ordering::Acquire),
        "Stem model download canceled"
    );
    staged.persist(path)?;
    Ok(())
}

#[derive(Clone, PartialEq, Eq)]
struct RenderKey {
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
    model: PathBuf,
    runtime: PathBuf,
    ready: Option<RenderKey>,
    attempted: Option<RenderKey>,
    current: Option<Job>,
}

impl PlaybackRenderer {
    pub fn new(runtime: PathBuf) -> Self {
        Self {
            model: model_path(),
            runtime,
            ready: None,
            attempted: None,
            current: None,
        }
    }

    pub fn update(
        &mut self,
        snapshot: &LocalPlaybackSnapshot,
        mode: Stems,
        player: &LocalPlaybackClient,
    ) {
        let key = snapshot.track.as_ref().and_then(|track| {
            let model = file_identity(&self.model).ok()?;
            if model.0 != BYTES || !self.runtime.is_file() {
                return None;
            }
            let path = PathBuf::from(&track.path);
            let audio = file_identity(&path).ok()?;
            Some(RenderKey { path, audio, model })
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
        let model = self.model.clone();
        let runtime = self.runtime.clone();
        match std::thread::Builder::new()
            .name("musicos-stem-render".into())
            .spawn(move || {
                let result = (|| {
                    verify(&model)?;
                    ensure!(!token.load(Ordering::Acquire), "Stem separation cancelled");
                    let mut model = Model::load(&model, &runtime)?;
                    Render::create(&mut model, &path, &std::env::temp_dir(), || {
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
