//! Music in zip files: taking songs out of one, and putting an album into one.
use anyhow::{ensure, Context, Result};
use musicos_desktop::{
    library_import::{sanitize_segment, AUDIO_EXTENSIONS},
    models::Track,
};
use std::{
    collections::HashSet,
    fs::File,
    io::{BufReader, BufWriter, Read, Write},
    path::{Component, Path, PathBuf},
    sync::atomic::{AtomicBool, Ordering},
};
use zip::{read::ZipArchive, write::SimpleFileOptions, CompressionMethod, ZipWriter};

const MAX_ENTRIES: usize = 20_000;
/// Far beyond any album, but small enough to stop a zip made to fill the disk.
const MAX_BYTES: u64 = 64 * 1024 * 1024 * 1024;
const SPARE_BYTES: u64 = 1024 * 1024 * 1024;

pub fn is_zip(path: &Path) -> bool {
    path.is_file() && path.extension().is_some_and(|value| value.eq_ignore_ascii_case("zip"))
}

fn is_song(path: &Path) -> bool {
    let hidden = path.components().any(|part| part.as_os_str().to_str().is_none_or(|name| name.starts_with('.') || name == "__MACOSX"));
    !hidden && path.extension().and_then(|value| value.to_str()).is_some_and(|value| AUDIO_EXTENSIONS.contains(&value.to_ascii_lowercase().as_str()))
}

/// Folders safe to import, with each zip replaced by its unpacked songs.
/// The unpacked copies are deleted with the returned value.
pub struct Unpacked {
    pub paths: Vec<PathBuf>,
    _folders: Vec<tempfile::TempDir>,
}

pub fn unpack(paths: &[PathBuf], cancel: &AtomicBool, mut progress: impl FnMut(usize, usize, &str)) -> Result<Unpacked> {
    let mut out = Unpacked { paths: Vec::new(), _folders: Vec::new() };
    for path in paths {
        if !is_zip(path) {
            out.paths.push(path.clone());
            continue;
        }
        let folder = tempfile::Builder::new().prefix("musicos-zip-").tempdir()?;
        unpack_one(path, folder.path(), cancel, &mut progress).with_context(|| format!("{} could not be imported", name(path)))?;
        out.paths.push(folder.path().to_path_buf());
        out._folders.push(folder);
    }
    Ok(out)
}

fn name(path: &Path) -> String {
    path.file_name().unwrap_or_default().to_string_lossy().into_owned()
}

fn unpack_one(path: &Path, folder: &Path, cancel: &AtomicBool, progress: &mut impl FnMut(usize, usize, &str)) -> Result<()> {
    let mut archive = ZipArchive::new(BufReader::new(File::open(path)?)).context("This zip is damaged or incomplete")?;
    ensure!(archive.len() <= MAX_ENTRIES, "This zip holds too many files");
    let (mut songs, mut size) = (Vec::new(), 0_u64);
    for index in 0..archive.len() {
        let entry = archive.by_index_raw(index)?;
        // A name that would land outside the folder has no enclosed name.
        let Some(inside) = entry.enclosed_name() else { continue };
        if !entry.is_file() || entry.is_symlink() || !is_song(&inside) {
            continue;
        }
        ensure!(!entry.encrypted(), "This zip has a password. Unpack it first, then add the folder");
        size = size.saturating_add(entry.size());
        songs.push((index, inside));
    }
    ensure!(!songs.is_empty(), "There is no music in this zip");
    let room = fs2::available_space(folder)?.saturating_sub(SPARE_BYTES);
    ensure!(size <= MAX_BYTES.min(room), "There is not enough free space to unpack this zip");
    // Songs without tags are named after their folders, so loose ones get the zip's own name.
    let loose = sanitize_segment(path.file_stem().and_then(|value| value.to_str()).unwrap_or(""), "Unknown Album");
    let (total, mut used) = (songs.len(), HashSet::new());
    for (done, (index, inside)) in songs.into_iter().enumerate() {
        if cancel.load(Ordering::Relaxed) {
            return Ok(());
        }
        let mut entry = archive.by_index(index).context("This zip uses a format musicOS cannot read")?;
        let parts: Vec<_> = inside.components().filter_map(|part| match part { Component::Normal(value) => value.to_str(), _ => None }).collect();
        progress(done, total, parts.last().copied().unwrap_or_default());
        let mut target = folder.join("Unknown Artist");
        if parts.len() == 1 {
            target.push(&loose);
        }
        for part in &parts[..parts.len() - 1] {
            target.push(sanitize_segment(part, "Unknown"));
        }
        std::fs::create_dir_all(&target)?;
        let file = unique(&mut used, &target, parts.last().context("unnamed song")?);
        // Never read past the size the zip promised.
        let expected = entry.size();
        let mut output = BufWriter::new(File::create_new(&file)?);
        let copied = std::io::copy(&mut (&mut entry).take(expected + 1), &mut output).with_context(|| format!("{} is damaged", name(&inside)))?;
        ensure!(copied == expected, "{} is damaged", name(&inside));
        output.flush()?;
    }
    progress(total, total, "");
    Ok(())
}

