//! One musicOS library shared through iCloud Drive. Each device publishes its index in the
//! format the iPhone app reads, and every device applies the others' changes automatically.
//! Credentials, playback state and device settings never enter the folder.
//!
//! The index also carries a `sync` ledger (see `cloud_ledger`). iPhones and older versions ignore
//! it; for those, changes are worked out by comparing their index with the previous one.
use crate::{cloud_ledger::Ledger, cloud_library::Blob};
use anyhow::{ensure, Context, Result};
use rand::RngCore;
use serde::{Deserialize, Serialize};
use serde_json::{json, Map, Value};
use sha2::{Digest, Sha256};
use std::{
    collections::{BTreeMap, HashMap, HashSet},
    fs,
    io::Read,
    path::{Path, PathBuf},
    sync::{
        atomic::{AtomicBool, Ordering},
        Arc, Mutex,
    },
    time::{Duration, Instant, SystemTime, UNIX_EPOCH},
};

pub const LIBRARY_FOLDER: &str = "musicOS Library";
const DOCUMENT_LIMIT: u64 = 24 * 1024 * 1024;
/// Swift's `JSONEncoder` writes `Date` as seconds since 2001-01-01.
const REFERENCE_EPOCH: f64 = 978_307_200.0;

#[derive(Clone, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub struct Asset {
    pub kind: String,
    pub hash: String,
    pub bytes: i64,
}
impl Asset {
    fn name(&self) -> String {
        format!("{}-{}", self.kind, self.hash)
    }
    fn valid(&self) -> bool {
        ["audio", "artwork", "lyrics"].contains(&self.kind.as_str())
            && self.bytes >= 0
            && valid_hash(&self.hash)
    }
}
fn valid_hash(value: &str) -> bool {
    value.len() == 64
        && value
            .bytes()
            .all(|b| b.is_ascii_digit() || (b'a'..=b'f').contains(&b))
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Manifest {
    pub version: i64,
    pub device: String,
    pub name: String,
    pub updated: f64,
    pub songs: usize,
    pub assets: Vec<Asset>,
    #[serde(with = "base64_data")]
    pub catalogue: Vec<u8>,
}
mod base64_data {
    use base64::Engine;
    use serde::{Deserialize, Deserializer, Serializer};
    pub fn serialize<S: Serializer>(value: &[u8], s: S) -> Result<S::Ok, S::Error> {
        s.serialize_str(&base64::engine::general_purpose::STANDARD.encode(value))
    }
    pub fn deserialize<'de, D: Deserializer<'de>>(d: D) -> Result<Vec<u8>, D::Error> {
        let text = String::deserialize(d)?;
        base64::engine::general_purpose::STANDARD
            .decode(text)
            .map_err(serde::de::Error::custom)
    }
}

fn now_unix() -> f64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default()
        .as_secs_f64()
}
fn hex(bytes: &[u8]) -> String {
    bytes.iter().map(|b| format!("{b:02x}")).collect()
}
pub fn new_device_id() -> String {
    let mut b = [0u8; 16];
    rand::rngs::OsRng.fill_bytes(&mut b);
    b[6] = (b[6] & 0x0f) | 0x40;
    b[8] = (b[8] & 0x3f) | 0x80;
    let h = hex(&b).to_ascii_uppercase();
    format!(
        "{}-{}-{}-{}-{}",
        &h[0..8],
        &h[8..12],
        &h[12..16],
        &h[16..20],
        &h[20..32]
    )
}
fn valid_device(value: &str) -> bool {
    let parts: Vec<_> = value.split('-').collect();
    parts.iter().map(|p| p.len()).eq([8, 4, 4, 4, 12])
        && parts
            .iter()
            .all(|p| p.bytes().all(|b| b.is_ascii_hexdigit()))
}

/// The iCloud Drive folder the system iCloud client keeps in sync, when present.
pub fn detected_drive() -> Option<PathBuf> {
    let home =
        std::env::var_os(if cfg!(windows) { "USERPROFILE" } else { "HOME" }).map(PathBuf::from)?;
    let path = if cfg!(target_os = "macos") {
        home.join("Library/Mobile Documents/com~apple~CloudDocs")
    } else if cfg!(windows) {
        home.join("iCloudDrive")
    } else {
        return None;
    };
    path.is_dir().then_some(path)
}

fn sha256_file(path: &Path, cancel: &AtomicBool) -> Result<(String, u64)> {
    let meta = fs::symlink_metadata(path)?;
    ensure!(meta.is_file(), "A library file is unavailable.");
    let mut file = fs::File::open(path)?;
    let (mut hash, mut buffer, mut bytes) = (Sha256::new(), vec![0u8; 1 << 20], 0u64);
    loop {
        ensure!(
            !cancel.load(Ordering::Relaxed),
            "iCloud transfer cancelled."
        );
        let n = file.read(&mut buffer)?;
        if n == 0 {
            break;
        }
        bytes += n as u64;
        hash.update(&buffer[..n]);
    }
    Ok((hex(&hash.finalize()), bytes))
}

/// Remembers file hashes by size and modification time so repeat saves stay cheap.
#[derive(Default, Serialize, Deserialize)]
pub struct HashCache(BTreeMap<String, (u64, u128, String)>);
impl HashCache {
    pub fn load(path: &Path) -> Self {
        fs::read(path)
            .ok()
            .and_then(|b| serde_json::from_slice(&b).ok())
            .unwrap_or_default()
    }
    pub fn save(&self, path: &Path) -> Result<()> {
        musicos_desktop::storage::atomic_write_json(path, self)
    }
    fn stamp(path: &Path) -> Option<(u64, u128)> {
        let meta = fs::metadata(path).ok()?;
        Some((
            meta.len(),
            meta.modified()
                .ok()?
                .duration_since(UNIX_EPOCH)
                .ok()?
                .as_nanos(),
        ))
    }
    pub fn known(&self, path: &Path) -> Option<String> {
        let (size, modified) = Self::stamp(path)?;
        self.0
            .get(&path.to_string_lossy().to_string())
            .filter(|(s, m, _)| *s == size && *m == modified)
            .map(|v| v.2.clone())
    }
    /// The file's hash, or `None` when it cannot be read right now.
    pub fn hash_of(&mut self, path: &Path, cancel: &AtomicBool) -> Option<String> {
        self.hash(path, cancel).ok().map(|asset| asset.hash)
    }
    fn hash(&mut self, path: &Path, cancel: &AtomicBool) -> Result<Asset> {
        let key = path.to_string_lossy().to_string();
        let stamp = Self::stamp(path).context("A library file is unavailable.")?;
        if let Some(hash) = self.known(path) {
            return Ok(Asset {
                kind: String::new(),
                hash,
                bytes: stamp.0 as i64,
            });
        }
        let (hash, bytes) = sha256_file(path, cancel)?;
        ensure!(
            Self::stamp(path) == Some(stamp),
            "{CHANGED}"
        );
        self.0.insert(key, (stamp.0, stamp.1, hash.clone()));
        Ok(Asset {
            kind: String::new(),
            hash,
            bytes: bytes as i64,
        })
    }
}

