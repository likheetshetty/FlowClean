<h1 align="center">FlowClean</h1>

<p align="center">Remove a corner sparkle or Veo wordmark from a photo or video, entirely on your PC.</p>

<p align="center">
  <a href="https://github.com/likheetshetty/FlowClean/releases/latest/download/FlowClean-windows-x64.zip"><img src="docs/images/download.svg" width="360" alt="Download FlowClean for Windows x64"></a>
</p>

<p align="center">
  Portable ZIP &nbsp;·&nbsp; FFmpeg included &nbsp;·&nbsp; <a href="https://github.com/likheetshetty/FlowClean/releases/latest">Release notes and checksums</a>
</p>

![FlowClean showing a detected four-point sparkle on a lake illustration, with the original and repaired detail side by side](docs/images/photo.png)

## First export

1. **Extract the ZIP** and open **FlowClean.exe**. Keep **ffmpeg.exe** beside it for video. The Windows build is unsigned.
2. Drop a file into the window. FlowClean checks all four corners and outlines its best match in green.
3. Switch between **Original** and **Repaired**. If the outline misses the mark, drag a tight box around it. For a solid logo, try **Fill opaque mark**.
4. Click **Export photo** or **Export video**. Look for a copy ending in ` - clean` beside your original, or click **Show in folder**.

Working through clips with the same layout? Click **Remember this area** once, then **Use saved** on the next file. FlowClean saves one rectangle relative to the frame size.

## Before and after

These are matching crops from two illustrated test scenes with simulated marks. The right column shows the actual GPU exports. Both used automatic detection.

| Original | Repaired |
| :--- | :--- |
| ![Four-point sparkle over reflected trees](docs/images/photo-before.png) | ![The same PNG crop after repair, with some smoothed detail](docs/images/photo-after.png) |
| ![Veo text over the water in an MP4 frame](docs/images/video-before.png) | ![The same MP4 frame after repair](docs/images/video-after.png) |

The first example shows where the repair softened the reflected trees. FlowClean estimates the opacity of a white mark and reverses the blend. Where the mark hides the scene completely, it fills in pixels from nearby detail.

## Video preview

![FlowClean showing the repaired video frame, the Veo detail comparison and compatible MP4 export settings](docs/images/video.png)

FlowClean samples up to seven frames to locate a stationary mark. The preview shows one frame, and the same selection applies to the whole clip. Moving logos and bright backgrounds can cause misses.

Leave **Lossless archive** off for everyday playback. Some players play only the audio of a lossless export.

| Open | Export |
| --- | --- |
| PNG, JPEG or static WebP | 8-bit RGBA PNG at the original dimensions |
| Constant-frame-rate, 8-bit SDR MP4 (YUV 4:2:0) | H.264 MP4 with the original audio copied |

Use a current graphics driver. The app shows which GPU runs the repair. NVIDIA video exports require NVENC. Other adapters use the CPU for video encoding.

<details>
<summary><strong>Format limits and local storage</strong></summary>

The default MP4 export uses high-quality lossy compression. Avoid HDR, variable-frame-rate, rotated and animated image sources. Photo metadata, color profiles, orientation tags and video subtitles are not preserved.

Saved coordinates live in `%LOCALAPPDATA%\FlowClean\area.txt`. Media stays on your computer. FlowClean works on visible marks only. Use it on media you have permission to edit.

</details>

<details>
<summary><strong>Build from source on Windows</strong></summary>

Install stable Rust with the MSVC toolchain and Visual Studio C++ Build Tools. Run these commands from the repository root.

~~~powershell
cargo test --release --locked
cargo build --release --locked
.\target\release\flowclean.exe
~~~

For video support, put FFmpeg beside the executable or on PATH. The source tree excludes FFmpeg and Windows fonts. The Veo template uses Arial when available. Sparkle detection works without it.

The optional GPU export test reads a local path from FLOWCLEAN_FIXTURE and writes a new file beside the fixture. To run it, use `cargo test --release --locked local_export -- --ignored`.

</details>

<details>
<summary><strong>Publish a Windows release</strong></summary>

1. Open [New release](https://github.com/likheetshetty/FlowClean/releases/new), choose a new version tag such as `v0.2.0` on a commit containing the workflow, and publish it. Pushing a tag alone does not start the build.
2. Follow the [Windows release workflow](https://github.com/likheetshetty/FlowClean/actions/workflows/windows-release.yml). It tests and builds on Windows x64, bundles a checksum-pinned FFmpeg, then uploads the versioned ZIP, **FlowClean-windows-x64.zip**, FFmpeg source and SHA256SUMS.txt.
3. Wait for the upload before sharing the release. If GitHub marks the release as latest before the build finishes, the download button can briefly be unavailable. The workflow compares the public download with the built ZIP for the latest release.

**Run workflow** creates a preview artifact without changing releases. To retry a failed upload, rerun the original release job. It replaces only the four generated assets on that same release. Keep release assets mutable while using this post-publication workflow.

</details>

[MIT license](LICENSE) · [Report an issue](https://github.com/likheetshetty/FlowClean/issues) · [Releases](https://github.com/likheetshetty/FlowClean/releases)

FlowClean is independent of Google. FFmpeg and other dependencies retain their own licenses.
