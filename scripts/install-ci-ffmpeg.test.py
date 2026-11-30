import hashlib
import importlib.util
from pathlib import Path
import subprocess
import tempfile
import unittest
from unittest.mock import patch
import zipfile


spec = importlib.util.spec_from_file_location("installer", Path(__file__).with_name("install-ci-ffmpeg.py"))
installer = importlib.util.module_from_spec(spec)
spec.loader.exec_module(installer)


class InstallerTests(unittest.TestCase):
    def setUp(self):
        self.temp = tempfile.TemporaryDirectory()
        self.addCleanup(self.temp.cleanup)
        self.cache = Path(self.temp.name)
        self.payload = b"verified archive"
        checksum = patch.object(installer, "SHA256", hashlib.sha256(self.payload).hexdigest())
        checksum.start()
        self.addCleanup(checksum.stop)

    def transfer(self, args, **kwargs):
        self.assertEqual(kwargs, {"check": True, "timeout": 190})
        self.assertIn("--max-time", args)
        Path(args[args.index("--output") + 1]).write_bytes(self.payload)

    def test_download_and_verified_cache(self):
        with patch.object(installer.subprocess, "run", side_effect=self.transfer) as run:
            archive = installer.download(self.cache)
            self.assertEqual(archive.read_bytes(), self.payload)
            self.assertEqual(installer.download(self.cache), archive)
            self.assertEqual(run.call_count, 1)

    def test_corrupt_cache_is_replaced(self):
        (self.cache / installer.ARCHIVE).write_bytes(b"corrupt")
        with patch.object(installer.subprocess, "run", side_effect=self.transfer):
            self.assertEqual(installer.download(self.cache).read_bytes(), self.payload)

    def test_timeout_is_retried(self):
        def transfer(args, **kwargs):
            if run.call_count == 1:
                raise subprocess.TimeoutExpired(args, 190)
            self.transfer(args, **kwargs)
        with patch.object(installer.subprocess, "run", side_effect=transfer) as run:
            installer.download(self.cache)
            self.assertEqual(run.call_count, 2)

    def test_empty_or_wrong_checksum_fails_after_three_attempts(self):
        for payload in (b"", b"wrong checksum"):
            with self.subTest(payload=payload):
                self.payload = payload
                with patch.object(installer.subprocess, "run", side_effect=self.transfer) as run:
                    with self.assertRaisesRegex(ValueError, "SHA-256 mismatch"):
                        installer.download(self.cache)
                    self.assertEqual(run.call_count, 3)
                self.assertFalse((self.cache / installer.ARCHIVE).exists())
                self.assertFalse(list(self.cache.glob("*.partial")))

    def test_extract_requires_both_tools(self):
        archive = self.cache / "fixture.zip"
        destination = self.cache / "bin"
        prefix = f"ffmpeg-{installer.VERSION}-essentials_build/bin/"
        with zipfile.ZipFile(archive, "w") as output:
            for name in ("ffmpeg.exe", "ffprobe.exe"):
                output.writestr(prefix + name, name.encode())
        installer.extract(archive, destination)
        self.assertEqual((destination / "ffprobe.exe").read_bytes(), b"ffprobe.exe")
        with zipfile.ZipFile(archive, "w"):
            pass
        with self.assertRaises(KeyError):
            installer.extract(archive, destination)

    def test_validate_rejects_missing_encoders(self):
        with patch.object(installer.subprocess, "run"), patch.object(
            installer.subprocess, "check_output", return_value=" A..... flac FLAC\n"
        ):
            with self.assertRaisesRegex(RuntimeError, "missing required encoders"):
                installer.validate(self.cache)

    def test_validate_accepts_required_encoders(self):
        encoders = "\n".join(f" A..... {name} encoder" for name in (
            "aac", "alac", "flac", "libmp3lame", "libvorbis", "vorbis", "pcm_s16le", "png", "mjpeg"
        ))
        with patch.object(installer.subprocess, "run") as run, patch.object(
            installer.subprocess, "check_output", return_value=encoders
        ):
            installer.validate(self.cache)
            self.assertEqual(run.call_count, 2)

    def test_main_exports_path_only_after_validation(self):
        path_file = self.cache / "github-path"
        with patch.dict(installer.os.environ, {"GITHUB_PATH": str(path_file), "RUNNER_TEMP": str(self.cache)}), patch(
            "sys.argv", ["install-ci-ffmpeg.py"]
        ), patch.object(installer, "download"), patch.object(installer, "extract"), patch.object(
            installer, "validate", side_effect=RuntimeError("invalid tools")
        ) as validate:
            with self.assertRaisesRegex(RuntimeError, "invalid tools"):
                installer.main()
            self.assertFalse(path_file.exists())
            validate.side_effect = None
            installer.main()
            self.assertEqual(path_file.read_text().strip(), str((self.cache / f"musicos-ffmpeg-{installer.VERSION}").resolve()))


if __name__ == "__main__":
    unittest.main()