const MISMATCH: &str = "An iCloud file did not match its library index. Wait for iCloud Drive to finish and try again.";

/// Copies through a hidden partial file on the destination volume and checks the hash.
fn copy_verified(
    source: &Path,
    target: &Path,
    expected: &Asset,
    cancel: &AtomicBool,
) -> Result<()> {
    let parent = target.parent().context("Invalid iCloud destination")?;
    fs::create_dir_all(parent)?;
    let staged = parent.join(format!(".musicOS-{}.partial", new_device_id()));
    let result = (|| {
        let meta = fs::metadata(source)?;
        ensure!(
            meta.is_file() && meta.len() as i64 == expected.bytes,
            "{MISMATCH}"
        );
        // `fs::copy` clones on APFS, Btrfs, XFS and ReFS, so the library and iCloud Drive
        // share one set of disk blocks instead of holding two copies of each song.
        fs::copy(source, &staged)?;
        // Windows only flushes a handle opened for writing.
        fs::OpenOptions::new()
            .write(true)
            .open(&staged)?
            .sync_all()?;
        let (hash, bytes) = sha256_file(&staged, cancel)?;
        ensure!(
            hash == expected.hash && bytes as i64 == expected.bytes,
            "{MISMATCH}"
        );
        fs::rename(&staged, target)?;
        Ok(())
    })();
    if result.is_err() {
        let _ = fs::remove_file(&staged);
    }
    result
}

fn read_manifest(file: &Path, device: &str) -> Result<Manifest> {
    let meta = fs::symlink_metadata(file)?;
    ensure!(
        meta.is_file() && meta.len() <= DOCUMENT_LIMIT,
        "This iCloud library index is invalid or too large."
    );
    let manifest: Manifest = serde_json::from_slice(&fs::read(file)?)
        .context("This iCloud library index is unsupported.")?;
    let names: HashSet<_> = manifest.assets.iter().map(Asset::name).collect();
    ensure!(
        manifest.version == 1
            && manifest.device.eq_ignore_ascii_case(device)
            && manifest.assets.len() <= 100_000
            && manifest.assets.iter().all(Asset::valid)
            && names.len() == manifest.assets.len()
            && manifest.catalogue.len() as u64 <= DOCUMENT_LIMIT,
        "This iCloud library index is unsupported."
    );
    Ok(manifest)
}

/// Asks macOS to fetch a file older iCloud versions replaced with a `.name.icloud` placeholder.
/// Newer ones download as soon as the file is opened.
fn request_download(path: &Path) {
    let placeholder = path
        .file_name()
        .map(|name| path.with_file_name(format!(".{}.icloud", name.to_string_lossy())));
    if cfg!(target_os = "macos") && placeholder.is_some_and(|p| p.exists()) {
        let _ = std::process::Command::new("/usr/bin/brctl")
            .arg("download")
            .arg(path)
            .status();
    }
}

/// Small verified content from the shared folder, or `None` until iCloud Drive delivers it.
pub fn blob(folder: &Path, kind: &str, hash: &str) -> Option<Vec<u8>> {
    if !valid_hash(hash) {
        return None;
    }
    let path = folder.join("Files").join(format!("{kind}-{hash}"));
    if !path.is_file() {
        request_download(&path);
        return None;
    }
    if fs::metadata(&path).ok()?.len() > 20 * 1024 * 1024 {
        return None;
    }
    let bytes = fs::read(&path).ok()?;
    (hex(&Sha256::digest(&bytes)) == hash).then_some(bytes)
}

/// Every device's library copy in the folder, newest first, and how many could not be read yet.
pub fn index(folder: &Path) -> Result<(Vec<Manifest>, usize)> {
    if !folder.is_dir() {
        return Ok((vec![], 0));
    }
    let (mut copies, mut unreadable) = (vec![], 0);
    for entry in fs::read_dir(folder)? {
        let path = entry?.path();
        if let Some(hidden) = path
            .file_name()
            .and_then(|n| n.to_str())
            .and_then(|n| n.strip_prefix('.')?.strip_suffix(".json.icloud"))
            .filter(|n| valid_device(n))
        {
            request_download(&folder.join(format!("{hidden}.json")));
            unreadable += 1;
            continue;
        }
        let Some(stem) = path.file_stem().and_then(|s| s.to_str()) else {
            continue;
        };
        if path.extension().and_then(|e| e.to_str()) != Some("json") || !valid_device(stem) {
            continue;
        }
        match read_manifest(&path, stem) {
            Ok(manifest) => copies.push(manifest),
            Err(_) => unreadable += 1,
        }
    }
    copies.sort_by(|a, b| b.updated.total_cmp(&a.updated));
    Ok((copies, unreadable))
}

pub fn unix_time(manifest: &Manifest) -> f64 {
    manifest.updated + REFERENCE_EPOCH
}

fn transferable(track: &musicos_desktop::models::Track) -> bool {
    track.available
        && Path::new(&track.path).is_file()
        && crate::wifi::mime(Path::new(&track.path)).is_some()
}

/// Songs a transfer copies in their original lossless encoding.
pub fn lossless_songs(library: &crate::library::Library) -> usize {
    library
        .tracks
        .iter()
        .filter(|t| transferable(t) && t.audio_quality.as_ref().is_some_and(|q| q.lossless))
        .count()
}

pub struct Upload<'a> {
    pub library: &'a crate::library::Library,
    pub collections: &'a [crate::collections::Collection],
    pub device: &'a str,
    pub name: &'a str,
    /// The Wi-Fi sync identity, so iPhones match these songs to ones synced over Wi-Fi.
    pub server: Option<&'a str>,
    pub ledger: &'a Ledger,
    /// The shared identity of each song.
    pub uids: &'a HashMap<i64, String>,
    /// Chosen lyrics and custom playlist pictures the ledger refers to.
    pub blobs: &'a BTreeMap<(&'static str, String), Blob>,
}

