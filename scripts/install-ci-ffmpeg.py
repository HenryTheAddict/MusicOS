import argparse
import hashlib
import os
from pathlib import Path
import shutil
import subprocess
import tempfile
import zipfile


VERSION = "9.1"
ARCHIVE = f"ffmpeg-{VERSION}-essentials_build.zip"
URL = f"https://github.com/GyanD/codexffmpeg/releases/download/{VERSION}/{ARCHIVE}"
SHA256 = "b9bbbb3acece000cbeec994f856649354e52c773807841e78908374b24d658fd"


def verified(path):
    return path.is_file() and hashlib.sha256(path.read_bytes()).hexdigest() == SHA256


def download(cache):
    cache.mkdir(parents=True, exist_ok=True)
    archive = cache / ARCHIVE
    if verified(archive):
        print("Verified cached FFmpeg archive", flush=True)
        return archive
    archive.unlink(missing_ok=True)
    partial = archive.with_suffix(".partial")
    try:
        for attempt in range(1, 4):
            print(f"Downloading FFmpeg {VERSION}, attempt {attempt}/3", flush=True)
            try:
                subprocess.run(
                    ["curl.exe" if os.name == "nt" else "curl", "--fail", "--location",
                     "--show-error", "--silent", "--connect-timeout", "20", "--max-time", "180",
                     "--output", str(partial), URL],
                    check=True, timeout=190,
                )
                if not verified(partial):
                    raise ValueError("FFmpeg archive SHA-256 mismatch")
                partial.replace(archive)
                print(f"FFmpeg SHA-256 verified: {SHA256}", flush=True)
                return archive
            except (subprocess.SubprocessError, ValueError):
                if attempt == 3:
                    raise
    finally:
        partial.unlink(missing_ok=True)


def extract(archive, destination):
    destination.mkdir(parents=True, exist_ok=True)
    with zipfile.ZipFile(archive) as source:
        for name in ("ffmpeg.exe", "ffprobe.exe"):
            with source.open(f"ffmpeg-{VERSION}-essentials_build/bin/{name}") as src:
                with (destination / name).open("wb") as dst:
                    shutil.copyfileobj(src, dst)


def validate(destination):
    for name in ("ffmpeg.exe", "ffprobe.exe"):
        subprocess.run([str(destination / name), "-version"], check=True, timeout=30)
    encoders = subprocess.check_output(
        [str(destination / "ffmpeg.exe"), "-hide_banner", "-encoders"], text=True, timeout=30,
    )
    available = {fields[1] for line in encoders.splitlines() if len(fields := line.split()) > 1}
    required = {"aac", "alac", "flac", "libmp3lame", "libvorbis", "vorbis", "pcm_s16le", "png", "mjpeg"}
    if missing := required - available:
        raise RuntimeError(f"FFmpeg missing required encoders: {sorted(missing)}")
    print("Required FFmpeg encoders verified", flush=True)


def main():
    parser = argparse.ArgumentParser()
    parser.add_argument("--verify-only", action="store_true")
    args = parser.parse_args()
    cache = Path(os.environ.get("FFMPEG_CACHE_DIR", Path.home() / ".cache/musicos-ffmpeg"))
    archive = download(cache)
    destination = Path(os.environ.get("RUNNER_TEMP", tempfile.gettempdir())) / f"musicos-ffmpeg-{VERSION}"
    extract(archive, destination)
    if not args.verify_only:
        validate(destination)
        with open(os.environ["GITHUB_PATH"], "a", encoding="utf-8") as output:
            output.write(str(destination.resolve()) + "\n")
    print(f"FFmpeg extracted to {destination}", flush=True)


if __name__ == "__main__":
    main()
