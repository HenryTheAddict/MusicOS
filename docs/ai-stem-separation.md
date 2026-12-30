# AI stem separation

In **Settings → Models → AI stem separation**, install a model and select it, then choose **Vocals** or **Instrumental** in Audio controls. Mel-Band RoFormer, the default for new selections, predicts vocals and subtracts them from the mix for Instrumental. The smaller HTDemucs downloads sum every non-vocal source for Instrumental, including guitar and piano with the six-stem model. Existing HTDemucs selections are preserved; a saved Kim Vocal 2 selection now points to Mel-Band RoFormer, which requires a new download.

MusicOS runs inference locally on the CPU. CoreML is left unused because the current ONNX exports either fail to compile or run slower there. It prioritizes the region around the playhead, then renders ahead when it can. Playback crossfades between AI stems and quick center-channel separation where the AI output isn't ready. Pausing gives the renderer time to cover the current region. Completed chunks stay in a local, model-specific cache so MusicOS can resume after a seek, track change, or restart; cached audio isn't added to the library. **Full mix** always plays the original. Songs longer than 30 minutes use quick separation.

These models are optional downloads; MusicOS verifies the exact size and SHA-256 before use.

| Variant | Pinned ONNX export | Size (bytes) | SHA-256 | License provenance |
| --- | --- | ---: | --- | --- |
| Mel-Band RoFormer | [Kimberley Jensen / audiojs](https://huggingface.co/phuongnse/mel-roformer-kim-onnx/resolve/9151f81ee8e4f7dd96598dbeeb1b186b939911be/mel-roformer.fp16.onnx) | 464,050,097 | `adcbbb826f12453fbb86652b503242d565a9c81cdef1bca2fe0e54752eba91ef` | [Pinned MIT license](https://huggingface.co/phuongnse/mel-roformer-kim-onnx/blob/9151f81ee8e4f7dd96598dbeeb1b186b939911be/LICENSE); [conversion card](https://huggingface.co/smank/mel-band-roformer-vocals-onnx) cites 10.98 dB vocals SDR on MUSDB18-HQ for the upstream checkpoint, not an app benchmark. |
| HTDemucs · 4 stems | [Demucs Web](https://huggingface.co/timcsy/demucs-web-onnx/resolve/92e33df61cfc9eb820272aaa62d2ef6dcf4d950d/htdemucs_embedded.onnx) | 180,534,758 | `e5e425c17683f163a472462eb5f5a4ffcd11c31858d57fbd0833b012d8b88077` | [Meta Demucs](https://github.com/facebookresearch/demucs/blob/main/LICENSE) and [Demucs Web](https://github.com/timcsy/demucs-web/blob/main/LICENSE) are MIT; the pinned weight repository has no separate license statement. |
| HTDemucs · 6 stems | [Acapellas](https://huggingface.co/Acapellas/htdemucs-6s-onnx/resolve/e8e4749475e44174b1e5235eb712762ecd89b6d8/htdemucs_6s.onnx) | 258,159,781 | `48f8e84945579f8ab340e083339e9221e03785dbe733a52c388200b6d3ca779a` | [Model card](https://huggingface.co/Acapellas/htdemucs-6s-onnx/blob/e8e4749475e44174b1e5235eb712762ecd89b6d8/README.md) declares MIT. |

The `stem_comparison` example uses the same model inference as playback but applies full-excerpt overlap-add, and emits a 12-second excerpt beginning at 22 seconds into the input. The mix and model stems are raw stereo little-endian float PCM at 44.1 kHz; the FFT vocals are at 48 kHz. Use `mel_band_roformer`, `htdemucs`, or `htdemucs6s` as the variant ID. To compare the actual playback path, pass an already-cut track and an existing output directory to `stem_playback_render`; it uses the app's progressive chunk writer and plays the cached output at the deck's 48 kHz rate.

```sh
cargo run -p musicos-desktop --no-default-features --example stem_comparison -- htdemucs MODEL.onnx ONNX_RUNTIME TRACK.wav OUTPUT_DIR
ffmpeg -f f32le -ar 44100 -ac 2 -i OUTPUT_DIR/vocals.f32 OUTPUT_DIR/vocals.wav
```