/// Publishes the available songs, playlists, favorites, cover art and artist
/// portraits. Unchanged libraries leave the index untouched. Also returns how many songs could
/// not be read, for example because they changed while saving; they are published next time.
pub fn upload(
    folder: &Path,
    request: Upload,
    hashes: &mut HashCache,
    cancel: &AtomicBool,
    progress: &dyn Fn(usize, usize),
) -> Result<(Manifest, usize)> {
    let files = folder.join("Files");
    fs::create_dir_all(&files)?;
    let mut published = BTreeMap::<String, Asset>::new();
    let mut publish =
        |path: &Path, kind: &str, published: &mut BTreeMap<String, Asset>| -> Result<String> {
            let mut asset = hashes.hash(path, cancel)?;
            asset.kind = kind.into();
            let name = asset.name();
            if !published.contains_key(&name) {
                let target = files.join(&name);
                if !target.is_file() {
                    copy_verified(path, &target, &asset, cancel)?;
                }
                published.insert(name, asset.clone());
            }
            Ok(asset.hash)
        };
    let albums: HashMap<i64, String> = request
        .library
        .albums
        .iter()
        .flat_map(|a| a.track_ids.iter().map(move |id| (*id, a.id.clone())))
        .collect();
    let tracks: Vec<_> = request
        .library
        .tracks
        .iter()
        .filter(|t| transferable(t))
        .collect();
    let mut lyrics = BTreeMap::new();
    for ((kind, hash), content) in request.blobs {
        let asset = match content {
            Blob::Path(path) => publish(path, kind, &mut published).ok(),
            Blob::Bytes(bytes) => {
                let asset = Asset {
                    kind: (*kind).into(),
                    hash: hash.clone(),
                    bytes: bytes.len() as i64,
                };
                let target = files.join(asset.name());
                if !target.is_file() {
                    let staged = files.join(format!(".musicOS-{}.partial", new_device_id()));
                    fs::write(&staged, bytes)?;
                    fs::rename(&staged, &target)?;
                }
                published.insert(asset.name(), asset);
                Some(hash.clone())
            }
        };
        if let Some(asset) = asset.filter(|_| *kind == "lyrics") {
            lyrics.insert(hash.clone(), asset);
        }
    }
    let mut unread = 0;
    let mut available = HashSet::new();
    let mut rows = vec![];
    for (done, track) in tracks.iter().enumerate() {
        ensure!(
            !cancel.load(Ordering::Relaxed),
            "iCloud transfer cancelled."
        );
        progress(done, tracks.len());
        let path = Path::new(&track.path);
        let audio = match publish(path, "audio", &mut published) {
            Ok(hash) => hash,
            Err(error) => {
                // One song being edited or on a disconnected drive must not stop the others.
                // Anything else, such as a full disk, would fail for every song.
                let changing = !path.is_file() || hashes_changed(&error);
                if cancel.load(Ordering::Relaxed) || !changing {
                    return Err(error);
                }
                unread += 1;
                continue;
            }
        };
        available.insert(track.id);
        let mut row = Map::new();
        row.insert("id".into(), json!(track.id));
        if let Some(server) = request.server {
            row.insert("server_id".into(), json!(server));
        }
        row.insert("title".into(), json!(track.title));
        row.insert("artist".into(), json!(track.artist));
        row.insert("album".into(), json!(track.album));
        if let Some(artist) = track
            .album_artist
            .as_deref()
            .filter(|a| !a.trim().is_empty())
        {
            row.insert("album_artist".into(), json!(artist));
        }
        if let Some(album) = albums.get(&track.id) {
            row.insert("album_id".into(), json!(album));
        }
        row.insert("year".into(), json!(track.year));
        row.insert("genre".into(), json!(track.genre));
        row.insert("disc_number".into(), json!(track.disc_number));
        row.insert("track_number".into(), json!(track.track_number));
        row.insert(
            "duration_ms".into(),
            json!(i64::from(track.duration) * 1000),
        );
        row.insert("mime".into(), json!(crate::wifi::mime(path)));
        row.insert("favorited".into(), json!(track.favorited));
        row.insert("play_count".into(), json!(track.play_count));
        row.insert("sha256".into(), json!(audio));
        if let Some(uid) = request.uids.get(&track.id) {
            row.insert("sync_id".into(), json!(uid));
            if let Some(hash) = request
                .ledger
                .lyrics
                .get(uid)
                .and_then(|entry| entry.v.as_ref())
                .and_then(|chosen| lyrics.get(&chosen.sha256))
            {
                row.insert("lyrics_sha256".into(), json!(hash));
            }
        }
        if let Some(cover) = track.cover_art_path.as_deref().filter(|p| p.is_file()) {
            if let Ok(hash) = publish(cover, "artwork", &mut published) {
                row.insert("artwork_sha256".into(), json!(hash));
            }
        }
        rows.push(Value::Object(row));
    }
    progress(tracks.len(), tracks.len());
    let collections: Vec<Value> = request
        .collections
        .iter()
        .filter_map(|c| {
            let ids: Vec<i64> = c.track_ids.iter().copied().filter(|id| available.contains(id)).collect();
            (!ids.is_empty()).then(|| {
                let mut row = json!({"id": c.id, "name": c.name, "kind": c.kind, "description": c.description, "track_ids": ids,
                    "revision": crate::companion_sync::collection_revision(&c.name, &c.track_ids), "complete": ids.len() == c.track_ids.len()});
                if let Some(choice) = &c.artwork_choice {
                    row["artwork_choice"] = json!(choice);
                }
                if c.artwork_choice.as_deref() == Some("custom") {
                    if let Some(hash) = c.artwork.as_deref().and_then(|path| publish(Path::new(path), "artwork", &mut published).ok()) {
                        row["artwork_sha256"] = json!(hash);
                    }
                }
                row
            })
        })
        .collect();
    let mut portraits = BTreeMap::new();
    for artist in &request.library.artists {
        if let Some(path) = artist
            .portrait
            .as_deref()
            .map(Path::new)
            .filter(|p| p.is_file())
        {
            if let Ok(hash) = publish(path, "artwork", &mut published) {
                portraits.insert(artist.name.clone(), hash);
            }
        }
    }
    let catalogue = serde_json::to_vec(
        &json!({"tracks": rows, "collections": collections, "portraits": portraits, "sync": request.ledger}),
    )?;
    ensure!(
        catalogue.len() as u64 <= DOCUMENT_LIMIT,
        "This library is too large for an iCloud index."
    );
    let remote = folder.join(format!("{}.json", request.device));
    let assets: Vec<Asset> = published.into_values().collect();
    if let Ok(old) = read_manifest(&remote, request.device) {
        if old.catalogue == catalogue && old.assets == assets && old.name == request.name {
            return Ok((old, unread));
        }
    }
    let manifest = Manifest {
        version: 1,
        device: request.device.into(),
        name: request.name.into(),
        updated: now_unix() - REFERENCE_EPOCH,
        songs: rows.len(),
        assets,
        catalogue,
    };
    let bytes = serde_json::to_vec(&manifest)?;
    ensure!(
        bytes.len() as u64 <= DOCUMENT_LIMIT,
        "This library is too large for an iCloud index."
    );
    ensure!(
        !cancel.load(Ordering::Relaxed),
        "iCloud transfer cancelled."
    );
    let staged = folder.join(format!(".musicOS-{}.partial", new_device_id()));
    fs::write(&staged, &bytes)?;
    fs::rename(&staged, &remote).inspect_err(|_| {
        let _ = fs::remove_file(&staged);
    })?;
    Ok((manifest, unread))
}

