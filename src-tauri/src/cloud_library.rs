//! Reads this device's library for syncing and writes merged changes back to it.
use crate::cloud_ledger::{CoverRef, Deleted, Ledger, LyricsRef, PeerPlaylist, PeerView, PlaylistView, Tags, View};
use crate::icloud::HashCache;
use anyhow::Result;
use musicos_desktop::local::LocalLibraryRepository;
use rusqlite::{params, OptionalExtension};
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use std::{
    collections::{BTreeMap, BTreeSet, HashMap, HashSet},
    path::{Path, PathBuf},
    sync::atomic::AtomicBool,
};

/// What this device remembers between syncs.
#[derive(Clone, Debug, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct State {
    pub ledger: Ledger,
    pub seen: View,
    /// The shared identity of each song here. It outlives tag edits, which change a file's hash.
    pub songs: BTreeMap<String, String>,
    /// Every song this device has held, so one removed here is not downloaded again.
    pub held: BTreeSet<String>,
    pub peers: BTreeMap<String, PeerView>,
}
impl State {
    pub fn load(path: &Path) -> Result<Self> {
        match std::fs::read(path) {
            Ok(bytes) => match serde_json::from_slice(&bytes) {
                Ok(state) => Ok(state),
                Err(_) => {
                    // Starting over only fills gaps, it never removes anything. Keep the old file.
                    let _ = std::fs::rename(path, path.with_extension("damaged.json"));
                    Ok(Self::default())
                }
            },
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => Ok(Self::default()),
            Err(error) => Err(error.into()),
        }
    }
    pub fn save(&self, path: &Path) -> Result<()> {
        musicos_desktop::storage::atomic_write_json(path, self)
    }
}

pub enum Blob {
    Path(PathBuf),
    Bytes(Vec<u8>),
}

