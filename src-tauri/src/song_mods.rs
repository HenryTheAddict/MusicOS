//! Saved song edits. They apply whenever the song plays, but only while an enabled
//! extension is allowed to make them, so turning it off always brings the original back.
use anyhow::{ensure, Context, Result};
use musicos_desktop::local::{
    ai_stems::{
        progressive::{block_at, Cache},
        Variant,
    },
    song_mods::{Edit, Plan, Plans, Stem},
    LocalPlaybackClient, LocalPlaybackCommand,
};
use serde::{Deserialize, Serialize};
use std::{
    collections::{BTreeMap, HashMap},
    path::{Path, PathBuf},
    sync::{Arc, Mutex, MutexGuard},
    time::{Duration, Instant},
};

pub const PERMISSION: &str = "song-edits";
const MAX_EDITS: usize = 500;
/// Peaks shown for each six-second chunk.
const BINS: usize = 24;
const CHUNKS_PER_REQUEST: usize = 6;

#[derive(Clone, Debug, Default, Deserialize, PartialEq, Serialize)]
pub struct SongMods {
    pub enabled: bool,
    pub edits: Vec<Edit>,
}

#[derive(Debug, Deserialize)]
pub struct Request {
    pub action: String,
    #[serde(default)]
    pub track_id: i64,
    #[serde(default)]
    pub mods: SongMods,
}

type Peaks = Arc<Vec<Vec<u8>>>;

pub struct Store {
    path: PathBuf,
    songs: Mutex<BTreeMap<i64, SongMods>>,
    plans: Mutex<Plans>,
    /// The song whose stems are on screen, and when it was last asked about.
    watched: Mutex<Option<(i64, Instant)>>,
    peaks: Mutex<Option<(PathBuf, Variant, HashMap<usize, Peaks>)>>,
}

fn lock<T>(value: &Mutex<T>) -> MutexGuard<'_, T> {
    value.lock().unwrap_or_else(|error| error.into_inner())
}

impl Store {
    pub fn open(folder: &Path) -> Self {
        let path = folder.join("song-mods-v1.json");
        let songs = std::fs::read(&path).ok().and_then(|bytes| {
            serde_json::from_slice(&bytes)
                .map_err(|error| {
                    eprintln!("Song edits could not be read: {error}");
                    // Keep the unreadable file, because the next save would replace it.
                    let _ = std::fs::rename(&path, path.with_extension("unreadable.json"));
                })
                .ok()
        });
        Self {
            path,
            songs: Mutex::new(songs.unwrap_or_default()),
            plans: Default::default(),
            watched: Default::default(),
            peaks: Default::default(),
        }
    }

    pub fn get(&self, track: i64) -> SongMods {
        lock(&self.songs).get(&track).cloned().unwrap_or(SongMods { enabled: true, edits: Vec::new() })
    }

    pub fn all(&self) -> BTreeMap<i64, SongMods> {
        lock(&self.songs).clone()
    }

    pub fn set(&self, track: i64, mut mods: SongMods, duration: f32) -> Result<SongMods> {
        ensure!(mods.edits.len() <= MAX_EDITS, "A song can have up to {MAX_EDITS} edits.");
        for edit in &mut mods.edits {
            ensure!(
                edit.start.is_finite() && edit.end.is_finite() && edit.start >= 0. && edit.end > edit.start,
                "An edit needs a start and a later end, in seconds."
            );
            ensure!(duration <= 0. || edit.start < duration + 1., "An edit starts after the song ends.");
        }
        let mut songs = lock(&self.songs);
        let mut next = songs.clone();
        if mods.edits.is_empty() {
            next.remove(&track);
        } else {
            next.insert(track, mods.clone());
        }
        musicos_desktop::storage::atomic_write_json(&self.path, &next)?;
        *songs = next;
        Ok(mods)
    }

    /// Send the edits that should be heard right now to the player.
    pub fn apply(&self, allowed: bool, player: &LocalPlaybackClient) -> Result<()> {
        let songs = lock(&self.songs);
        let plans: Plans = Arc::new(
            songs
                .iter()
                .filter(|(_, mods)| allowed && mods.enabled)
                .map(|(track, mods)| (*track, Arc::new(Plan::new(&mods.edits))))
                .collect(),
        );
        *lock(&self.plans) = plans.clone();
        player.send(LocalPlaybackCommand::SetSongMods(plans))
    }

    pub fn watching(&self) -> bool {
        lock(&self.watched).is_some_and(|(_, at)| at.elapsed() < Duration::from_secs(4))
    }

    pub fn wants_stems(&self, track: i64) -> bool {
        self.watching() && lock(&self.watched).is_some_and(|(watched, _)| watched == track)
            || lock(&self.plans).get(&track).is_some_and(|plan| plan.needs_stems())
    }

    /// Peaks for every separated chunk so far. Missing chunks are null.
    pub fn stems(&self, track: i64, source: &Path, duration: f32, variant: Variant, cache: Option<Arc<Cache>>) -> serde_json::Value {
        *lock(&self.watched) = Some((track, Instant::now()));
        let stems = variant.stems();
        let count = block_at((duration - 0.01).max(0.)) + 1;
        let mut stored = lock(&self.peaks);
        if stored.as_ref().is_none_or(|(path, model, _)| path != source || *model != variant) {
            *stored = Some((source.into(), variant, HashMap::new()));
        }
        let peaks = &mut stored.as_mut().unwrap().2;
        if let Some(cache) = cache {
            let fresh: Vec<_> = (0..count).filter(|block| !peaks.contains_key(block) && !cache.missing(*block)).take(CHUNKS_PER_REQUEST).collect();
            for block in fresh {
                if let Some(data) = cache.block(block) {
                    peaks.insert(block, Arc::new(stems.iter().map(|stem| chunk_peaks(&data, *stem)).collect()));
                }
            }
        }
        let lanes: Vec<_> = stems
            .iter()
            .enumerate()
            .map(|(index, stem)| {
                let chunks: Vec<_> = (0..count).map(|block| peaks.get(&block).map(|chunk| &chunk[index])).collect();
                serde_json::json!({"stem": stem.name(), "chunks": chunks})
            })
            .collect();
        serde_json::json!({"chunk_seconds": 6, "ready": peaks.len(), "total": count, "lanes": lanes})
    }
}