const CHANGED: &str = "A music file changed while saving. Try again.";
fn hashes_changed(error: &anyhow::Error) -> bool {
    let text = error.to_string();
    text == CHANGED || text == MISMATCH
}

#[derive(Debug, Clone, PartialEq)]
pub struct IncomingTrack {
    pub id: i64,
    pub sha256: String,
    /// The song's shared identity. It stays the same when a device edits the file's tags.
    pub uid: String,
    /// Set when the song was downloaded; songs already here are matched instead.
    pub path: Option<PathBuf>,
    pub title: String,
    pub artist: String,
    pub album: String,
}
#[derive(Debug, Default)]
pub struct Incoming {
    pub tracks: Vec<IncomingTrack>,
    /// Songs in a format this computer cannot store.
    pub skipped: usize,
    /// Songs iCloud Drive has not delivered yet.
    pub waiting: usize,
    /// The device's merged state, when it publishes one.
    pub ledger: Option<Ledger>,
    pub catalogue: Value,
}
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Wanted {
    Download,
    /// Already here.
    Held,
    /// Removed here on purpose, so it stays removed.
    Declined,
}

fn extension(mime: &str) -> Option<&'static str> {
    Some(match mime {
        "audio/flac" => "flac",
        "audio/mpeg" => "mp3",
        "audio/mp4" => "m4a",
        "audio/aac" => "aac",
        "audio/ogg" => "ogg",
        "audio/wav" => "wav",
        _ => return None,
    })
}
fn file_part(value: &str, fallback: &str) -> String {
    let clean: String = value
        .chars()
        .map(|c| {
            if c.is_control() || r#"/\:*?"<>|"#.contains(c) {
                '_'
            } else {
                c
            }
        })
        .collect::<String>()
        .trim()
        .trim_matches('.')
        .chars()
        .take(80)
        .collect();
    if clean.is_empty() {
        fallback.into()
    } else {
        clean
    }
}

/// Downloads and verifies the songs this library does not already hold. `wanted` decides by
/// shared identity and audio hash. A song that has not arrived never holds up the others.
pub fn download(
    folder: &Path,
    device: &str,
    updated: f64,
    destination: &Path,
    wanted: &mut dyn FnMut(&Value, &str, &str) -> Wanted,
    cancel: &AtomicBool,
    progress: &dyn Fn(usize, usize),
) -> Result<Incoming> {
    ensure!(
        valid_device(device),
        "This iCloud library index is invalid."
    );
    let manifest = read_manifest(&folder.join(format!("{device}.json")), device)?;
    ensure!(
        (unix_time(&manifest) - updated).abs() < 0.001,
        "Another device changed the iCloud library during this sync. It will sync again shortly."
    );
    let mut state: Value = serde_json::from_slice(&manifest.catalogue)
        .context("The iCloud library data is invalid.")?;
    let assets: HashMap<String, &Asset> = manifest.assets.iter().map(|a| (a.name(), a)).collect();
    let rows = state["tracks"]
        .as_array()
        .context("The iCloud library index is incomplete.")?;
    ensure!(
        rows.len() == manifest.songs,
        "The iCloud library index is incomplete."
    );
    let root = destination.join(file_part(&manifest.name, "iCloud"));
    let mut incoming = Incoming::default();
    let mut seen = HashSet::new();
    for (done, row) in rows.iter().enumerate() {
        ensure!(
            !cancel.load(Ordering::Relaxed),
            "iCloud transfer cancelled."
        );
        progress(done, rows.len());
        let (Some(id), Some(hash), Some(title)) = (
            row["id"].as_i64(),
            row["sha256"].as_str(),
            row["title"].as_str(),
        ) else {
            incoming.skipped += 1;
            continue;
        };
        let Some(asset) = assets
            .get(&format!("audio-{hash}"))
            .filter(|_| id > 0 && seen.insert(id))
        else {
            incoming.skipped += 1;
            continue;
        };
        let uid = row["sync_id"].as_str().filter(|v| !v.is_empty() && v.len() <= 200).unwrap_or(hash);
        let mut path = None;
        let want = wanted(row, uid, hash);
        if want == Wanted::Declined {
            continue;
        }
        if want == Wanted::Download {
            let Some(ext) = row["mime"].as_str().and_then(extension) else {
                incoming.skipped += 1;
                continue;
            };
            let artist = file_part(
                row["album_artist"]
                    .as_str()
                    .or(row["artist"].as_str())
                    .unwrap_or(""),
                "Unknown Artist",
            );
            let album = file_part(row["album"].as_str().unwrap_or(""), "Unknown Album");
            let target = root.join(artist).join(album).join(format!(
                "{} {}.{ext}",
                file_part(title, "Song"),
                &hash[..8]
            ));
            // The name carries the song's original hash, so an existing file is this song,
            // possibly with tags edited since. Keep it rather than overwriting the edits.
            if !target.exists() {
                let source = folder.join("Files").join(asset.name());
                if !source.is_file() {
                    request_download(&source);
                    incoming.waiting += 1;
                    continue;
                }
                if let Err(error) = copy_verified(&source, &target, asset, cancel) {
                    if cancel.load(Ordering::Relaxed) || !hashes_changed(&error) {
                        return Err(error);
                    }
                    incoming.waiting += 1;
                    continue;
                }
            }
            path = Some(target);
        }
        incoming.tracks.push(IncomingTrack {
            id,
            sha256: hash.into(),
            uid: uid.into(),
            path,
            title: title.into(),
            artist: row["artist"].as_str().unwrap_or("").into(),
            album: row["album"].as_str().unwrap_or("").into(),
        });
    }
    progress(rows.len(), rows.len());
    incoming.ledger = state
        .as_object_mut()
        .and_then(|state| state.remove("sync"))
        .and_then(|ledger| serde_json::from_value(ledger).ok());
    incoming.catalogue = state;
    Ok(incoming)
}

#[derive(Clone, Default, Serialize, Deserialize)]
#[serde(default)]
struct Settings {
    folder: Option<PathBuf>,
    automatic: bool,
    device: String,
    last_saved: Option<f64>,
    /// The newest index from each other device already applied here.
    applied: BTreeMap<String, f64>,
}