#[derive(Default)]
pub struct Local {
    pub view: View,
    pub deleted: Deleted,
    /// Songs by shared identity. Several files can hold the same recording.
    pub ids: HashMap<String, Vec<i64>>,
    pub uids: HashMap<i64, String>,
    /// Current file hashes, for matching songs another device identifies differently.
    pub hashes: HashMap<String, String>,
    pub playlists: HashMap<String, i64>,
    pub blobs: BTreeMap<(&'static str, String), Blob>,
    /// Extra playlists that turned out to be the same as another one here.
    doubles: Vec<i64>,
    paths: HashMap<PathBuf, String>,
    durations: HashMap<i64, i64>,
}

pub fn read(repo: &LocalLibraryRepository, state: &mut State, hashes: &mut HashCache, cancel: &AtomicBool) -> Result<Local> {
    // Opening through the library creates and migrates every table read below.
    let playlists = musicos_init::database::Db::open(&repo.db_path().to_string_lossy())?.get_playlists()?;
    let c = crate::collections::presentation(repo)?;
    let mut local = Local::default();
    let rows = c
        .prepare("SELECT id,COALESCE(stable_id,''),content_hash,path,favorited,duration FROM tracks WHERE deleted_at IS NULL ORDER BY id")?
        .query_map([], |r| {
            Ok((r.get::<_, i64>(0)?, r.get::<_, String>(1)?, r.get::<_, Option<String>>(2)?, r.get::<_, String>(3)?, r.get::<_, bool>(4)?, r.get::<_, i64>(5)?))
        })?
        .collect::<rusqlite::Result<Vec<_>>>()?;
    for (id, stable, content, path, favorited, duration) in rows {
        let path = PathBuf::from(path);
        let content = content.filter(|h| h.len() == 64);
        let uid = match state.songs.get(&stable) {
            Some(uid) => uid.clone(),
            None => match content.clone().or_else(|| hashes.hash_of(&path, cancel)) {
                Some(hash) => {
                    state.songs.insert(stable.clone(), hash.clone());
                    hash
                }
                // Nothing identifies this song elsewhere yet. A local name keeps its place in playlists.
                None => format!("track/{stable}"),
            },
        };
        let uid = state.ledger.resolve(&uid);
        for hash in content.into_iter().chain(hashes.known(&path)) {
            local.hashes.entry(hash).or_insert_with(|| uid.clone());
        }
        *local.view.favorites.entry(uid.clone()).or_insert(false) |= favorited;
        local.ids.entry(uid.clone()).or_default().push(id);
        local.paths.insert(path, stable);
        local.durations.insert(id, duration);
        local.uids.insert(id, uid);
    }
    let edits = c
        .prepare("SELECT track_id,title,artist,album,album_artist,genre,track_number,disc_number,year,updated_at FROM track_metadata_overrides WHERE origin='user' ORDER BY track_id DESC")?
        .query_map([], |r| {
            Ok((
                r.get::<_, i64>(0)?,
                Tags { title: r.get(1)?, artist: r.get(2)?, album: r.get(3)?, album_artist: r.get(4)?, genre: r.get(5)?, track_number: r.get(6)?, disc_number: r.get(7)?, year: r.get(8)? },
                r.get::<_, i64>(9)?,
            ))
        })?
        .collect::<rusqlite::Result<Vec<_>>>()?;
    for (id, tags, at) in edits {
        if let Some(uid) = local.uids.get(&id).filter(|_| tags != Tags::default()) {
            local.view.tags.insert(uid.clone(), (tags, at.saturating_mul(1000)));
        }
    }
    for (id, doc, source) in crate::lyrics::chosen(repo.db_path())? {
        let Some(uid) = local.uids.get(&id) else { continue };
        let bytes = serde_json::to_vec(&doc)?;
        let sha256 = format!("{:x}", Sha256::digest(&bytes));
        local.blobs.insert(("lyrics", sha256.clone()), Blob::Bytes(bytes));
        local.view.lyrics.insert(uid.clone(), LyricsRef { sha256, source });
    }
    for playlist in playlists {
        let stable: String = c.query_row("SELECT COALESCE(stable_id,'') FROM playlists WHERE id=?", [playlist.id], |r| r.get(0))?;
        let uid = state.ledger.resolve(&stable);
        if local.playlists.contains_key(&uid) {
            local.doubles.push(playlist.id);
            continue;
        }
        let (description, artwork) = c
            .query_row("SELECT description,artwork FROM desktop_playlist_details_v1 WHERE playlist_id=?", [playlist.id], |r| {
                Ok((r.get::<_, String>(0)?, r.get::<_, Option<String>>(1)?))
            })
            .optional()?
            .unwrap_or_default();
        let choice: Option<String> = c
            .query_row("SELECT choice FROM desktop_collection_art_v1 WHERE collection_id=?", [format!("playlist/{}", playlist.id)], |r| r.get(0))
            .optional()?;
        let art = artwork
            .filter(|_| choice.as_deref() == Some("custom"))
            .map(PathBuf::from)
            .and_then(|path| hashes.hash_of(&path, cancel).map(|hash| (hash, path)));
        let mut seen = HashSet::new();
        let songs = c
            .prepare_cached(
                "SELECT t.id FROM playlist_tracks pt JOIN tracks t ON t.id=pt.track_id WHERE pt.playlist_id=? AND t.deleted_at IS NULL
                 ORDER BY pt.position, CASE WHEN t.track_number > 0 THEN 0 ELSE 1 END, t.track_number, t.title COLLATE NOCASE",
            )?
            .query_map([playlist.id], |r| r.get::<_, i64>(0))?
            .collect::<rusqlite::Result<Vec<_>>>()?
            .into_iter()
            .filter_map(|id| local.uids.get(&id).cloned())
            .filter(|uid| seen.insert(uid.clone()))
            .collect();
        let cover = CoverRef { choice, sha256: art.as_ref().map(|(hash, _)| hash.clone()) };
        if let Some((hash, path)) = art {
            local.blobs.insert(("artwork", hash), Blob::Path(path));
        }
        local.playlists.insert(uid.clone(), playlist.id);
        local.view.playlists.insert(uid, PlaylistView { name: playlist.name, description, cover, songs });
    }
    local.deleted.playlists = c
        .prepare("SELECT stable_id FROM playlist_tombstones")?
        .query_map([], |r| r.get::<_, String>(0))?
        .collect::<rusqlite::Result<Vec<_>>>()?
        .iter()
        .map(|id| state.ledger.resolve(id))
        .collect();
    for spark in crate::collections::read_sparks(repo.db_path())? {
        local.view.smart.insert(state.ledger.resolve(&spark.id), serde_json::to_string(&spark.definition)?);
    }
    // The file is only written after an edit, so a missing one is a new or reset library.
    if crate::collections::spark_path(repo.db_path()).exists() {
        local.deleted.smart = state.seen.smart.keys().filter(|id| !local.view.smart.contains_key(*id)).cloned().collect();
    }
    if local.ids.is_empty() {
        // An empty library is a fresh start: download everything again.
        state.held.clear();
    }
    state.held.extend(local.ids.keys().cloned());
    Ok(local)
}

impl Local {
    /// The local identity of a song another device published, linking the two when they differ.
    pub fn find(&self, ledger: &mut Ledger, uid: &str, sha256: &str) -> Option<String> {
        let resolved = ledger.resolve(uid);
        if self.ids.contains_key(&resolved) {
            return Some(resolved);
        }
        let own = self.hashes.get(sha256)?.clone();
        ledger.link(&own, uid);
        Some(own)
    }
    /// The song a phone received from this computer over Wi-Fi. Its file may predate a tag edit.
    fn sent(&self, server: Option<&str>, row: &serde_json::Value) -> Option<String> {
        let id = row["id"].as_i64()?;
        let same = row["server_id"].as_str().filter(|v| !v.is_empty()) == Some(server?)
            && (row["duration_ms"].as_i64()? - self.durations.get(&id)? * 1000).abs() <= 1500;
        self.uids.get(&id).filter(|_| same).cloned()
    }
    /// Gives newly downloaded songs the identity they have on the other devices.
    pub fn name(&self, state: &mut State, downloaded: &[(PathBuf, String)]) {
        let by_path: HashMap<_, _> = self.paths.iter().map(|(path, stable)| (path.canonicalize().unwrap_or_else(|_| path.clone()), stable)).collect();
        for (path, uid) in downloaded {
            if let Some(stable) = path.canonicalize().ok().and_then(|p| by_path.get(&p)) {
                state.songs.insert((*stable).clone(), uid.clone());
            }
        }
    }
}

/// The shared folder and what identifies this computer in it.
pub struct Shared<'a> {
    pub folder: &'a Path,
    pub downloads: &'a Path,
    /// This computer's Wi-Fi sync identity.
    pub server: Option<&'a str>,
    pub now_ms: i64,
}
#[derive(Default)]
pub struct Pulled {
    pub added: usize,
    pub skipped: usize,
    pub waiting: usize,
    pub applied: Applied,
    /// Indexes that are now completely part of this library.
    pub finished: Vec<(String, f64)>,
}

