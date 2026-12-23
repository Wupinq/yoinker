<p align="center">
  <img src="docs/icon.png" alt="Yoinker" width="96" height="96" />
</p>

<h1 align="center">Yoinker</h1>

<p align="center">
  <b>Native Rust media downloader for Windows &amp; Android.</b><br/>
  No Electron. No WebView2. No ad-ridden web converters. Just paste a link and yoink it.
</p>

<p align="center">
  <img src="https://img.shields.io/badge/Built%20with-Rust-000000?style=flat-square&logo=rust&logoColor=white" alt="Rust" />
  <img src="https://img.shields.io/badge/GUI-Slint%20Software%20Renderer-141417?style=flat-square" alt="Slint" />
  <img src="https://img.shields.io/badge/RAM-~5%20MB%20Private-000000?style=flat-square" alt="RAM" />
  <img src="https://img.shields.io/badge/Platforms-Windows%20%7C%20Android-141417?style=flat-square" alt="Platforms" />
  <img src="https://img.shields.io/badge/License-MIT-000000?style=flat-square" alt="MIT License" />
</p>

<p align="center">
  <img src="docs/screenshot.png" alt="Yoinker Desktop UI" width="560" />
</p>

---

## Why Rust? Why Yoinker?

Most desktop downloaders wrap a full Chromium browser (Electron / WebView2) and burn **200–350 MB of RAM** just to sit idle waiting for a URL. Web downloaders (like y2mate clones) throttle speeds, break behind proxy bans, and bury every click under pop-up ads.

**Yoinker** is built natively in **Rust** using Slint's retained-mode **software renderer** — no GPU driver overhead, no browser engine, no async runtime bloat, and no external VC++ runtime DLLs (`+crt-static`).

| | Yoinker (Rust) | Typical Electron / WebView App |
| :--- | :--- | :--- |
| **Private RAM (idle)** | **~5.3 MB** | 180 – 350 MB |
| **Working Set** | **~18 MB** | 250 – 450 MB |
| **Idle CPU** | **0%** | 1 – 3% |
| **Startup Time** | Instant | 1 – 3s |
| **Ads / Tracking / Telemetry** | None (100% Open Source) | Common on web tools |

---

## Features

- **Zero Platform Pickers:** Paste any **YouTube**, **YouTube Shorts**, **TikTok**, **Instagram (Reels / Posts / Stories)**, **X**, **Reddit**, **Twitch**, **Vimeo**, or **SoundCloud** URL. Yoinker detects the source automatically as you type or paste.
- **Portrait-Aware Quality Detection:** Vertical `1080×1920` TikTok, Reels, and Shorts streams are evaluated by their short side so they show cleanly as `1080p` instead of breaking resolution filters.
- **Plays Everywhere (Movies & TV Fix):** Selecting **MP4** automatically prefers native **H.264 + AAC** streams. If a source only serves **HEVC** (common on TikTok) or **AV1/VP9** (common on YouTube Shorts / 4K), Yoinker inspects the output with `ffprobe` and converts it cleanly to **H.264 (`yuv420p`) + AAC** with `+faststart` so Windows Movies & TV, Media Player, Discord, WhatsApp, and iOS QuickTime play both video and audio natively. Pick **MKV** when you want raw untouched streams.
- **Video & Audio Modes:** Download `MP4` / `MKV` or extract high-quality audio (`MP3`, `M4A`, `Opus`, `WAV`).
- **Direct Stream URL:** Copy the resolved direct media stream URL in one click for external players like VLC or mpv.
- **OLED Monochrome Design:** Pitch-black `#000000` canvas, pure white typography using embedded **Inter** fonts, and native Windows 11 dark titlebar styling (`DwmSetWindowAttribute`).
- **Android Companion App:** Mobile-first monochrome Android APK with **embedded `yt-dlp` + `FFmpeg`** (no Termux or external setup), **Share Sheet** support (`Share → Yoinker` straight from TikTok, Instagram, or YouTube), and direct **MediaStore** saving into `Movies/Yoinker` and `Music/Yoinker`.

---

## Downloads

Grab the latest builds from the [**Releases**](https://github.com/Wupinq/yoinker/releases/latest) page:

- **Windows Setup (`Yoinker-Setup.exe`)** — Standard Windows installer with Start Menu / optional Desktop shortcut and clean uninstaller (no admin privileges required).
- **Windows Portable (`Yoinker-Windows-Portable.zip`)** — Self-contained folder with `Yoinker.exe`, `yt-dlp.exe`, `ffmpeg.exe`, and `ffprobe.exe`. Extract and run anywhere.
- **Android (`Yoinker-Android.apk`)** — Standalone APK with embedded `yt-dlp` and `FFmpeg` runtime (`Android 8.0+`, `arm64-v8a` & `armeabi-v7a`).

---

## Building from Source

### Desktop (Windows / Rust)

**Requirements:** [Rust](https://rustup.rs/) (edition 2024 / 1.95+), `yt-dlp`, `ffmpeg`, `ffprobe` (in `PATH` or placed next to `Yoinker.exe`).

```bash
git clone https://github.com/Wupinq/yoinker.git
cd yoinker
cargo build --release
```

The optimized static-CRT binary is output to `target/release/Yoinker.exe`.

To compile the Windows Setup installer (requires [Inno Setup 6](https://jrsoftware.org/isinfo.php)):

```bash
iscc installer/yoinker.iss
```

### Android (Kotlin / Gradle)

**Requirements:** JDK 17+, Android SDK (`compileSdk 35`), Gradle 9+.

```bash
cd android
gradle assembleRelease
```

The APK is output to `android/app/build/outputs/apk/release/`.

---

## Project Structure

```text
Yoinker/
├── .cargo/config.toml      # Static CRT config for zero VC++ DLL dependencies
├── assets/                 # Embedded Inter fonts & Yoinker Top Grab icons (.png / .ico)
├── src/
│   ├── main.rs             # Slint event loop, state management & background worker threads
│   ├── ytdlp.rs            # Platform auto-detection, yt-dlp runner, ffprobe & H.264 guard
│   └── win32.rs            # Native Windows 11 pitch-black DWM titlebar styling
├── ui/
│   └── app.slint           # Pure monochrome declarative Slint UI
├── installer/
│   └── yoinker.iss         # Inno Setup 6 Windows installer script
└── android/                # Native mobile-first Android app with embedded yt-dlp + FFmpeg
```

---

## Open Source & Credits

Powered by:
- [Slint](https://slint.dev/) — Lightweight declarative Rust GUI toolkit
- [yt-dlp](https://github.com/yt-dlp/yt-dlp) — Media extraction engine
- [FFmpeg](https://ffmpeg.org/) — Muxing, audio extraction, and H.264 compatibility transcoding
- [youtubedl-android](https://github.com/junkfood02/youtubedl-android) — Embedded Android runtime for `yt-dlp` & `FFmpeg`
- [Inter](https://rsms.me/inter/) — Clean geometric sans-serif typeface

## License

Licensed under the [MIT License](LICENSE).