#[derive(Clone, Serialize)]
pub struct Copy {
    pub device: String,
    pub name: String,
    pub songs: usize,
    pub updated: f64,
    pub current: bool,
}

#[derive(Clone, Serialize)]
pub struct Status {
    pub phase: String,
    pub automatic: bool,
    pub connected: bool,
    pub detected: bool,
    pub folder: Option<String>,
    pub last_saved: Option<f64>,
    pub copies: Vec<Copy>,
    pub completed: usize,
    pub total: usize,
    /// Songs and files other devices saved that iCloud Drive has not delivered here yet.
    pub waiting: usize,
    pub message: Option<String>,
}

#[derive(Deserialize)]
#[serde(tag = "action", rename_all = "snake_case")]
pub enum Request {
    Status,
    Connect { folder: Option<PathBuf> },
    Automatic { enabled: bool },
    Sync,
    Cancel,
    Disconnect,
}

/// Work the app runs off the main thread once the service accepts it.
pub enum Job {
    /// Applies other devices' changes, then publishes this library.
    Sync,
}

#[derive(Default)]
struct Inner {
    settings: Settings,
    phase: String,
    message: Option<String>,
    copies: Vec<Copy>,
    completed: usize,
    total: usize,
    waiting: usize,
    /// Size and modification time of every index seen at the last sync.
    remote: Vec<(String, u64, u128)>,
    /// Failed syncs in a row, and when the next automatic retry may start.
    failures: u32,
    retry_at: Option<Instant>,
}

/// Lists the device indexes in the folder cheaply, so a change on another device is noticed
/// without reading every index.
fn index_signature(folder: &Path) -> Vec<(String, u64, u128)> {
    let mut out: Vec<_> = fs::read_dir(folder)
        .into_iter()
        .flatten()
        .flatten()
        .filter_map(|entry| {
            let name = entry.file_name().to_string_lossy().into_owned();
            let device = name.strip_suffix(".json")?;
            let meta = entry.metadata().ok()?;
            let modified = meta
                .modified()
                .ok()?
                .duration_since(UNIX_EPOCH)
                .ok()?
                .as_nanos();
            (valid_device(device) && meta.is_file()).then(|| (name, meta.len(), modified))
        })
        .collect();
    out.sort();
    out
}

/// The folder that holds `musicOS Library`. Choosing that folder itself means the same place:
/// adding another one inside it would leave this device syncing with nobody.
fn library_parent(folder: PathBuf) -> PathBuf {
    let mut folder = folder;
    while folder.file_name().is_some_and(|name| name.eq_ignore_ascii_case(LIBRARY_FOLDER)) && folder.pop() {}
    folder
}

#[derive(Clone)]
pub struct Service {
    directory: PathBuf,
    inner: Arc<Mutex<Inner>>,
    pub cancel: Arc<AtomicBool>,
    dirty: Arc<AtomicBool>,
}

