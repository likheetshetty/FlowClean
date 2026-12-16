# FlowClean

A local Windows desktop app for repairing stationary, visible four-point sparkles and Veo wordmarks in photos and short videos you have permission to edit. The interface and media pipeline are written in Rust. A WGSL compute shader runs the repair on the graphics adapter shown in the app. No Python, account or upload is required.

## Using FlowClean

1. Open a photo or video, or drop one file into the window.
2. Check the green outline. The app compares the edges of several sparkle templates and a Veo template in all four corners. Videos use up to seven frames. Automatic matching can miss faint marks or select bright scenery.
3. Compare **Original** and **Repaired**. The two detail crops show the affected area. For video, the preview is a sample frame.
4. Drag a tight rectangle to correct a selection. **Remember this area** keeps one relative rectangle locally. Choose **Use saved** on other files with the same layout. **Auto scan** restores template matching.
5. Choose **Export**. The copy appears beside the original with a numbered suffix if needed. Use **Show in folder** to locate it.

## Formats and trade-offs

| Input | Output |
| --- | --- |
| PNG, JPEG, static WebP | 8-bit RGBA PNG |
| Standard constant-rate 8-bit SDR YUV420p MP4 | H.264 MP4 with copied audio |

The default video setting uses high-quality lossy encoding for player compatibility. The optional lossless profile may play audio without a picture in some players. NVIDIA adapters use NVENC, so the FFmpeg build and driver must support it. Other adapters use libx264 for encoding. Photo metadata, color profiles, orientation tags and video subtitles are not preserved. Avoid variable-rate, rotated, HDR and animated image sources.

Reverse alpha estimates the opacity of a white overlay from nearby pixels. Opaque areas use directional interpolation. Choose **Fill opaque mark** for a solid mark. Fine detail may be lost, especially with static or textured backgrounds. A single selection applies throughout a video. Invisible provenance signals are outside the scope of this tool.

## Build on Windows

Install stable Rust with the MSVC toolchain and Visual Studio C++ Build Tools. For video, place a compatible FFmpeg executable beside the built app or on PATH. The repository does not bundle FFmpeg or Windows fonts. The Veo text template uses Arial from the Windows Fonts folder when available. Sparkle detection works independently.

~~~powershell
cargo test --release --locked
cargo build --release --locked
.\target\release\flowclean.exe
~~~

The ignored local export test accepts a path in FLOWCLEAN_FIXTURE. It writes a new copy beside the chosen fixture and requires a graphics adapter. Saved selection coordinates live in the local application data folder under FlowClean/area.txt.

## License

MIT. FFmpeg and other dependencies retain their respective licenses. This independent project is unaffiliated with Google.