/// Brings other devices' changes into this library. Songs come first because they can take long;
/// the library is then read and written in one short step, so edits made meanwhile are kept.
pub fn pull(
    repo: &LocalLibraryRepository,
    shared: &Shared,
    pending: &[(String, f64)],
    state: &mut State,
    hashes: &mut HashCache,
    cancel: &AtomicBool,
    progress: &dyn Fn(usize, usize),
) -> Result<(Pulled, Local)> {
    use crate::icloud::Wanted;
    let mut out = Pulled::default();
    let mut local = read(repo, state, hashes, cancel)?;
    let mut incoming = vec![];
    let mut downloaded = BTreeMap::<PathBuf, String>::new();
    let mut fetched = HashSet::<String>::new();
    for (device, updated) in pending {
        let (ledger, held) = (&mut state.ledger, &state.held);
        let one = crate::icloud::download(
            shared.folder,
            device,
            *updated,
            shared.downloads,
            &mut |row, uid, hash| {
                if fetched.contains(uid) || fetched.contains(hash) || local.sent(shared.server, row).is_some() || local.find(ledger, uid, hash).is_some() {
                    Wanted::Held
                } else if [uid, hash, &ledger.resolve(uid)].into_iter().any(|id| held.contains(id)) {
                    Wanted::Declined
                } else {
                    Wanted::Download
                }
            },
            cancel,
            progress,
        )?;
        for track in &one.tracks {
            if let Some(path) = &track.path {
                downloaded.insert(path.clone(), track.uid.clone());
                fetched.extend([track.uid.clone(), track.sha256.clone()]);
            }
        }
        out.skipped += one.skipped;
        out.waiting += one.waiting;
        if one.waiting == 0 {
            out.finished.push((device.clone(), *updated));
        }
        incoming.push((device, *updated, one));
    }
    if !downloaded.is_empty() {
        let paths: Vec<PathBuf> = downloaded.keys().cloned().collect();
        let db = musicos_init::database::Db::open(&repo.db_path().to_string_lossy())?;
        let (_, ids) = musicos_init::media::index_library_paths_with_progress(&db, &paths, cancel, |_| {})?;
        anyhow::ensure!(!cancel.load(std::sync::atomic::Ordering::Relaxed), "iCloud transfer cancelled.");
        out.added = ids.len();
        // A file without tags is titled after its file name, which here ends in part of its hash.
        let c = crate::collections::presentation(repo)?;
        for track in incoming.iter().flat_map(|(_, _, one)| &one.tracks) {
            let Some(path) = track.path.as_ref().and_then(|p| p.canonicalize().ok()) else { continue };
            c.execute(
                "UPDATE tracks SET title=?1,artist=COALESCE(NULLIF(?2,''),artist),album=COALESCE(NULLIF(?3,''),album),revision=revision+1 WHERE path=?4 AND title LIKE '%'||?5",
                params![track.title, track.artist, track.album, path.to_string_lossy(), &track.sha256[..8]],
            )?;
        }
        let downloaded: Vec<_> = downloaded.into_iter().collect();
        read(repo, state, hashes, cancel)?.name(state, &downloaded);
    }
    state.ledger.canonical();
    state.seen = std::mem::take(&mut state.seen).canonical(&state.ledger);
    local = read(repo, state, hashes, cancel)?;
    state.ledger.observe(&state.seen, &local.view, &local.deleted, shared.now_ms);
    for (device, updated, one) in incoming {
        let key = device.to_ascii_uppercase();
        if let Some(ledger) = &one.ledger {
            state.ledger.merge(ledger);
            state.peers.remove(&key);
            continue;
        }
        let rows: HashMap<i64, &serde_json::Value> =
            one.catalogue["tracks"].as_array().into_iter().flatten().filter_map(|row| Some((row["id"].as_i64()?, row))).collect();
        let uids = one
            .tracks
            .iter()
            .filter_map(|t| {
                let uid = rows.get(&t.id).and_then(|row| local.sent(shared.server, row)).or_else(|| local.find(&mut state.ledger, &t.uid, &t.sha256))?;
                Some((t.id, state.ledger.resolve(&uid)))
            })
            .collect();
        state.ledger.canonical();
        let after = peer_view(&one.catalogue, &uids);
        let before = state.peers.get(&key).cloned().map(|view| view.canonical(&state.ledger));
        let changes = crate::cloud_ledger::peer_changes(&state.ledger, &key, before.as_ref(), &after, (updated * 1000.) as i64);
        state.ledger.merge(&changes);
        state.peers.insert(key, after);
    }
    out.applied = apply(repo, state, local, &|kind, hash| crate::icloud::blob(shared.folder, kind, hash))?;
    out.waiting += out.applied.waiting;
    // Read once more for publishing: identities may have been joined, and pictures adopted.
    let local = read(repo, state, hashes, cancel)?;
    Ok((out, local))
}

