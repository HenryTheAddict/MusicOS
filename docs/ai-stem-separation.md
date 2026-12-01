# AI stem separation

In **Settings → Models → AI stem separation**, install any of the variants and select which installed model to use. Then choose **Vocals** or **Instrumental** in the player's Audio controls. The HTDemucs models sum every non-vocal source for Instrumental, including guitar and piano with the six-stem model. Kim Vocal 2 subtracts its vocal estimate from the mix for Instrumental, applying the UVR preset's 1.009 gain to the estimate before subtraction.

MusicOS runs inference locally on the CPU. It uses quick center-channel separation until the selected model's render is ready, when the selected model is not installed, or when AI rendering is unavailable. Rendering can take a few minutes; you can pause playback while it finishes. **Full mix** always plays the original. Songs longer than 30 minutes use quick separation. Temporary rendered audio is not added to the library.

These models are optional downloads; MusicOS verifies the exact size and SHA-256 before use.

| Variant | Pinned ONNX export | Size (bytes) | SHA-256 | License provenance |
| --- | --- | ---: | --- | --- |
| HTDemucs · 4 stems | [Demucs Web](https://huggingface.co/timcsy/demucs-web-onnx/resolve/92e33df61cfc9eb820272aaa62d2ef6dcf4d950d/htdemucs_embedded.onnx) | 180,534,758 | `e5e425c17683f163a472462eb5f5a4ffcd11c31858d57fbd0833b012d8b88077` | [Meta Demucs](https://github.com/facebookresearch/demucs/blob/main/LICENSE) and [Demucs Web](https://github.com/timcsy/demucs-web/blob/main/LICENSE) are MIT; the pinned weight repository has no separate license statement. |
| HTDemucs · 6 stems | [Acapellas](https://huggingface.co/Acapellas/htdemucs-6s-onnx/resolve/e8e4749475e44174b1e5235eb712762ecd89b6d8/htdemucs_6s.onnx) | 258,159,781 | `48f8e84945579f8ab340e083339e9221e03785dbe733a52c388200b6d3ca779a` | [Model card](https://huggingface.co/Acapellas/htdemucs-6s-onnx/blob/e8e4749475e44174b1e5235eb712762ecd89b6d8/README.md) declares MIT. |
| Kim Vocal 2 (MDX-Net) | [diarizeapp](https://huggingface.co/diarizeapp/uvr-kim-vocal-2/resolve/e24eb91da6035652bf05d6d721bf83da24fe782c/Kim_Vocal_2.onnx) | 66,759,214 | `ce74ef3b6a6024ce44211a07be9cf8bc6d87728cc852a68ab34eb8e58cde9c8b` | The [pinned mirror card](https://huggingface.co/diarizeapp/uvr-kim-vocal-2/blob/e24eb91da6035652bf05d6d721bf83da24fe782c/README.md) lists Apache-2.0; the original weights' license is not stated there. |

The `stem_comparison` example uses the same inference and overlap code as playback, and emits a 12-second excerpt beginning at 22 seconds into the input. The mix and model stems are raw stereo little-endian float PCM at 44.1 kHz; the FFT vocals are at 48 kHz. Use `htdemucs`, `htdemucs6s`, or `kim_vocal2` as the variant ID.

```sh
cargo run -p musicos-desktop --no-default-features --example stem_comparison -- htdemucs MODEL.onnx ONNX_RUNTIME TRACK.wav OUTPUT_DIR
ffmpeg -f f32le -ar 44100 -ac 2 -i OUTPUT_DIR/vocals.f32 OUTPUT_DIR/vocals.wav
```
