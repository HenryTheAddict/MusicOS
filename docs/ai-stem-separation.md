# AI stem separation

Install **HTDemucs stem separation** in **Settings → Models**, then choose **Vocals** or **Instrumental** in the player’s Audio controls. MusicOS renders the four sources locally on the CPU, then uses the vocals or the sum of drums, bass and other instruments. It plays the quick center-channel separation while the render is being prepared, when the model is not installed, and when AI rendering is unavailable. Rendering can take a few minutes; you can pause playback while it finishes. **Full mix** always plays the original. A new song needs its own render; temporary rendered audio is not added to the library.

The [Demucs Web ONNX export](https://huggingface.co/timcsy/demucs-web-onnx) of [Meta HTDemucs](https://github.com/facebookresearch/demucs) is pinned to revision `92e33df61cfc9eb820272aaa62d2ef6dcf4d950d`, 180,534,758 bytes, SHA-256 `e5e425c17683f163a472462eb5f5a4ffcd11c31858d57fbd0833b012d8b88077`. Meta distributes Demucs under the [MIT license](https://github.com/facebookresearch/demucs/blob/main/LICENSE); the [Demucs Web export project](https://github.com/timcsy/demucs-web/blob/main/LICENSE) is also MIT licensed. The file is an optional download, not bundled with MusicOS.

To compare on a real track, the `stem_comparison` example uses the same segment, STFT, inference and crossfade code as playback. It emits 12 seconds beginning at 22 seconds into the input. The mix and four stems are raw stereo little-endian float PCM at 44.1 kHz, and the FFT vocals are at 48 kHz.

```sh
cargo run -p musicos-desktop --no-default-features --example stem_comparison -- MODEL.onnx ONNX_RUNTIME TRACK.wav OUTPUT_DIR
ffmpeg -f f32le -ar 44100 -ac 2 -i OUTPUT_DIR/vocals.f32 OUTPUT_DIR/vocals.wav
```
