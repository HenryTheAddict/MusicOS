use std::collections::{HashMap, HashSet};
use std::fs;
use std::path::{Path, PathBuf};

use anyhow::{Context, Result};

use super::{LibraryRepository, LocalLibraryRepository};

#[derive(Debug, Clone, Default)]
pub struct M3uImportResult {
    pub playlist_id: i64,
    pub imported: usize,
    pub missing: Vec<PathBuf>,
}

pub fn export_m3u(
    repository: &LocalLibraryRepository,
    playlist_id: i64,
    path: &Path,
) -> Result<()> {
    let db=musicos_init::database::Db::open(&repository.db_path().to_string_lossy())?;
    let tracks = db.get_playlist_tracks(playlist_id)?;
    let mut body = String::from("#EXTM3U\n");
    for track in tracks {
        body.push_str(&format!(
            "#EXTINF:{},{} - {}\n{}\n",
            track.duration.max(0),
            track.artist,
            track.title,
            track.path
        ));
    }
    fs::write(path, body).with_context(|| format!("writing {}", path.display()))
}

pub fn import_m3u(repository: &LocalLibraryRepository, path: &Path) -> Result<M3uImportResult> {
    let bytes = fs::read(path).with_context(|| format!("reading playlist {}", path.display()))?;
    // Plain .m3u files are often Latin-1, where every byte is the character with the same number.
    let body = String::from_utf8(bytes)
        .unwrap_or_else(|error| error.into_bytes().iter().map(|byte| char::from(*byte)).collect());
    let db=musicos_init::database::Db::open(&repository.db_path().to_string_lossy())?;
    let tracks: HashMap<PathBuf, i64> = db
        .get_tracks()?
        .into_iter()
        .map(|track| {
            let path = PathBuf::from(track.path);
            (path.canonicalize().unwrap_or(path), track.id)
        })
        .collect();
    let base = path.parent().unwrap_or_else(|| Path::new("."));
    let mut ids = Vec::new();
    let mut seen = HashSet::new();
    let mut missing = Vec::new();
    for line in body.trim_start_matches('\u{feff}').lines().map(str::trim) {
        if line.is_empty() || line.starts_with('#') {
            continue;
        }
        let candidate = if Path::new(line).is_absolute() {
            PathBuf::from(line)
        } else {
            base.join(line)
        };
        let canonical = candidate.canonicalize().unwrap_or(candidate);
        match tracks.get(&canonical) {
            Some(id) if seen.insert(*id) => ids.push(*id),
            Some(_) => {}
            None => missing.push(canonical),
        }
    }
    // Create the playlist only once the file has been read, and never add to one that exists.
    let taken: HashSet<String> = db.get_playlists()?.into_iter().map(|p| p.name).collect();
    let stem: String = path
        .file_stem()
        .and_then(|value| value.to_str())
        .map(str::trim)
        .filter(|value| !value.is_empty())
        .unwrap_or("Imported playlist")
        .chars()
        .take(110)
        .collect();
    let mut name = stem.clone();
    let mut suffix = 2;
    while taken.contains(&name) {
        name = format!("{stem} {suffix}");
        suffix += 1;
    }
    let playlist = repository.create_playlist(&name)?;
    if let Err(error) = repository.add_tracks(playlist.id, &ids) {
        repository.delete_playlist(playlist.id)?;
        return Err(error);
    }
    Ok(M3uImportResult {
        playlist_id: playlist.id,
        imported: ids.len(),
        missing,
    })
}