impl Service {
    pub fn open(directory: PathBuf) -> Self {
        let mut settings: Settings = fs::read(directory.join("icloud-v1.json"))
            .ok()
            .and_then(|b| serde_json::from_slice(&b).ok())
            .unwrap_or_default();
        if !valid_device(&settings.device) {
            settings.device = new_device_id();
            let _ = musicos_desktop::storage::atomic_write_json(
                &directory.join("icloud-v1.json"),
                &settings,
            );
        }
        if let Some(folder) = settings.folder.clone() {
            let parent = library_parent(folder.clone());
            if parent != folder {
                settings.folder = Some(parent);
                settings.applied.clear();
                let _ = musicos_desktop::storage::atomic_write_json(&directory.join("icloud-v1.json"), &settings);
            }
        }
        Self {
            directory,
            inner: Arc::new(Mutex::new(Inner {
                settings,
                phase: "idle".into(),
                ..Default::default()
            })),
            cancel: Arc::new(AtomicBool::new(false)),
            dirty: Arc::new(AtomicBool::new(true)),
        }
    }
    fn lock(&self) -> std::sync::MutexGuard<'_, Inner> {
        self.inner.lock().unwrap_or_else(|e| e.into_inner())
    }
    fn persist(&self, settings: &Settings) -> Result<()> {
        musicos_desktop::storage::atomic_write_json(
            &self.directory.join("icloud-v1.json"),
            settings,
        )
    }
    pub fn hash_cache_path(&self) -> PathBuf {
        self.directory.join("icloud-hashes-v1.json")
    }
    pub fn state_path(&self) -> PathBuf {
        self.directory.join("icloud-state-v1.json")
    }
    pub fn device(&self) -> String {
        self.lock().settings.device.clone()
    }
    /// The `musicOS Library` folder inside the chosen iCloud Drive folder.
    pub fn library_folder(&self) -> Option<PathBuf> {
        self.lock()
            .settings
            .folder
            .as_ref()
            .map(|f| f.join(LIBRARY_FOLDER))
    }
    pub fn status(&self) -> Status {
        let inner = self.lock();
        let detected = detected_drive();
        let folder = inner.settings.folder.as_ref().map(|f| {
            if detected.as_deref() == Some(f.as_path()) {
                "iCloud Drive".into()
            } else {
                f.file_name()
                    .map(|n| n.to_string_lossy().into_owned())
                    .unwrap_or_else(|| f.display().to_string())
            }
        });
        Status {
            phase: inner.phase.clone(),
            automatic: inner.settings.automatic,
            connected: inner.settings.folder.is_some(),
            detected: detected.is_some(),
            folder,
            last_saved: inner.settings.last_saved,
            copies: inner.copies.clone(),
            completed: inner.completed,
            total: inner.total,
            waiting: inner.waiting,
            message: inner.message.clone(),
        }
    }
    fn busy(inner: &Inner) -> bool {
        inner.phase == "syncing"
    }
    /// Applies a request and returns the background job it starts, if any.
    pub fn handle(&self, request: Request) -> Result<Option<Job>> {
        let mut inner = self.lock();
        let job = match request {
            Request::Status => None,
            Request::Cancel => {
                if Self::busy(&inner) {
                    self.cancel.store(true, Ordering::Relaxed);
                }
                None
            }
            _ if Self::busy(&inner) => None,
            Request::Connect { folder } => {
                let folder = match folder {
                    Some(folder) => folder,
                    None => detected_drive().context("iCloud Drive was not found. Turn it on in iCloud settings, or choose a folder.")?,
                };
                ensure!(folder.is_dir(), "This folder is unavailable.");
                let mut settings = inner.settings.clone();
                settings.folder = Some(library_parent(folder.canonicalize().unwrap_or(folder)));
                settings.automatic = true;
                settings.last_saved = None;
                settings.applied.clear();
                self.persist(&settings)?;
                // Connecting again is how songs removed from this computer are brought back.
                let path = self.state_path();
                let mut state = crate::cloud_library::State::load(&path)?;
                if !state.held.is_empty() {
                    state.held.clear();
                    state.save(&path)?;
                }
                inner.settings = settings;
                inner.waiting = 0;
                inner.copies.clear();
                inner.remote.clear();
                inner.failures = 0;
                inner.retry_at = None;
                inner.message = None;
                Some(Job::Sync)
            }
            Request::Automatic { enabled } => {
                let mut settings = inner.settings.clone();
                settings.automatic = enabled && settings.folder.is_some();
                self.persist(&settings)?;
                inner.settings = settings;
                self.dirty.store(true, Ordering::Relaxed);
                None
            }
            Request::Disconnect => {
                let settings = Settings {
                    device: inner.settings.device.clone(),
                    ..Default::default()
                };
                self.persist(&settings)?;
                *inner = Inner {
                    settings,
                    phase: "idle".into(),
                    ..Default::default()
                };
                None
            }
            _ if inner.settings.folder.is_none() => {
                anyhow::bail!("Choose an iCloud Drive folder first.")
            }
            Request::Sync => Some(Job::Sync),
        };
        if job.is_some() {
            if let Some(folder) = &inner.settings.folder {
                inner.remote = index_signature(&folder.join(LIBRARY_FOLDER));
            }
            self.cancel.store(false, Ordering::Relaxed);
            self.dirty.store(false, Ordering::Relaxed);
            inner.phase = "syncing".into();
            inner.message = None;
            inner.completed = 0;
            inner.total = 0;
        }
        Ok(job)
    }
    pub fn progress(&self, completed: usize, total: usize) {
        let mut inner = self.lock();
        inner.completed = completed;
        inner.total = total;
    }
    /// Lists the other devices whose index changed since it was last applied here, oldest first.
    pub fn found(&self, copies: &[Manifest]) -> Vec<(String, f64)> {
        let mut inner = self.lock();
        let own = inner.settings.device.clone();
        inner.copies = copies
            .iter()
            .map(|m| Copy {
                device: m.device.clone(),
                name: m.name.clone(),
                songs: m.songs,
                updated: unix_time(m),
                current: m.device.eq_ignore_ascii_case(&own),
            })
            .collect();
        let mut pending: Vec<_> = inner
            .copies
            .iter()
            .filter(|c| !c.current)
            .filter(|c| {
                inner
                    .settings
                    .applied
                    .get(&c.device.to_ascii_uppercase())
                    .is_none_or(|seen| (c.updated - seen).abs() >= 0.001)
            })
            .map(|c| (c.device.clone(), c.updated))
            .collect();
        pending.sort_by(|a, b| a.1.total_cmp(&b.1));
        pending
    }
    /// Records that a device's index is now part of this library.
    pub fn applied(&self, device: &str, updated: f64) {
        let mut inner = self.lock();
        let mut settings = inner.settings.clone();
        settings
            .applied
            .insert(device.to_ascii_uppercase(), updated);
        let _ = self.persist(&settings);
        inner.settings = settings;
    }
    pub fn saved(&self, manifest: &Manifest) {
        let mut inner = self.lock();
        let mut settings = inner.settings.clone();
        settings.last_saved = Some(now_unix());
        let _ = self.persist(&settings);
        inner.settings = settings;
        let copy = Copy {
            device: manifest.device.clone(),
            name: manifest.name.clone(),
            songs: manifest.songs,
            updated: unix_time(manifest),
            current: true,
        };
        inner.copies.retain(|c| !c.current);
        inner.copies.insert(0, copy);
        // This device's own save is not a remote change.
        let own = format!("{}.json", manifest.device);
        if let Some(folder) = inner
            .settings
            .folder
            .as_ref()
            .map(|f| f.join(LIBRARY_FOLDER))
        {
            let fresh = index_signature(&folder)
                .into_iter()
                .find(|entry| entry.0 == own);
            inner.remote.retain(|entry| entry.0 != own);
            inner.remote.extend(fresh);
            inner.remote.sort();
        }
    }
    /// Keeps a sync due while files are still on their way. Call before `finish`.
    pub fn waiting(&self, files: usize) {
        self.lock().waiting = files;
    }
    pub fn finish(&self, result: Result<String>) {
        let mut inner = self.lock();
        let cancelled = self.cancel.swap(false, Ordering::Relaxed);
        match result {
            Ok(message) => {
                inner.phase = "idle".into();
                inner.message = (!message.is_empty()).then_some(message);
                if inner.waiting > 0 {
                    // Everything else is in place, so only look again: after one minute, then
                    // two, then every four.
                    self.dirty.store(true, Ordering::Relaxed);
                    let wait = Duration::from_secs(60) * 2u32.pow(inner.failures.min(2));
                    inner.failures += 1;
                    inner.retry_at = Some(Instant::now() + wait);
                } else {
                    inner.failures = 0;
                    inner.retry_at = None;
                }
            }
            Err(_) if cancelled => {
                inner.phase = "idle".into();
                inner.message = Some("iCloud sync stopped.".into());
            }
            Err(error) => {
                inner.phase = "error".into();
                inner.message = Some(format!("{error:#}"));
                // iCloud Drive often delivers an index before its songs: forget what was seen and
                // retry later, backing off from one minute to half an hour.
                inner.remote.clear();
                self.dirty.store(true, Ordering::Relaxed);
                let wait = Duration::from_secs(60) * 2u32.pow(inner.failures.min(5));
                inner.failures += 1;
                inner.retry_at = Some(Instant::now() + wait);
            }
        }
    }
    pub fn mark_dirty(&self) {
        self.dirty.store(true, Ordering::Relaxed);
    }
    /// Whether another device published something new. Cheap enough to check often.
    pub fn remote_changed(&self) -> bool {
        let (folder, known) = {
            let inner = self.lock();
            if !inner.settings.automatic || Self::busy(&inner) {
                return false;
            }
            (inner.settings.folder.clone(), inner.remote.clone())
        };
        folder.is_some_and(|f| index_signature(&f.join(LIBRARY_FOLDER)) != known)
    }
    /// Takes a pending sync once this library or another device's index has changed.
    pub fn automatic_job(&self) -> Option<Job> {
        let inner = self.lock();
        let folder = inner.settings.folder.as_ref()?.join(LIBRARY_FOLDER);
        if !inner.settings.automatic
            || Self::busy(&inner)
            || inner.retry_at.is_some_and(|at| Instant::now() < at)
        {
            return None;
        }
        let remote_changed = index_signature(&folder) != inner.remote;
        if !remote_changed && !self.dirty.load(Ordering::Relaxed) {
            return None;
        }
        drop(inner);
        self.handle(Request::Sync).ok().flatten()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use base64::Engine;
    use musicos_desktop::models::Track;

    fn library(root: &Path) -> crate::library::Library {
        fs::create_dir_all(root).unwrap();
        let song = root.join("song.flac");
        fs::write(&song, b"fLaC fixture audio").unwrap();
        let cover = root.join("cover.jpg");
        fs::write(&cover, b"cover").unwrap();
        crate::library::group(musicos_desktop::models::LibrarySnapshot {
            tracks: vec![Track {
                id: 7,
                path: song.to_string_lossy().into(),
                title: "Glass".into(),
                artist: "Marlo".into(),
                album: "Tides".into(),
                duration: 180,
                favorited: true,
                cover_art_path: Some(cover),
                audio_quality: Some(musicos_desktop::models::AudioQuality {
                    format: "FLAC".into(),
                    lossless: true,
                    ..Default::default()
                }),
                available: true,
                ..Default::default()
            }],
            ..Default::default()
        })
    }

    #[test]
    fn choosing_the_library_folder_itself_joins_it_instead_of_nesting_another() {
        let temp = tempfile::tempdir().unwrap();
        let drive = temp.path().canonicalize().unwrap().join("Drive");
        let inside = drive.join(LIBRARY_FOLDER);
        fs::create_dir_all(inside.join(LIBRARY_FOLDER)).unwrap();
        let profile = temp.path().join("profile");
        fs::create_dir_all(&profile).unwrap();
        let service = Service::open(profile.clone());
        service.handle(Request::Connect { folder: Some(inside.clone()) }).unwrap();
        assert_eq!(service.library_folder().unwrap(), inside);

        // A computer that already nested one goes back to the shared library by itself.
        let old = json!({"folder": inside, "automatic": true, "device": service.device(), "applied": {"A": 1.0}});
        fs::write(profile.join("icloud-v1.json"), old.to_string()).unwrap();
        let service = Service::open(profile.clone());
        assert_eq!(service.library_folder().unwrap(), inside);
        assert!(service.lock().settings.applied.is_empty(), "everything there is looked at afresh");
        let saved: Value = serde_json::from_slice(&fs::read(profile.join("icloud-v1.json")).unwrap()).unwrap();
        assert_eq!(saved["folder"], json!(drive));
    }

    fn holding(known: &HashSet<String>) -> impl FnMut(&Value, &str, &str) -> Wanted + '_ {
        |_, _, hash| if known.contains(hash) { Wanted::Held } else { Wanted::Download }
    }

    #[test]
    fn manifest_matches_the_iphone_format_and_repeat_saves_are_unchanged() {
        let temp = std::env::temp_dir().join(format!("musicos-icloud-{}", new_device_id()));
        let library = library(&temp.join("local"));
        let collections = vec![crate::collections::Collection {
            updated_at: 0,
            last_added_order: None,
            id: "playlist/1".into(),
            name: "Night".into(),
            track_ids: vec![7, 99],
            spark: None,
            kind: "manual".into(),
            description: String::new(),
            artwork: None,
            artwork_choice: None,
            target_count: None,
        }];
        let folder = temp.join("cloud").join(LIBRARY_FOLDER);
        let device = new_device_id();
        let cancel = AtomicBool::new(false);
        let mut hashes = HashCache::default();
        let (ledger, uids, blobs) = (Ledger::default(), HashMap::new(), BTreeMap::new());
        let request = || Upload {
            ledger: &ledger,
            uids: &uids,
            blobs: &blobs,
            library: &library,
            collections: &collections,
            device: &device,
            name: "Studio Mac",
            server: Some("wifi-server"),
        };
        let (first, _) = upload(&folder, request(), &mut hashes, &cancel, &|_, _| {}).unwrap();
        let (again, _) = upload(&folder, request(), &mut hashes, &cancel, &|_, _| {}).unwrap();
        assert_eq!(first.updated, again.updated);
        assert_eq!(first.assets.len(), 2);
        let raw: Value =
            serde_json::from_slice(&fs::read(folder.join(format!("{device}.json"))).unwrap())
                .unwrap();
        assert!(
            raw["catalogue"].is_string()
                && raw["updated"].as_f64().unwrap() < now_unix() - REFERENCE_EPOCH + 1.
        );
        let catalogue: Value = serde_json::from_slice(&first.catalogue).unwrap();
        assert_eq!(catalogue["tracks"][0]["duration_ms"], json!(180_000));
        assert!(
            catalogue["tracks"][0].get("lyrics_sha256").is_none(),
            "missing assets are omitted, never null"
        );
        assert_eq!(catalogue["collections"][0]["track_ids"], json!([7]));
        assert_eq!(catalogue["collections"][0]["complete"], json!(false));
        assert_eq!(index(&folder).unwrap().0.len(), 1);
        assert_eq!(lossless_songs(&library), 1);

        let known = HashSet::new();
        let destination = temp.join("media/iCloud");
        let incoming = download(
            &folder,
            &device,
            unix_time(&first),
            &destination,
            &mut holding(&known),
            &cancel,
            &|_, _| {},
        )
        .unwrap();
        assert_eq!(incoming.tracks.len(), 1);
        let path = incoming.tracks[0].path.clone().unwrap();
        assert_eq!(path.extension().unwrap(), "flac");
        assert_eq!(
            fs::read(&path).unwrap(),
            b"fLaC fixture audio",
            "transfers are bit-for-bit"
        );
        let known: HashSet<_> = incoming.tracks.iter().map(|t| t.sha256.clone()).collect();
        let again = download(
            &folder,
            &device,
            unix_time(&first),
            &destination,
            &mut holding(&known),
            &cancel,
            &|_, _| {},
        )
        .unwrap();
        assert!(
            again.tracks[0].path.is_none(),
            "songs already in the library are matched, not copied again"
        );
        assert_eq!(catalogue["tracks"][0]["server_id"], json!("wifi-server"));
        fs::write(&path, b"fLaC fixture audio with edited tags").unwrap();
        let edited = download(
            &folder,
            &device,
            unix_time(&first),
            &destination,
            &mut holding(&HashSet::new()),
            &cancel,
            &|_, _| {},
        )
        .unwrap();
        assert_eq!(edited.tracks[0].path.as_deref(), Some(path.as_path()));
        assert_eq!(
            fs::read(&path).unwrap(),
            b"fLaC fixture audio with edited tags",
            "a repeat merge keeps local edits"
        );
        assert!(download(
            &folder,
            &device,
            unix_time(&first) + 5.,
            &destination,
            &mut holding(&known),
            &cancel,
            &|_, _| {}
        )
        .is_err());
        let _ = fs::remove_dir_all(temp);
    }

    #[test]
    fn rejects_a_blob_larger_than_its_index_before_copying() {
        let temp = std::env::temp_dir().join(format!("musicos-icloud-{}", new_device_id()));
        fs::create_dir_all(&temp).unwrap();
        let source = temp.join("blob");
        fs::write(&source, vec![0u8; 4096]).unwrap();
        let expected = Asset {
            kind: "audio".into(),
            hash: "0".repeat(64),
            bytes: 16,
        };
        let target = temp.join("out/song.mp3");
        assert!(copy_verified(&source, &target, &expected, &AtomicBool::new(false)).is_err());
        assert!(!target.exists());
        assert_eq!(
            fs::read_dir(temp.join("out")).unwrap().count(),
            0,
            "no partial file is left"
        );
        let _ = fs::remove_dir_all(temp);
    }

    #[test]
    fn reads_an_iphone_copy_and_rejects_a_tampered_blob() {
        let temp = std::env::temp_dir().join(format!("musicos-icloud-{}", new_device_id()));
        let folder = temp.join(LIBRARY_FOLDER);
        fs::create_dir_all(folder.join("Files")).unwrap();
        let audio = b"phone audio".to_vec();
        let hash = hex(&Sha256::digest(&audio));
        fs::write(folder.join(format!("Files/audio-{hash}")), b"other bytes").unwrap();
        let device = "3F2504E0-4F89-41D3-9A0C-0305E82C3301";
        let catalogue = json!({"tracks":[{"id":4000000000000i64,"title":"Rain","artist":"A","album":"B","sha256":hash,"mime":"audio/mpeg","favorited":true}],
            "collections":[{"id":"x","name":"Phone mix","kind":"manual","track_ids":[4000000000000i64]}]});
        let manifest = json!({"version":1,"device":device,"name":"Henry’s iPhone","updated":786_000_000.5,"songs":1,
            "assets":[{"kind":"audio","hash":hash,"bytes":audio.len()}],
            "catalogue":base64::engine::general_purpose::STANDARD.encode(serde_json::to_vec(&catalogue).unwrap())});
        fs::write(
            folder.join(format!("{device}.json")),
            serde_json::to_vec(&manifest).unwrap(),
        )
        .unwrap();
        let (copies, unreadable) = index(&folder).unwrap();
        assert_eq!(unreadable, 0);
        assert_eq!(copies[0].name, "Henry’s iPhone");
        let cancel = AtomicBool::new(false);
        let updated = unix_time(&copies[0]);
        let early = download(
            &folder,
            device,
            updated,
            &temp.join("media"),
            &mut holding(&HashSet::new()),
            &cancel,
            &|_, _| {},
        )
        .unwrap();
        assert_eq!(
            (early.tracks.len(), early.waiting),
            (0, 1),
            "a song that has not arrived intact is waited for, not imported"
        );
        fs::write(folder.join(format!("Files/audio-{hash}")), &audio).unwrap();
        let incoming = download(
            &folder,
            device,
            updated,
            &temp.join("media"),
            &mut holding(&HashSet::new()),
            &cancel,
            &|_, _| {},
        )
        .unwrap();
        assert!(
            incoming.ledger.is_none()
                && incoming.tracks[0]
                    .path
                    .as_ref()
                    .unwrap()
                    .extension()
                    .unwrap()
                    == "mp3"
        );
        let _ = fs::remove_dir_all(temp);
    }

    #[test]
    fn service_syncs_one_job_at_a_time_and_keeps_its_device_identity() {
        let temp = std::env::temp_dir().join(format!("musicos-icloud-{}", new_device_id()));
        let library = temp.join("drive").join(LIBRARY_FOLDER);
        fs::create_dir_all(&library).unwrap();
        let service = Service::open(temp.clone());
        let device = service.device();
        assert!(
            service.handle(Request::Sync).is_err(),
            "syncing needs a folder"
        );
        assert!(matches!(
            service
                .handle(Request::Connect {
                    folder: Some(temp.join("drive"))
                })
                .unwrap(),
            Some(Job::Sync)
        ));
        assert!(
            service.status().automatic,
            "connecting keeps the library in sync"
        );
        assert!(
            service.handle(Request::Sync).unwrap().is_none(),
            "a sync is already running"
        );
        service.finish(Ok(String::new()));
        assert!(
            service.automatic_job().is_none(),
            "nothing changed since the last sync"
        );
        service.mark_dirty();
        assert!(matches!(service.automatic_job(), Some(Job::Sync)));
        service.finish(Ok("Synced".into()));
        assert!(service.automatic_job().is_none());
        let phone = Manifest {
            version: 1,
            device: "3F2504E0-4F89-41D3-9A0C-0305E82C3301".into(),
            name: "Henry’s iPhone".into(),
            updated: 100.,
            songs: 0,
            assets: vec![],
            catalogue: b"{}".to_vec(),
        };
        fs::write(
            library.join(format!("{}.json", phone.device)),
            serde_json::to_vec(&phone).unwrap(),
        )
        .unwrap();
        assert!(
            matches!(service.automatic_job(), Some(Job::Sync)),
            "a change on another device starts a sync"
        );
        let own = Manifest {
            device: device.clone(),
            name: "This Mac".into(),
            ..phone.clone()
        };
        assert_eq!(
            service.found(&[phone.clone(), own.clone()]),
            vec![(phone.device.clone(), unix_time(&phone))],
            "only other devices are applied"
        );
        service.applied(&phone.device, unix_time(&phone));
        assert!(service.found(&[phone.clone(), own]).is_empty());
        let newer = Manifest {
            updated: 200.,
            ..phone.clone()
        };
        assert_eq!(
            Service::open(temp.clone()).found(&[newer.clone()]),
            vec![(newer.device.clone(), unix_time(&newer))],
            "applied indexes are remembered and a newer one is applied again"
        );
        service.finish(Err(anyhow::anyhow!("An iCloud file is still downloading.")));
        assert!(
            service.automatic_job().is_none(),
            "a failed sync waits before retrying"
        );
        service.lock().retry_at = Some(Instant::now());
        assert!(
            matches!(service.automatic_job(), Some(Job::Sync)),
            "a failed sync is retried even though no index changed"
        );
        service.finish(Ok(String::new()));
        assert!(service.automatic_job().is_none());
        assert_eq!(Service::open(temp.clone()).device(), device);
        service.handle(Request::Disconnect).unwrap();
        assert!(!service.status().connected && Service::open(temp.clone()).device() == device);
        let _ = fs::remove_dir_all(temp);
    }
}