/// The favorites and playlists in an index without a ledger, as published by iPhones.
pub fn peer_view(catalogue: &serde_json::Value, uids: &HashMap<i64, String>) -> PeerView {
    let mut view = PeerView::default();
    for row in catalogue["tracks"].as_array().into_iter().flatten() {
        if let Some(uid) = row["id"].as_i64().and_then(|id| uids.get(&id)) {
            *view.favorites.entry(uid.clone()).or_insert(false) |= row["favorited"].as_bool().unwrap_or(false);
        }
    }
    for row in catalogue["collections"].as_array().into_iter().flatten() {
        let (Some(id), Some(name), Some(ids)) = (row["id"].as_str(), row["name"].as_str().map(str::trim), row["track_ids"].as_array()) else { continue };
        if name.is_empty() || name.chars().count() > 120 || row["kind"].as_str().is_some_and(|k| k != "manual") {
            continue;
        }
        let mut seen = HashSet::new();
        let songs: Vec<String> =
            ids.iter().filter_map(|id| uids.get(&id.as_i64()?).cloned()).filter(|uid| seen.insert(uid.clone())).collect();
        if !songs.is_empty() {
            view.playlists.insert(id.into(), PeerPlaylist { name: name.into(), songs });
        }
    }
    view
}

#[derive(Debug, Default, Clone, Copy, PartialEq, Eq)]
pub struct Applied {
    pub favorites: usize,
    pub playlists: usize,
    pub edits: usize,
    pub lyrics: usize,
    /// Pictures and lyrics another device published that iCloud Drive has not delivered yet.
    pub waiting: usize,
}
impl Applied {
    pub fn changed(&self) -> bool {
        self.favorites + self.playlists + self.edits + self.lyrics > 0
    }
}

