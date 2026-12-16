# Desktop release platforms

The manually dispatched Desktop release workflow builds on the native architecture:

| Updater key | Runner | Assets |
| --- | --- | --- |
| `darwin-aarch64` | `xcode-27` (macOS 27, Xcode 27 SDK, Apple Silicon) | DMG, `.app.tar.gz`, updater signature |
| `darwin-x86_64` | `macos-15-intel` | DMG, `.app.tar.gz`, updater signature |
| `linux-x86_64` | `ubuntu-22.04` | AppImage, updater signature, Arch `.pkg.tar.zst` |
| `windows-x86_64` | `windows-2025` | NSIS installer, updater signature |

All four updater payloads require a valid Minisign signature with the release
version in its signed trusted comment. The final verification job requires the
exact asset set, checks Arch metadata and launchers, writes `latest.json`, and
generates and verifies `SHA256SUMS` covering every download (including signatures
and `latest.json`). Arch packages are not AppImage updater payloads; install or
upgrade with `sudo pacman -U musicos-<version>-1-x86_64.pkg.tar.zst`.

## Native resources and Mac minimum OS

The base Tauri configuration declares **macOS 14.0** for non-release builds too;
both generated Mac release configurations inherit that minimum. This is also the deployment target for
Rust, Objective-C and the Intel inference runtime build. Before this change,
neither `src-tauri/tauri.conf.json` nor `tauri.macos.conf.json` set
`minimumSystemVersion`, and the workflow did not set `MACOSX_DEPLOYMENT_TARGET`.
Tauri's default is 10.13, but that was not a truthful effective minimum:

- The tracked `src-tauri/resources/runtime/libonnxruntime.1.31.0.dylib` is a
  single ARM64 Mach-O with `LC_BUILD_VERSION`, platform macOS, `minos 14.0`.
  The official [1.31.0 PyPI distribution](https://pypi.org/pypi/onnxruntime/1.31.0/json)
  likewise names its Mac wheels `macosx_14_0_arm64`.
- Neither that distribution nor the official
  [Microsoft.ML.OnnxRuntime 1.31.0 NuGet package](https://api.nuget.org/v3-flatcontainer/microsoft.ml.onnxruntime/1.31.0/microsoft.ml.onnxruntime.1.31.0.nupkg)
  contains an Intel Mac library. The Intel job builds CPU ONNX Runtime from
  [FreeBSD's cached upstream 1.31.0 source archive](http://distcache.FreeBSD.org/ports-distfiles/onnxruntime/microsoft-onnxruntime-v1.31.0_GH0.tar.gz).
  Before extracting, it verifies SHA-256
  `a7e84230b5d509e48fbd6b73c2453a56345ccb22da34a46dac1f0cb4a2d6507b`,
  independently published in the pinned
  [FreeBSD distinfo](https://raw.githubusercontent.com/freebsd/freebsd-ports/1b7fa2671caf10e13faec991ed8de42e5c2acd3e/misc/onnxruntime/distinfo)
  and [Homebrew formula](https://raw.githubusercontent.com/Homebrew/homebrew-core/f5321f5c2212cde1695609caf0155a8a8fc3b191/Formula/o/onnxruntime.rb).
  The cache uses HTTP; the pinned checksum authenticates its contents, and TLS
  verification is never disabled. This avoids the unavailable upstream GitHub
  repository without changing the runtime version.
  The non-Git source tree uses `--skip_submodule_sync`; CMake fetches ONNX and
  other dependencies from the URLs in the archive's `cmake/deps.txt`. The archive
  checksum pins ONNX Runtime's own source only: upstream CMake checks most, but
  not all, of those downloads against their listed hashes (Boost.MP11, for
  example, is fetched without one).
  Optional CMake Git discovery is disabled so build metadata cannot pick up the
  enclosing MusicOS checkout. `CMAKE_POLICY_VERSION_MINIMUM=3.5` supports older
  dependency projects with CMake 4. The build sets
  `CMAKE_OSX_ARCHITECTURES=x86_64` and `CMAKE_OSX_DEPLOYMENT_TARGET=14.0`, and
  stages the resulting versioned dylib and upstream license notices.
  Both Mac release builds load ONNX Runtime from `Contents/Frameworks`, where
  Tauri signs it with the application's identity. The Intel workflow also
  verifies both signatures and matching Team IDs (including the ad-hoc case).
  For local builds, Tauri stages the dylib in the `Frameworks` directory beside
  the Cargo profile directory.
  See the upstream [native CPU build instructions](https://onnxruntime.ai/docs/build/inferencing.html).
- The workflow checks the staged dylib's native architecture with `lipo` and its
  minimum OS with `otool` before packaging. Intel compilation and the
  resulting Intel load commands still need a real Mac release run for validation.
- There are **no bundled FFmpeg executables or dylibs** in the existing desktop
  resource configuration. Audio decoding uses Rust/rodio/Symphonia. Optional
  Wi-Fi Vorbis conversion discovers an external FFmpeg on PATH or at
  `/opt/homebrew/bin/ffmpeg` / `/usr/local/bin/ffmpeg`; its OS requirements depend
  on the user's installation, not the release bundle. This behavior is unchanged.
- `scripts/prepare-desktop.mjs` builds the sidecar natively and copies it to
  `src-tauri/binaries/musicos-mac-<host triple>`. Thus the Intel runner supplies
  `musicos-mac-x86_64-apple-darwin`, not the ARM64 executable. The same verified
  Sparklist model is architecture-independent.

The Intel runner is documented in GitHub's
[hosted runner reference](https://docs.github.com/en/actions/reference/runners/github-hosted-runners)
and [Intel macOS 15 announcement](https://github.com/actions/runner-images/issues/13045).
Both Mac jobs use Developer ID signing when configured, otherwise they fall back
to ad-hoc signing with `APPLE_SIGNING_IDENTITY=-`. Notarization is available when
the Apple credentials are configured, but is not required. After bundling,
`codesign --verify --deep --strict` validates the Intel application with either
signature type.

## Arch packaging

The Linux job repackages its already-built AppImage using
`scripts/linux/arch/PKGBUILD` in `archlinux:latest`. `makepkg` runs unprivileged,
verifies the input AppImage checksum, extracts without FUSE and retains the
AppDir, its bundled model/runtime and `AppRun` under `/opt/musicos`. The package
adds a launcher, desktop entry, icons and native Arch dependencies. The container
installs the result with `pacman -U` and checks its installed files with
`pacman -Qkk` before upload. It does not rebuild or modify the signed AppImage.

Local release-tool regression tests: `node --test scripts/desktop-release.test.mjs`
(requires `minisign`, `tar` with zstd support, and `sha256sum`). Real signing,
notarization, GUI launch and updater installation require platform release tests.