/// A name not used yet in this folder, also where upper and lower case are the same.
fn unique(used: &mut HashSet<String>, folder: &Path, wanted: &str) -> PathBuf {
    let wanted = sanitize_segment(wanted, "Untitled");
    let (stem, extension) = wanted.rsplit_once('.').unwrap_or((&wanted, ""));
    let dot = if extension.is_empty() { "" } else { "." };
    (1..)
        .map(|count| folder.join(if count == 1 { wanted.clone() } else { format!("{stem} ({count}){dot}{extension}") }))
        .find(|path| used.insert(path.to_string_lossy().to_lowercase()))
        .expect("an unused name")
}

pub struct Shared {
    pub songs: usize,
    pub missing: usize,
}

/// Writes songs exactly as they are on disk. The zip appears only once it is complete.
pub fn share(title: &str, artist: &str, tracks: &[Track], destination: &Path) -> Result<Shared> {
    let (present, missing): (Vec<_>, Vec<_>) = tracks.iter().partition(|track| Path::new(&track.path).is_file());
    ensure!(!present.is_empty(), "None of this album’s files are available");
    let parent = destination.parent().filter(|path| path.is_dir()).context("Choose a folder that exists")?;
    let size = present.iter().filter_map(|track| std::fs::metadata(&track.path).ok()).map(|file| file.len()).sum::<u64>();
    ensure!(size < fs2::available_space(parent)?, "There is not enough free space for this zip");
    let mut output = tempfile::Builder::new().prefix(".musicos-share-").tempfile_in(parent)?;
    {
        let mut zip = ZipWriter::new(BufWriter::new(output.as_file_mut()));
        // Music is already compressed, so squeezing it again only takes time.
        let options = SimpleFileOptions::default().compression_method(CompressionMethod::Stored).large_file(true).unix_permissions(0o644);
        let folder = PathBuf::from(sanitize_segment(&format!("{artist} - {title}"), "Album"));
        let (mut used, discs) = (HashSet::new(), present.iter().map(|track| track.disc_number).max().unwrap_or(1) > 1);
        let mut add = |source: &Path, wanted: &str| -> Result<()> {
            let inside = unique(&mut used, &folder, wanted);
            zip.start_file(inside.to_string_lossy().replace('\\', "/"), options)?;
            std::io::copy(&mut File::open(source)?, &mut zip).with_context(|| format!("{} could not be read", source.display()))?;
            Ok(())
        };
        for track in &present {
            let source = Path::new(&track.path);
            let number = match (discs, track.track_number) {
                (_, number) if number <= 0 => String::new(),
                (true, number) => format!("{}-{number:02} ", track.disc_number.max(1)),
                (false, number) => format!("{number:02} "),
            };
            let extension = source.extension().and_then(|value| value.to_str()).unwrap_or("audio").to_ascii_lowercase();
            add(source, &format!("{number}{}.{extension}", sanitize_segment(&track.title, "Untitled")))?;
        }
        if let Some(cover) = present.iter().find_map(|track| track.cover_art_path.as_deref()).filter(|path| path.is_file()) {
            let extension = cover.extension().and_then(|value| value.to_str()).unwrap_or("jpg").to_ascii_lowercase();
            add(cover, &format!("cover.{extension}"))?;
        }
        zip.finish()?.flush()?;
    }
    output.as_file().sync_all()?;
    #[cfg(unix)]
    std::fs::set_permissions(output.path(), std::os::unix::fs::PermissionsExt::from_mode(0o644))?;
    output.persist(destination)?;
    Ok(Shared { songs: present.len(), missing: missing.len() })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn archive(path: &Path, files: &[(&str, &[u8])]) {
        let mut zip = ZipWriter::new(File::create(path).unwrap());
        for (name, bytes) in files {
            zip.start_file(*name, SimpleFileOptions::default().compression_method(CompressionMethod::Deflated)).unwrap();
            zip.write_all(bytes).unwrap();
        }
        zip.finish().unwrap();
    }
    fn files(root: &Path) -> Vec<String> {
        let mut found = Vec::new();
        let mut folders = vec![root.to_path_buf()];
        while let Some(folder) = folders.pop() {
            for entry in std::fs::read_dir(folder).unwrap() {
                let path = entry.unwrap().path();
                if path.is_dir() { folders.push(path) } else { found.push(path.strip_prefix(root).unwrap().to_string_lossy().replace('\\', "/")) }
            }
        }
        found.sort();
        found
    }
    fn open(paths: &[PathBuf]) -> Result<Unpacked> {
        unpack(paths, &AtomicBool::new(false), |_, _, _| {})
    }

    #[test]
    fn only_songs_come_out_and_never_outside_the_folder() {
        let root = tempfile::tempdir().unwrap();
        let path = root.path().join("Night Drive.ZIP");
        archive(&path, &[
            ("One.mp3", b"one"), ("Album/Two.FLAC", b"two"), ("Album/two.flac", b"other"), ("cover.jpg", b"no"), ("run.command", b"no"),
            ("__MACOSX/Album/._Two.flac", b"no"), (".hidden.mp3", b"no"), ("../../escape.mp3", b"no"), ("/absolute.mp3", b"maybe"),
        ]);
        let folder = root.path().join("Songs");
        std::fs::create_dir(&folder).unwrap();
        let unpacked = open(&[folder.clone(), path]).unwrap();
        assert_eq!(unpacked.paths[0], folder, "ordinary folders pass straight through");
        let found = files(&unpacked.paths[1]);
        assert!(found.contains(&"Unknown Artist/Night Drive/One.mp3".into()) && found.contains(&"Unknown Artist/Album/Two.FLAC".into()), "{found:?}");
        assert!(found.iter().any(|name| name.ends_with("(2).flac")), "{found:?}");
        assert!(found.iter().all(|name| !["escape", "hidden", "._", "cover", "run"].iter().any(|bad| name.contains(bad))), "{found:?}");
        assert!(!root.path().parent().unwrap().join("escape.mp3").exists());
        let temporary = unpacked.paths[1].clone();
        drop(unpacked);
        assert!(!temporary.exists(), "nothing is left behind");
    }

    #[test]
    fn useless_or_damaged_zips_explain_themselves() {
        let root = tempfile::tempdir().unwrap();
        let (empty, broken) = (root.path().join("papers.zip"), root.path().join("broken.zip"));
        archive(&empty, &[("notes.txt", b"hi")]);
        std::fs::write(&broken, b"not a zip").unwrap();
        for (path, message) in [(empty, "no music"), (broken, "damaged")] {
            let error = format!("{:#}", open(&[path]).err().unwrap());
            assert!(error.contains(message), "{error}");
        }
    }

    #[test]
    fn a_shared_album_imports_again_unchanged() {
        let root = tempfile::tempdir().unwrap();
        let track = |title: &str, file: &str, disc, number| {
            let path = root.path().join(file);
            if file != "gone.mp3" { std::fs::write(&path, title.as_bytes()).unwrap(); }
            Track { path: path.to_string_lossy().into(), title: title.into(), disc_number: disc, track_number: number, ..Default::default() }
        };
        let cover = root.path().join("art.PNG");
        std::fs::write(&cover, b"art").unwrap();
        let mut tracks = vec![track("AC/DC: Live?", "a.flac", 1, 1), track("Same", "b.mp3", 2, 1), track("same", "c.mp3", 2, 1), track("Gone", "gone.mp3", 2, 2)];
        tracks[0].cover_art_path = Some(cover);
        let zip = root.path().join("Album.zip");
        std::fs::write(&zip, b"the file being replaced").unwrap();
        let shared = share("Hits", "Band", &tracks, &zip).unwrap();
        assert_eq!((shared.songs, shared.missing), (3, 1));
        let names: Vec<_> = ZipArchive::new(File::open(&zip).unwrap()).unwrap().file_names().map(|name| name.unwrap().into_owned()).collect();
        for name in ["Band - Hits/1-01 AC_DC_ Live_.flac", "Band - Hits/2-01 Same.mp3", "Band - Hits/2-01 same (2).mp3", "Band - Hits/cover.png"] {
            assert!(names.contains(&name.to_string()), "{name} is not in {names:?}");
        }
        let back = open(&[zip]).unwrap();
        assert_eq!(files(&back.paths[0]).len(), 3);
        assert_eq!(std::fs::read(back.paths[0].join("Unknown Artist/Band - Hits/1-01 AC_DC_ Live_.flac")).unwrap(), "AC/DC: Live?".as_bytes());
        assert!(share("Hits", "Band", &tracks[3..], &root.path().join("none.zip")).is_err() && !root.path().join("none.zip").exists());
    }
}