/// Makes the library match the merged ledger, and records the result as the state this device has
/// seen. `fetch` returns verified bytes from the shared folder, or `None` while they are missing.
pub fn apply(repo: &LocalLibraryRepository, state: &mut State, local: Local, fetch: &dyn Fn(&str, &str) -> Option<Vec<u8>>) -> Result<Applied> {
    let mut done = Applied::default();
    let ledger = &state.ledger;
    let Local { view, ids: old_ids, uids, playlists: old_playlists, mut doubles, blobs, .. } = local;
    let mut seen = view.canonical(ledger);
    let mut ids = HashMap::<String, Vec<i64>>::new();
    for (uid, mut songs) in old_ids {
        ids.entry(ledger.resolve(&uid)).or_default().append(&mut songs);
    }
    ids.values_mut().for_each(|v| v.sort_unstable());
    let mut playlists = HashMap::<String, i64>::new();
    let mut existing: Vec<_> = old_playlists.into_iter().collect();
    existing.sort();
    for (uid, id) in existing {
        let uid = ledger.resolve(&uid);
        if playlists.contains_key(&uid) {
            doubles.push(id);
        } else {
            playlists.insert(uid, id);
        }
    }

    // Lyrics and song details keep their own undo history, so they go through it.
    for (uid, entry) in &ledger.lyrics {
        let Some(tracks) = ids.get(uid) else { continue };
        if seen.lyrics.get(uid) == entry.v.as_ref() {
            continue;
        }
        let document = match &entry.v {
            None => None,
            Some(lyrics) => {
                let Some(document) = fetch("lyrics", &lyrics.sha256)
                    .and_then(|bytes| serde_json::from_slice(&bytes).ok())
                    .filter(|doc| crate::lyrics::validate(doc).is_ok())
                else {
                    done.waiting += 1;
                    continue;
                };
                Some((document, lyrics.source.as_str()))
            }
        };
        for id in tracks {
            crate::lyrics::adopt(repo.db_path(), *id, document.clone())?;
        }
        match &entry.v {
            Some(lyrics) => seen.lyrics.insert(uid.clone(), lyrics.clone()),
            None => seen.lyrics.remove(uid),
        };
        done.lyrics += 1;
    }
    let empty = Tags::default();
    let mut updates = vec![];
    let mut cleared = vec![];
    for (uid, entry) in &ledger.tags {
        let Some(tracks) = ids.get(uid) else { continue };
        if seen.tags.get(uid).map_or(&empty, |(tags, _)| tags) == &entry.v {
            continue;
        }
        let tags = &entry.v;
        for id in tracks {
            if *tags != empty {
                updates.push((*id, musicos_init::database::MetadataUpdate {
                    title: tags.title.clone(),
                    artist: tags.artist.clone(),
                    album: tags.album.clone(),
                    album_artist: tags.album_artist.clone(),
                    genre: tags.genre.clone(),
                    track_number: tags.track_number,
                    disc_number: tags.disc_number,
                    year: tags.year,
                    artwork_path: None,
                }));
            }
            cleared.push((*id, tags.clone()));
        }
        if *tags == empty {
            seen.tags.remove(uid);
        } else {
            seen.tags.insert(uid.clone(), (tags.clone(), entry.at));
        }
        done.edits += 1;
    }
    if !updates.is_empty() {
        musicos_init::database::Db::open(&repo.db_path().to_string_lossy())?.update_metadata_batch(&updates, &[])?;
    }

    // Pictures are written before the database refers to them.
    let mut covers = HashMap::<String, Option<PathBuf>>::new();
    let folder = repo.db_path().parent().unwrap_or(Path::new(".")).join("playlist-artwork");
    for (uid, record) in ledger.playlists.iter().filter(|(_, r)| r.live()) {
        if seen.playlists.get(uid).is_some_and(|p| p.cover == record.cover.v) {
            continue;
        }
        let Some(hash) = &record.cover.v.sha256 else {
            // A custom picture that was missing on its own device has nothing to show here.
            if record.cover.v.choice.as_deref().is_some_and(|c| c != "custom" && crate::collections::validate_cover(c).is_ok()) {
                covers.insert(uid.clone(), None);
            }
            continue;
        };
        let path = folder.join(format!("{hash}.png"));
        if !path.is_file() {
            let bytes = match blobs.get(&("artwork", hash.clone())) {
                Some(Blob::Path(path)) => std::fs::read(path).ok(),
                _ => fetch("artwork", hash),
            };
            let Some(bytes) = bytes.filter(|b| b.len() <= 20 * 1024 * 1024 && image::guess_format(b).is_ok()) else {
                done.waiting += 1;
                continue;
            };
            std::fs::create_dir_all(&folder)?;
            let staged = folder.join(format!(".{}.pending", crate::icloud::new_device_id()));
            std::fs::write(&staged, bytes)?;
            std::fs::rename(&staged, &path)?;
        }
        covers.insert(uid.clone(), Some(path));
    }

    let mut c = crate::collections::presentation(repo)?;
    let tx = c.transaction_with_behavior(rusqlite::TransactionBehavior::Immediate)?;
    for (id, tags) in cleared {
        tx.execute(
            "UPDATE track_metadata_overrides SET title=?,artist=?,album=?,album_artist=?,genre=?,track_number=?,disc_number=?,year=? WHERE track_id=? AND origin='user'",
            params![tags.title, tags.artist, tags.album, tags.album_artist, tags.genre, tags.track_number, tags.disc_number, tags.year, id],
        )?;
        if tags == empty {
            tx.execute("DELETE FROM track_metadata_overrides WHERE track_id=? AND origin='user' AND artwork_path IS NULL", [id])?;
        }
        tx.execute("UPDATE tracks SET revision=revision+1 WHERE id=?", [id])?;
    }
    for (uid, tracks) in &ids {
        let value = ledger.favorites.get(uid).is_some_and(|f| f.v);
        if seen.favorites.get(uid) == Some(&value) {
            continue;
        }
        for id in tracks {
            tx.execute("UPDATE tracks SET favorited=?,revision=revision+1 WHERE id=?", params![value, id])?;
        }
        seen.favorites.insert(uid.clone(), value);
        done.favorites += 1;
    }
    let remove = |id: i64| -> Result<()> {
        tx.execute("DELETE FROM desktop_collection_art_v1 WHERE collection_id=?", [format!("playlist/{id}")])?;
        tx.execute("DELETE FROM pins WHERE pin_type='playlist' AND target_id=?", [id])?;
        tx.execute("DELETE FROM playlists WHERE id=?", [id])?;
        Ok(())
    };
    for id in doubles {
        remove(id)?;
    }
    let mut writes = vec![];
    for (uid, record) in &ledger.playlists {
        let current = playlists.get(uid).copied();
        if !record.live() {
            if let Some(id) = current {
                remove(id)?;
                seen.playlists.remove(uid);
                done.playlists += 1;
            }
            continue;
        }
        let songs: Vec<String> = record.order().into_iter().filter(|s| ids.contains_key(s)).collect();
        // A playlist none of whose songs are here yet appears once they arrive.
        if current.is_none() && songs.is_empty() && !record.songs.is_empty() {
            continue;
        }
        let before = seen.playlists.get(uid).cloned().unwrap_or_default();
        let after = PlaylistView {
            name: record.name.v.clone(),
            description: record.description.v.clone(),
            cover: if covers.contains_key(uid) { record.cover.v.clone() } else { before.cover.clone() },
            songs,
        };
        let name = after.name.trim();
        if name.is_empty() || name.chars().count() > 120 || (current.is_some() && before == after) {
            continue;
        }
        if let Some(id) = current.filter(|_| before.name != after.name) {
            // Names are unique, so step aside first: two playlists may have swapped names.
            tx.execute("UPDATE playlists SET name=? WHERE id=?", params![format!("\u{1}{uid}"), id])?;
        }
        writes.push((uid, current, before, after));
    }
    for (uid, current, before, after) in writes {
        let id = match current {
            Some(id) => {
                tx.execute("UPDATE playlists SET name=?,revision=revision+1,updated_at=unixepoch() WHERE id=?", params![after.name, id])?;
                id
            }
            None => {
                tx.execute("INSERT INTO playlists(name,stable_id,revision,updated_at) VALUES(?,?,1,unixepoch())", params![after.name, uid])?;
                tx.last_insert_rowid()
            }
        };
        if before.songs != after.songs {
            // Keep the copy already in the playlist when several files hold the same song.
            let old: HashMap<String, i64> = tx
                .prepare("SELECT track_id FROM playlist_tracks WHERE playlist_id=?")?
                .query_map([id], |r| r.get::<_, i64>(0))?
                .collect::<rusqlite::Result<Vec<_>>>()?
                .into_iter()
                .filter_map(|id| uids.get(&id).map(|uid| (ledger.resolve(uid), id)))
                .collect();
            tx.execute("DELETE FROM playlist_tracks WHERE playlist_id=?", [id])?;
            for (position, song) in after.songs.iter().enumerate() {
                tx.execute(
                    "INSERT OR IGNORE INTO playlist_tracks(playlist_id,track_id,position) VALUES(?,?,?)",
                    params![id, old.get(song).copied().unwrap_or(ids[song][0]), position as i64],
                )?;
            }
        }
        if before.description != after.description {
            tx.execute(
                "INSERT INTO desktop_playlist_details_v1(playlist_id,description) VALUES(?,?) ON CONFLICT(playlist_id) DO UPDATE SET description=excluded.description",
                params![id, after.description],
            )?;
        }
        if let Some(art) = covers.get(uid) {
            if let Some(path) = art {
                tx.execute(
                    "INSERT INTO desktop_playlist_details_v1(playlist_id,artwork) VALUES(?,?) ON CONFLICT(playlist_id) DO UPDATE SET artwork=excluded.artwork",
                    params![id, path.to_string_lossy()],
                )?;
            }
            if let Some(choice) = &after.cover.choice {
                tx.execute(
                    "INSERT INTO desktop_collection_art_v1 VALUES(?,?) ON CONFLICT(collection_id) DO UPDATE SET choice=excluded.choice",
                    params![format!("playlist/{id}"), choice],
                )?;
            }
        }
        tx.execute(
            "INSERT INTO desktop_collection_modified_v1 VALUES(?,unixepoch()) ON CONFLICT(id) DO UPDATE SET updated_at=excluded.updated_at",
            [format!("playlist/{id}")],
        )?;
        seen.playlists.insert(uid.clone(), after);
        done.playlists += 1;
    }
    tx.commit()?;

    let wanted: BTreeMap<_, _> = ledger.smart.iter().filter_map(|(id, rules)| Some((id.clone(), rules.v.clone()?))).collect();
    if wanted != seen.smart {
        let before = crate::collections::read_sparks(repo.db_path())?;
        let mut order: Vec<String> = before.iter().map(|s| ledger.resolve(&s.id)).filter(|id| wanted.contains_key(id)).collect();
        order.extend(wanted.keys().filter(|id| !seen.smart.contains_key(*id)).cloned());
        let mut once = HashSet::new();
        order.retain(|id| once.insert(id.clone()));
        let mut kept = BTreeMap::new();
        let mut sparks = vec![];
        for id in order {
            // Rules from a newer version stay in the ledger until this one understands them.
            if let Ok(definition) = serde_json::from_str(&wanted[&id]) {
                kept.insert(id.clone(), wanted[&id].clone());
                sparks.push(crate::collections::Spark { id, definition });
            }
        }
        if kept != seen.smart {
            musicos_desktop::storage::atomic_write_json(&crate::collections::spark_path(repo.db_path()), &sparks)?;
            seen.smart = kept;
            done.playlists += 1;
        }
    }
    state.seen = seen;
    Ok(done)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::collections::{change, list, Request};
    use crate::icloud::{index, upload, Upload};
    use musicos_desktop::local::LibraryRepository;

    /// A computer with a real library database, syncing through a shared folder.
    struct Computer {
        repo: LocalLibraryRepository,
        state: State,
        hashes: HashCache,
        device: String,
        applied: BTreeMap<String, f64>,
        clock: i64,
        _dir: tempfile::TempDir,
    }
    fn wav(seed: u8) -> Vec<u8> {
        let samples = 8000u32;
        let mut out = b"RIFF".to_vec();
        out.extend((36 + samples).to_le_bytes());
        out.extend(b"WAVEfmt ");
        out.extend(16u32.to_le_bytes());
        out.extend(1u16.to_le_bytes());
        out.extend(1u16.to_le_bytes());
        out.extend(8000u32.to_le_bytes());
        out.extend(8000u32.to_le_bytes());
        out.extend(1u16.to_le_bytes());
        out.extend(8u16.to_le_bytes());
        out.extend(b"data");
        out.extend(samples.to_le_bytes());
        out.extend(std::iter::repeat_n(seed, samples as usize));
        out
    }
    impl Computer {
        fn new() -> Self {
            let dir = tempfile::tempdir().unwrap();
            let repo = LocalLibraryRepository::new(dir.path().join("library.sqlite"), dir.path().join("media"));
            repo.ensure_ready().unwrap();
            Self { repo, state: State::default(), hashes: HashCache::default(), device: crate::icloud::new_device_id(), applied: BTreeMap::new(), clock: 0, _dir: dir }
        }
        fn add(&self, name: &str, seed: u8) -> i64 {
            let path = self.repo.media_dir().join(format!("{name}.wav"));
            std::fs::write(&path, wav(seed)).unwrap();
            let db = musicos_init::database::Db::open(self.repo.db_path().to_str().unwrap()).unwrap();
            musicos_init::media::index_library_paths_with_progress(&db, &[path], &AtomicBool::new(false), |_| {}).unwrap().1[0]
        }
        fn sync(&mut self, folder: &Path, now: i64) -> Pulled {
            self.clock = now;
            let cancel = AtomicBool::new(false);
            let (copies, _) = index(folder).unwrap();
            let pending: Vec<_> = copies
                .iter()
                .filter(|m| m.device != self.device)
                .map(|m| (m.device.clone(), crate::icloud::unix_time(m)))
                .filter(|(d, at)| self.applied.get(d) != Some(at))
                .collect();
            let downloads = self.repo.media_dir().join("iCloud");
            let shared = Shared { folder, downloads: &downloads, server: Some("wifi"), now_ms: now };
            let (pulled, local) = pull(&self.repo, &shared, &pending, &mut self.state, &mut self.hashes, &cancel, &|_, _| {}).unwrap();
            self.applied.extend(pulled.finished.iter().cloned());
            let library = crate::library::group(self.repo.snapshot(&Default::default()).unwrap());
            let collections = list(&self.repo).unwrap();
            let request = Upload {
                library: &library, collections: &collections, device: &self.device, name: "Computer", server: None,
                ledger: &self.state.ledger, uids: &local.uids, blobs: &local.blobs,
            };
            upload(folder, request, &mut self.hashes, &cancel, &|_, _| {}).unwrap();
            pulled
        }
        fn edit(&self, request: Request) {
            change(&self.repo, request).unwrap();
        }
        fn playlist(&self, name: &str) -> Option<crate::collections::Collection> {
            list(&self.repo).unwrap().into_iter().find(|c| c.name == name)
        }
        fn titles(&self, name: &str) -> Vec<String> {
            let tracks = self.tracks();
            self.playlist(name).unwrap().track_ids.iter().map(|id| tracks.iter().find(|t| t.id == *id).unwrap().title.clone()).collect()
        }
        fn tracks(&self) -> Vec<musicos_desktop::models::Track> {
            self.repo.snapshot(&Default::default()).unwrap().tracks
        }
        fn track(&self, title: &str) -> musicos_desktop::models::Track {
            self.tracks().into_iter().find(|t| t.title == title).unwrap()
        }
    }
    fn request(action: &str, id: &str) -> Request {
        Request { action: action.into(), id: Some(id.into()), ..Default::default() }
    }

    #[test]
    fn two_computers_share_every_kind_of_change_both_ways() {
        let cloud = tempfile::tempdir().unwrap();
        let folder = cloud.path();
        let (mut a, mut b) = (Computer::new(), Computer::new());
        let ids = [a.add("One", 1), a.add("Two", 2), a.add("Three", 3)];
        a.repo.toggle_favorite(ids[0]).unwrap();
        a.edit(Request { action: "create".into(), name: Some("Night".into()), track_ids: Some(ids.to_vec()), ..Default::default() });
        let definition = musicos_desktop::local::smart_playlists::default_smart_playlists().remove(0);
        a.edit(Request { action: "create_spark".into(), definition: Some(definition), ..Default::default() });
        a.sync(folder, 1_000);
        let pulled = b.sync(folder, 2_000);
        assert_eq!((pulled.added, pulled.waiting), (3, 0));
        assert_eq!(b.titles("Night"), a.titles("Night"));
        assert!(b.track("One").favorited);
        assert_eq!(list(&b.repo).unwrap().iter().filter(|c| c.spark.is_some()).count(), 1);

        // Everything the old sync ignored: unfavorite, remove, reorder, rename, describe, art,
        // details and lyrics.
        let night = b.playlist("Night").unwrap();
        b.repo.toggle_favorite(b.track("One").id).unwrap();
        b.edit(Request { track_ids: Some(vec![b.track("Two").id]), ..request("remove", &night.id) });
        b.edit(Request { track_ids: Some(vec![b.track("Three").id, b.track("One").id]), ..request("reorder", &night.id) });
        b.edit(Request { name: Some("Late".into()), ..request("rename", &night.id) });
        b.edit(Request { description: Some("After dark".into()), ..request("describe", &night.id) });
        let art = b.repo.media_dir().join("art.png");
        image::RgbImage::from_pixel(8, 8, image::Rgb([200, 40, 90])).save(&art).unwrap();
        crate::collections::file_action(&b.repo, "artwork", Some(&night.id), &art).unwrap();
        let db = musicos_init::database::Db::open(b.repo.db_path().to_str().unwrap()).unwrap();
        db.update_track_metadata_override(&[b.track("Two").id], &musicos_init::database::MetadataUpdate { title: Some("Zwei".into()), year: Some(1999), ..Default::default() }).unwrap();
        let mut words = crate::lyrics::Document::default();
        words.plain = "Hello there".into();
        crate::lyrics::adopt(b.repo.db_path(), b.track("Three").id, Some((words, r#"{"kind":"edited","label":"Your lyrics","url":null,"provider_id":null}"#))).unwrap();
        b.sync(folder, 3_000);
        let pulled = a.sync(folder, 4_000);
        assert_eq!(pulled.added, 0, "nothing is downloaded twice");
        assert_eq!(pulled.applied, Applied { favorites: 1, playlists: 1, edits: 1, lyrics: 1, waiting: 0 });
        assert!(!a.track("One").favorited);
        assert!(a.playlist("Night").is_none());
        assert_eq!(a.titles("Late"), ["Three", "One"]);
        let late = a.playlist("Late").unwrap();
        assert_eq!(late.description, "After dark");
        assert!(Path::new(late.artwork.as_ref().unwrap()).is_file() && late.artwork_choice.as_deref() == Some("custom"));
        assert_eq!(a.track("Zwei").year, 1999);
        assert_eq!(crate::lyrics::chosen(a.repo.db_path()).unwrap()[0].1.plain, "Hello there");

        // Settled devices stop publishing.
        b.sync(folder, 5_000);
        let before: Vec<_> = index(folder).unwrap().0.iter().map(|m| m.updated.to_bits()).collect();
        for step in 0..3 {
            assert!(!a.sync(folder, 6_000 + step).applied.changed());
            assert!(!b.sync(folder, 7_000 + step).applied.changed());
        }
        assert_eq!(before, index(folder).unwrap().0.iter().map(|m| m.updated.to_bits()).collect::<Vec<_>>());

        a.edit(request("delete", &late.id));
        a.sync(folder, 8_000);
        b.sync(folder, 9_000);
        assert!(b.playlist("Late").is_none());
        assert_eq!(b.tracks().len(), 3, "deleting a playlist keeps its songs");
    }

    #[test]
    fn a_missing_song_does_not_hold_up_the_rest_and_arrives_later() {
        let cloud = tempfile::tempdir().unwrap();
        let folder = cloud.path();
        let (mut a, mut b) = (Computer::new(), Computer::new());
        let ids = [a.add("One", 1), a.add("Two", 2)];
        a.edit(Request { action: "create".into(), name: Some("Night".into()), track_ids: Some(ids.to_vec()), ..Default::default() });
        a.repo.toggle_favorite(ids[1]).unwrap();
        a.sync(folder, 1_000);
        let blob = folder.join("Files").join(format!("audio-{}", a.track("One").content_hash.unwrap()));
        let bytes = std::fs::read(&blob).unwrap();
        std::fs::remove_file(&blob).unwrap();
        let first = b.sync(folder, 2_000);
        assert_eq!((first.added, first.waiting, first.finished.len()), (1, 1, 0));
        assert_eq!(b.titles("Night"), ["Two"]);
        assert!(b.track("Two").favorited);
        a.sync(folder, 2_500);
        assert_eq!(a.titles("Night"), ["One", "Two"], "a song still on its way is not a removal");
        std::fs::write(&blob, bytes).unwrap();
        let second = b.sync(folder, 3_000);
        assert_eq!((second.added, second.waiting), (1, 0));
        assert_eq!(b.titles("Night"), ["One", "Two"]);
    }

    #[test]
    fn edited_files_are_not_duplicated_and_removed_songs_stay_removed() {
        let cloud = tempfile::tempdir().unwrap();
        let folder = cloud.path();
        let (mut a, mut b) = (Computer::new(), Computer::new());
        a.add("One", 1);
        a.add("Two", 2);
        a.sync(folder, 1_000);
        b.sync(folder, 2_000);
        // Writing tags into a file changes its hash but not which song it is.
        let path = PathBuf::from(a.track("One").path);
        let mut bytes = std::fs::read(&path).unwrap();
        bytes.extend(b"junk");
        std::fs::write(&path, bytes).unwrap();
        let db = musicos_init::database::Db::open(a.repo.db_path().to_str().unwrap()).unwrap();
        musicos_init::media::index_library_paths_with_progress(&db, &[path], &AtomicBool::new(false), |_| {}).unwrap();
        a.sync(folder, 3_000);
        assert_eq!(b.sync(folder, 4_000).added, 0);
        assert_eq!(b.tracks().len(), 2);

        let gone = b.track("Two");
        std::fs::remove_file(&gone.path).unwrap();
        musicos_init::database::Db::open(b.repo.db_path().to_str().unwrap()).unwrap().cleanup_missing_files().unwrap();
        b.sync(folder, 5_000);
        a.add("Three", 3);
        a.sync(folder, 6_000);
        assert_eq!(b.sync(folder, 7_000).added, 1);
        assert_eq!(b.tracks().len(), 2, "the removed song does not come back");
        assert_eq!(a.tracks().len(), 3, "and is not removed elsewhere");
    }

    #[test]
    fn separately_built_libraries_join_without_doubling() {
        let cloud = tempfile::tempdir().unwrap();
        let folder = cloud.path();
        let (mut a, mut b) = (Computer::new(), Computer::new());
        for c in [&a, &b] {
            let ids = vec![c.add("One", 1), c.add("Two", 2)];
            c.edit(Request { action: "create".into(), name: Some("Night".into()), track_ids: Some(ids), ..Default::default() });
            let definition = musicos_desktop::local::smart_playlists::default_smart_playlists().remove(0);
            c.edit(Request { action: "create_spark".into(), definition: Some(definition), ..Default::default() });
        }
        for now in 1..4 {
            a.sync(folder, now * 1_000);
            b.sync(folder, now * 1_000 + 500);
        }
        for c in [&a, &b] {
            assert_eq!(c.tracks().len(), 2);
            assert_eq!(list(&c.repo).unwrap().len(), 2);
            assert_eq!(c.titles("Night"), ["One", "Two"]);
        }
        assert_eq!(a.state.ledger, b.state.ledger);
    }
}