fn chunk_peaks(data: &musicos_desktop::local::ai_stems::progressive::Block, stem: Stem) -> Vec<u8> {
    let size = musicos_desktop::local::ai_stems::SAMPLE_RATE as usize * 6 / BINS;
    (0..BINS)
        .map(|bin| {
            // Every fourth frame is plenty for a peak drawn a few pixels wide.
            let peak = (bin * size..(bin + 1) * size)
                .step_by(4)
                .map_while(|frame| data.sample(frame, stem))
                .fold(0_f32, |peak, [left, right]| peak.max(left.abs()).max(right.abs()));
            (peak.min(1.).sqrt() * 255.) as u8
        })
        .collect()
}

/// Beat times in seconds, or none when the song has no steady beat to trust.
fn beats(structure: Option<crate::structure::Structure>) -> Vec<f32> {
    structure.filter(|found| found.beat_confidence >= 0.5).map(|found| found.beats).unwrap_or_default()
}

pub fn execute(app: &tauri::AppHandle, request: Request) -> Result<serde_json::Value> {
    use tauri::Manager;
    let state = app.state::<crate::app::AppState>();
    if request.action == "list" {
        return Ok(serde_json::to_value(state.song_mods().all())?);
    }
    let db = state.config().db_path;
    let track = musicos_init::database::Db::open(&db.to_string_lossy())?
        .get_track_by_id(request.track_id)?
        .context("That song is not in the library.")?;
    let (store, duration) = (state.song_mods(), track.duration as f32);
    match request.action.as_str() {
        "get" => Ok(serde_json::to_value(store.get(track.id))?),
        "set" => {
            let allowed = crate::extensions::allows(PERMISSION);
            ensure!(allowed, "Turn the extension on to change songs.");
            let mods = store.set(track.id, request.mods, duration)?;
            store.apply(allowed, &state.playback_client())?;
            Ok(serde_json::to_value(mods)?)
        }
        "beats" => Ok(beats(crate::analysis::cached(&db, track.id, &track.path).and_then(|found| found.structure)).into()),
        "stems" => {
            let source = Path::new(&track.path);
            let variant = state.stem_model();
            let mut value = store.stems(track.id, source, duration, variant, crate::stem_models::published(source));
            let (rendered, status) = state.stem_status();
            value["status"] = serde_json::to_value(if rendered == Some(track.id) { status } else { Default::default() })?;
            Ok(value)
        }
        _ => anyhow::bail!("Unknown song edit request"),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn edit(start: f32, end: f32, stem: Option<Stem>) -> Edit {
        Edit { start, end, stem }
    }

    #[test]
    fn only_a_trusted_beat_is_offered() {
        let heard = |beat_confidence| {
            beats(Some(crate::structure::Structure { beats: vec![0.5, 1.], beat_confidence, ..Default::default() }))
        };
        assert_eq!(heard(0.5), [0.5, 1.]);
        assert!(heard(0.49).is_empty() && beats(None).is_empty());
    }
    #[test]
    fn edits_are_checked_saved_and_removed_with_the_last_one() {
        let root = tempfile::tempdir().unwrap();
        let store = Store::open(root.path());
        assert!(store.get(4).enabled);
        for bad in [edit(3., 2., None), edit(-1., 2., None), edit(f32::NAN, 2., None), edit(200., 210., None)] {
            assert!(store.set(4, SongMods { enabled: true, edits: vec![bad] }, 100.).is_err());
        }
        let mods = SongMods { enabled: false, edits: vec![edit(1., 2., Some(Stem::Drums)), edit(5., 9., None)] };
        store.set(4, mods.clone(), 100.).unwrap();
        assert_eq!(Store::open(root.path()).get(4), mods);
        assert_eq!(serde_json::to_value(store.all()).unwrap()["4"]["edits"][0]["stem"], "drums");
        store.set(4, SongMods { enabled: true, edits: vec![] }, 100.).unwrap();
        assert!(lock(&Store::open(root.path()).songs).is_empty());
    }

    #[test]
    fn unreadable_edits_are_kept_beside_new_ones() {
        let root = tempfile::tempdir().unwrap();
        std::fs::write(root.path().join("song-mods-v1.json"), "broken").unwrap();
        let store = Store::open(root.path());
        store.set(1, SongMods { enabled: true, edits: vec![edit(0., 1., None)] }, 10.).unwrap();
        assert_eq!(std::fs::read_to_string(root.path().join("song-mods-v1.unreadable.json")).unwrap(), "broken");
    }

    #[test]
    fn looking_at_a_song_asks_for_its_stems() {
        let root = tempfile::tempdir().unwrap();
        let store = Store::open(root.path());
        assert!(!store.wants_stems(7));
        let value = store.stems(7, Path::new("/song"), 13., Variant::Htdemucs, None);
        assert!(store.wants_stems(7) && !store.wants_stems(8));
        assert_eq!(value["total"], 3);
        assert_eq!(value["lanes"][1], serde_json::json!({"stem": "drums", "chunks": [null, null, null]}));
    }
}
