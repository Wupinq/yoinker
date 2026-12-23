use serde::Deserialize;
use std::collections::BTreeMap;
use std::io::{BufRead, BufReader};
use std::path::{Path, PathBuf};
use std::process::{Child, Command, Stdio};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};

#[cfg(windows)]
use std::os::windows::process::CommandExt;

#[cfg(windows)]
const CREATE_NO_WINDOW: u32 = 0x0800_0000;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Platform {
    Unknown,
    YouTube,
    YouTubeShorts,
    TikTok,
    Instagram,
    X,
    Reddit,
    Twitch,
    Vimeo,
    SoundCloud,
    Other,
}

/// Automatically detects the media source from any pasted/typed URL — zero manual toggles needed.
pub fn detect_platform(raw_url: &str) -> (Platform, String) {
    let s = raw_url.trim();
    if s.is_empty() {
        return (Platform::Unknown, String::new());
    }

    let without_scheme = s
        .strip_prefix("https://")
        .or_else(|| s.strip_prefix("http://"))
        .unwrap_or(s);

    // Must look like a URL/domain
    if !without_scheme.contains('.') {
        return (Platform::Unknown, String::new());
    }

    let (host_port, path) = match without_scheme.find('/') {
        Some(idx) => (&without_scheme[..idx], &without_scheme[idx..]),
        None => (without_scheme, ""),
    };

    let host_lower = host_port
        .split(':')
        .next()
        .unwrap_or("")
        .to_ascii_lowercase();
    let host = host_lower
        .strip_prefix("www.")
        .or_else(|| host_lower.strip_prefix("m."))
        .or_else(|| host_lower.strip_prefix("mobile."))
        .unwrap_or(&host_lower);

    let path_lower = path.to_ascii_lowercase();

    if host == "youtu.be" || host == "youtube.com" || host.ends_with(".youtube.com") {
        if path_lower.starts_with("/shorts/") {
            return (Platform::YouTubeShorts, "YouTube Shorts".to_string());
        }
        return (Platform::YouTube, "YouTube".to_string());
    }

    if host == "tiktok.com" || host.ends_with(".tiktok.com") {
        return (Platform::TikTok, "TikTok".to_string());
    }

    if host == "instagram.com" || host.ends_with(".instagram.com") || host == "instagr.am" {
        if path_lower.starts_with("/reel/") || path_lower.starts_with("/reels/") {
            return (Platform::Instagram, "Instagram Reel".to_string());
        }
        if path_lower.starts_with("/stories/") {
            return (Platform::Instagram, "Instagram Story".to_string());
        }
        return (Platform::Instagram, "Instagram".to_string());
    }

    if host == "x.com"
        || host == "twitter.com"
        || host.ends_with(".twitter.com")
        || host == "vxtwitter.com"
        || host == "fxtwitter.com"
    {
        return (Platform::X, "X".to_string());
    }

    if host == "reddit.com" || host.ends_with(".reddit.com") || host == "redd.it" {
        return (Platform::Reddit, "Reddit".to_string());
    }

    if host == "twitch.tv" || host.ends_with(".twitch.tv") {
        return (Platform::Twitch, "Twitch".to_string());
    }

    if host == "vimeo.com" || host.ends_with(".vimeo.com") {
        return (Platform::Vimeo, "Vimeo".to_string());
    }

    if host == "soundcloud.com" || host.ends_with(".soundcloud.com") {
        return (Platform::SoundCloud, "SoundCloud".to_string());
    }

    if s.starts_with("http://") || s.starts_with("https://") {
        let label = host.to_string();
        if !label.is_empty() {
            return (Platform::Other, label);
        }
    }

    (Platform::Unknown, String::new())
}

#[derive(Debug, Clone)]
pub struct ToolStatus {
    pub ytdlp_path: Option<PathBuf>,
    pub ffmpeg_path: Option<PathBuf>,
    pub ffprobe_path: Option<PathBuf>,
}

#[derive(Debug, Clone)]
pub struct QualityOption {
    pub label: String,
    pub height: u32, // 0 means "Best"
    pub detail: String,
}

#[derive(Debug, Clone)]
pub struct VideoInfo {
    pub url: String,
    pub title: String,
    pub channel: String,
    pub duration_text: String,
    pub views_text: String,
    pub platform: String,
    pub stream_url: String,
    pub qualities: Vec<QualityOption>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum MediaMode {
    Video,
    Audio,
}

#[derive(Debug, Clone)]
pub struct DownloadRequest {
    pub url: String,
    pub output_dir: PathBuf,
    pub mode: MediaMode,
    pub video_height: u32,       // 0 = best available
    pub video_container: String, // "mp4" or "mkv"
    pub audio_format: String,    // "mp3", "m4a", "opus", "wav"
}

#[derive(Debug, Clone)]
pub enum DownloadEvent {
    Progress {
        percent: f32,
        speed: String,
        downloaded: String,
        total: String,
        eta: String,
        stage: String,
    },
    PostProcess {
        stage: String,
    },
    Finished {
        file_path: String,
        file_size: String,
    },
    Cancelled,
    Error(String),
}

#[derive(Default)]
pub struct CancelHandle {
    cancelled: AtomicBool,
    child_pid: Mutex<Option<u32>>,
}

impl CancelHandle {
    pub fn new() -> Arc<Self> {
        Arc::new(Self::default())
    }

    pub fn set_pid(&self, pid: Option<u32>) {
        if let Ok(mut guard) = self.child_pid.lock() {
            *guard = pid;
        }
    }

    pub fn is_cancelled(&self) -> bool {
        self.cancelled.load(Ordering::SeqCst)
    }

    pub fn cancel(&self) {
        self.cancelled.store(true, Ordering::SeqCst);
        let pid = self.child_pid.lock().ok().and_then(|g| *g);
        if let Some(pid) = pid {
            kill_process_tree(pid);
        }
    }
}

fn new_hidden_command(program: &Path) -> Command {
    let mut cmd = Command::new(program);
    cmd.env("PYTHONUTF8", "1");
    cmd.env("PYTHONIOENCODING", "utf-8");
    #[cfg(windows)]
    {
        cmd.creation_flags(CREATE_NO_WINDOW);
    }
    cmd
}

pub fn kill_process_tree(pid: u32) {
    #[cfg(windows)]
    {
        let mut cmd = Command::new("taskkill");
        cmd.args(["/F", "/T", "/PID", &pid.to_string()])
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .creation_flags(CREATE_NO_WINDOW);
        let _ = cmd.status();
    }
    #[cfg(not(windows))]
    {
        let _ = Command::new("kill")
            .args(["-9", &pid.to_string()])
            .status();
    }
}

fn find_executable(name: &str) -> Option<PathBuf> {
    let exe_name = if cfg!(windows) {
        format!("{name}.exe")
    } else {
        name.to_string()
    };

    if let Ok(curr) = std::env::current_exe() {
        if let Some(dir) = curr.parent() {
            let local = dir.join(&exe_name);
            if local.is_file() {
                return Some(local);
            }
        }
    }

    if let Ok(paths) = std::env::var("PATH") {
        for dir in std::env::split_paths(&paths) {
            let candidate = dir.join(&exe_name);
            if candidate.is_file() {
                return Some(candidate);
            }
        }
    }

    None
}

pub fn detect_tools() -> ToolStatus {
    let ytdlp_path = find_executable("yt-dlp");
    let ffmpeg_path = find_executable("ffmpeg");
    let ffprobe_path = find_executable("ffprobe").or_else(|| {
        ffmpeg_path.as_ref().and_then(|ff| {
            let sibling = ff.with_file_name(if cfg!(windows) {
                "ffprobe.exe"
            } else {
                "ffprobe"
            });
            sibling.is_file().then_some(sibling)
        })
    });

    ToolStatus {
        ytdlp_path,
        ffmpeg_path,
        ffprobe_path,
    }
}

pub fn default_download_dir() -> PathBuf {
    if let Ok(profile) = std::env::var("USERPROFILE") {
        let dl = PathBuf::from(&profile).join("Downloads");
        if dl.is_dir() {
            return dl;
        }
        return PathBuf::from(profile);
    }
    if let Ok(home) = std::env::var("HOME") {
        let dl = PathBuf::from(&home).join("Downloads");
        if dl.is_dir() {
            return dl;
        }
        return PathBuf::from(home);
    }
    std::env::current_dir().unwrap_or_else(|_| PathBuf::from("."))
}

pub fn open_folder(dir: &Path) {
    #[cfg(windows)]
    {
        let _ = Command::new("explorer.exe").arg(dir).spawn();
    }
}

pub fn reveal_file_in_explorer(file_path: &str) {
    #[cfg(windows)]
    {
        let p = Path::new(file_path);
        if p.exists() {
            let arg = format!("/select,{}", p.display());
            let _ = Command::new("explorer.exe").arg(arg).spawn();
        } else if let Some(parent) = p.parent() {
            open_folder(parent);
        }
    }
}

#[derive(Deserialize)]
struct RawInfo {
    title: Option<String>,
    uploader: Option<String>,
    channel: Option<String>,
    duration: Option<f64>,
    view_count: Option<u64>,
    extractor_key: Option<String>,
    url: Option<String>,
    width: Option<u32>,
    height: Option<u32>,
    formats: Option<Vec<RawFormat>>,
}

#[derive(Deserialize)]
struct RawFormat {
    url: Option<String>,
    vcodec: Option<String>,
    acodec: Option<String>,
    width: Option<u32>,
    height: Option<u32>,
    fps: Option<f64>,
    filesize: Option<u64>,
    filesize_approx: Option<u64>,
    tbr: Option<f64>,
}

fn friendly_error(stderr: &str, platform: Platform) -> String {
    let raw = stderr
        .lines()
        .rev()
        .find(|l| !l.trim().is_empty())
        .unwrap_or("Could not fetch media.")
        .trim()
        .trim_start_matches("ERROR:")
        .trim();

    let lower = raw.to_ascii_lowercase();
    if platform == Platform::Instagram
        && (lower.contains("login required")
            || lower.contains("empty media response")
            || lower.contains("rate-limit")
            || lower.contains("cookies"))
    {
        return "Instagram requires login or rate-limited this post.".to_string();
    }
    if platform == Platform::TikTok && lower.contains("private") {
        return "This TikTok video is private.".to_string();
    }
    raw.to_string()
}

pub fn analyze_url(tools: &ToolStatus, url: &str) -> Result<VideoInfo, String> {
    let ytdlp = tools
        .ytdlp_path
        .as_ref()
        .ok_or_else(|| "yt-dlp not found in PATH.".to_string())?;

    let (detected_plat, detected_label) = detect_platform(url);

    let output = new_hidden_command(ytdlp)
        .args([
            "--dump-single-json",
            "--no-playlist",
            "--no-warnings",
            "--skip-download",
            url,
        ])
        .output()
        .map_err(|e| format!("Failed to run yt-dlp: {e}"))?;

    if !output.status.success() {
        let stderr = String::from_utf8_lossy(&output.stderr);
        return Err(friendly_error(&stderr, detected_plat));
    }

    let raw: RawInfo = serde_json::from_slice(&output.stdout)
        .map_err(|e| format!("Invalid metadata response: {e}"))?;

    let title = raw
        .title
        .filter(|s| !s.trim().is_empty())
        .unwrap_or_else(|| "Untitled".to_string());
    let channel = raw
        .channel
        .or(raw.uploader)
        .filter(|s| !s.trim().is_empty())
        .unwrap_or_else(|| "Unknown".to_string());
    let duration_text = raw
        .duration
        .map(format_duration)
        .unwrap_or_else(|| "Live".to_string());
    let views_text = raw
        .view_count
        .map(format_views)
        .unwrap_or_default();
    let platform = if !detected_label.is_empty() {
        detected_label
    } else {
        raw.extractor_key.unwrap_or_else(|| "Web".to_string())
    };

    let formats = raw.formats.unwrap_or_default();

    let best_audio_bytes: u64 = formats
        .iter()
        .filter(|f| {
            let v = f.vcodec.as_deref().unwrap_or("none");
            let a = f.acodec.as_deref().unwrap_or("none");
            v == "none" && a != "none"
        })
        .filter_map(|f| f.filesize.or(f.filesize_approx))
        .max()
        .unwrap_or(0);

    let best_combined_url = formats
        .iter()
        .filter(|f| {
            let v = f.vcodec.as_deref().unwrap_or("none");
            let a = f.acodec.as_deref().unwrap_or("none");
            v != "none" && a != "none" && f.url.is_some()
        })
        .max_by(|a, b| {
            effective_res(a.width, a.height)
                .cmp(&effective_res(b.width, b.height))
                .then_with(|| {
                    a.tbr
                        .unwrap_or(0.0)
                        .partial_cmp(&b.tbr.unwrap_or(0.0))
                        .unwrap_or(std::cmp::Ordering::Equal)
                })
        })
        .and_then(|f| f.url.clone())
        .or(raw.url)
        .unwrap_or_default();

    // Group video streams by short-side resolution so portrait TikTok/Reels/Shorts (1080x1920) show as 1080p
    let mut by_res: BTreeMap<u32, (u64, u32, String, bool)> = BTreeMap::new();
    for f in &formats {
        let v = f.vcodec.as_deref().unwrap_or("none");
        if v == "none" {
            continue;
        }
        let res = effective_res(f.width, f.height);
        if res < 144 {
            continue;
        }
        let bucket = normalize_height(res);
        let size = f.filesize.or(f.filesize_approx).unwrap_or(0);
        let fps = f.fps.unwrap_or(0.0).round() as u32;
        let codec = short_codec(v);
        let has_audio = f.acodec.as_deref().unwrap_or("none") != "none";

        let entry = by_res
            .entry(bucket)
            .or_insert((0, 0, String::new(), has_audio));
        let prefer = size > entry.0
            || (size == entry.0 && fps > entry.1)
            || (entry.2.is_empty() && !codec.is_empty());
        if prefer {
            *entry = (size, fps, codec, has_audio);
        }
    }

    // Some single-stream Instagram/TikTok responses expose top-level dimensions only
    if by_res.is_empty() {
        let top_res = effective_res(raw.width, raw.height);
        if top_res >= 144 {
            let bucket = normalize_height(top_res);
            by_res.insert(bucket, (0, 0, String::new(), true));
        }
    }

    let mut qualities = Vec::new();
    let max_entry = by_res.values().max_by_key(|(s, _, _, _)| *s);
    let best_detail = match max_entry {
        Some((size, _, _, has_audio)) if *size > 0 => {
            let total = if *has_audio {
                *size
            } else {
                *size + best_audio_bytes
            };
            format!("Highest available • ~{}", format_bytes(total))
        }
        _ => "Highest available".to_string(),
    };
    qualities.push(QualityOption {
        label: "Best".to_string(),
        height: 0,
        detail: best_detail,
    });

    for (h, (size, fps, codec, has_audio)) in by_res.into_iter().rev() {
        let label = match h {
            2160 => "4K".to_string(),
            1440 => "1440p".to_string(),
            _ => format!("{h}p"),
        };
        let mut parts = Vec::new();
        if fps >= 50 {
            parts.push(format!("{fps} fps"));
        }
        if !codec.is_empty() {
            parts.push(codec);
        }
        if size > 0 {
            let total = if has_audio {
                size
            } else {
                size + best_audio_bytes
            };
            parts.push(format!("~{}", format_bytes(total)));
        }
        let detail = if parts.is_empty() {
            format!("{h}p")
        } else {
            parts.join(" • ")
        };
        qualities.push(QualityOption {
            label,
            height: h,
            detail,
        });
    }

    if qualities.len() == 1 {
        for (label, h) in [("1080p", 1080), ("720p", 720), ("480p", 480), ("360p", 360)] {
            qualities.push(QualityOption {
                label: label.to_string(),
                height: h,
                detail: format!("{h}p"),
            });
        }
    }

    Ok(VideoInfo {
        url: url.to_string(),
        title,
        channel,
        duration_text,
        views_text,
        platform,
        stream_url: best_combined_url,
        qualities,
    })
}

pub fn run_download<F>(
    tools: &ToolStatus,
    req: &DownloadRequest,
    cancel: Arc<CancelHandle>,
    mut on_event: F,
) where
    F: FnMut(DownloadEvent),
{
    let Some(ytdlp) = tools.ytdlp_path.as_ref() else {
        on_event(DownloadEvent::Error("yt-dlp not found.".to_string()));
        return;
    };

    if let Err(e) = std::fs::create_dir_all(&req.output_dir) {
        on_event(DownloadEvent::Error(format!(
            "Could not create output folder: {e}"
        )));
        return;
    }

    let (platform, _) = detect_platform(&req.url);
    let output_template = req.output_dir.join("%(title,id).140B.%(ext)s");
    let mut cmd = new_hidden_command(ytdlp);

    if let Some(ffmpeg) = &tools.ffmpeg_path {
        if let Some(parent) = ffmpeg.parent() {
            cmd.arg("--ffmpeg-location").arg(parent);
        }
    }

    cmd.args([
        "--no-playlist",
        "--newline",
        "--progress",
        "--no-warnings",
        "--no-simulate",
        "--windows-filenames",
        "--progress-template",
        "download:PROG|%(progress._percent_str)s|%(progress._speed_str)s|%(progress._total_bytes_str,progress._total_bytes_estimate_str)s|%(progress._downloaded_bytes_str)s|%(progress._eta_str)s|%(progress.status)s",
        "--progress-template",
        "postprocess:POST|%(progress.status)s|%(progress.postprocessor)s",
        "--print",
        "after_move:FINAL_FILE|%(filepath)s",
    ]);

    cmd.arg("-o").arg(&output_template);

    match req.mode {
        MediaMode::Video => {
            let container = if req.video_container == "mkv" {
                "mkv"
            } else {
                "mp4"
            };

            // For MP4, prefer native H.264 (avc/h264) + AAC (mp4a/aac) so files play natively in
            // Windows Movies & TV, Media Player, QuickTime, Discord, WhatsApp, etc. without re-encoding.
            let h264_mp4_fmt = "bestvideo[vcodec~='^(avc|h264)']+bestaudio[acodec~='^(mp4a|aac)']/best[vcodec~='^(avc|h264)'][acodec~='^(mp4a|aac)']/bestvideo[vcodec~='^(avc|h264)']+bestaudio/best[vcodec~='^(avc|h264)']/bestvideo+bestaudio/best";

            if req.video_height == 0 {
                if container == "mp4" {
                    cmd.args([
                        "-S",
                        "vcodec:h264,acodec:aac,ext:mp4:m4a",
                        "-f",
                        h264_mp4_fmt,
                        "--merge-output-format",
                        "mp4",
                    ]);
                } else {
                    cmd.args([
                        "-f",
                        "bestvideo+bestaudio/best",
                        "--merge-output-format",
                        "mkv",
                    ]);
                }
            } else {
                let h = req.video_height;
                if container == "mp4" && h <= 1080 {
                    let sort_spec = format!("res:{h},vcodec:h264,acodec:aac,ext:mp4:m4a");
                    cmd.args([
                        "-S",
                        &sort_spec,
                        "-f",
                        h264_mp4_fmt,
                        "--merge-output-format",
                        "mp4",
                    ]);
                } else if container == "mp4" {
                    // 1440p / 4K on YouTube are VP9/AV1 only; fetch native high-res then transcode below if needed
                    let sort_spec = format!("res:{h},acodec:aac,ext:mp4:m4a");
                    cmd.args([
                        "-S",
                        &sort_spec,
                        "-f",
                        "bestvideo+bestaudio/best",
                        "--merge-output-format",
                        "mp4",
                    ]);
                } else {
                    let sort_spec = format!("res:{h}");
                    cmd.args([
                        "-S",
                        &sort_spec,
                        "-f",
                        "bestvideo+bestaudio/best",
                        "--merge-output-format",
                        "mkv",
                    ]);
                }
            }
        }
        MediaMode::Audio => {
            let afmt = match req.audio_format.as_str() {
                "m4a" => "m4a",
                "opus" => "opus",
                "wav" => "wav",
                _ => "mp3",
            };
            let selector = if afmt == "m4a" {
                "bestaudio[ext=m4a]/bestaudio/best"
            } else {
                "bestaudio/best"
            };
            cmd.args([
                "-f",
                selector,
                "-x",
                "--audio-format",
                afmt,
                "--audio-quality",
                "0",
            ]);
        }
    }

    cmd.arg(&req.url)
        .stdout(Stdio::piped())
        .stderr(Stdio::piped());

    let mut child: Child = match cmd.spawn() {
        Ok(c) => c,
        Err(e) => {
            on_event(DownloadEvent::Error(format!(
                "Failed to start download: {e}"
            )));
            return;
        }
    };

    cancel.set_pid(Some(child.id()));

    let stderr = child.stderr.take();
    let stderr_handle = std::thread::spawn(move || {
        let mut all_err = String::new();
        if let Some(err) = stderr {
            let reader = BufReader::new(err);
            for line in reader.lines().map_while(Result::ok) {
                let trimmed = line.trim();
                if !trimmed.is_empty() {
                    if !all_err.is_empty() {
                        all_err.push('\n');
                    }
                    all_err.push_str(trimmed);
                }
            }
        }
        all_err
    });

    let mut final_file = String::new();
    let mut stream_index: u32 = 0;
    let mut saw_finished_stream = false;

    if let Some(stdout) = child.stdout.take() {
        let reader = BufReader::new(stdout);
        for line in reader.lines().map_while(Result::ok) {
            if cancel.is_cancelled() {
                break;
            }
            let trimmed = line.trim();
            if let Some(rest) = trimmed.strip_prefix("PROG|") {
                let parts: Vec<&str> = rest.split('|').collect();
                if parts.len() >= 6 {
                    let pct = parse_percent(parts[0]);
                    let speed = clean_metric(parts[1]);
                    let total = clean_metric(parts[2]);
                    let mut downloaded = clean_metric(parts[3]);
                    let eta = clean_metric(parts[4]);
                    let status = parts[5].trim();

                    if status == "finished" {
                        if downloaded == "—" {
                            downloaded = total.clone();
                        }
                        saw_finished_stream = true;
                        stream_index += 1;
                    } else if saw_finished_stream && pct < 99.0 {
                        saw_finished_stream = false;
                    }

                    let stage = match (req.mode, stream_index) {
                        (MediaMode::Video, 0) => "Yoinking video".to_string(),
                        (MediaMode::Video, _) => "Yoinking audio".to_string(),
                        (MediaMode::Audio, _) => "Yoinking audio".to_string(),
                    };

                    on_event(DownloadEvent::Progress {
                        percent: pct.clamp(0.0, 100.0),
                        speed,
                        downloaded,
                        total,
                        eta,
                        stage,
                    });
                }
            } else if let Some(rest) = trimmed.strip_prefix("POST|") {
                let parts: Vec<&str> = rest.split('|').collect();
                let pp = parts.get(1).copied().unwrap_or("");
                let stage = if pp.contains("Merger") {
                    "Muxing streams...".to_string()
                } else if pp.contains("ExtractAudio") {
                    "Converting audio...".to_string()
                } else {
                    "Finalizing...".to_string()
                };
                on_event(DownloadEvent::PostProcess { stage });
            } else if let Some(rest) = trimmed.strip_prefix("FINAL_FILE|") {
                let p = rest.trim();
                if !p.is_empty() {
                    final_file = p.to_string();
                }
            }
        }
    }

    let status = child.wait();
    cancel.set_pid(None);
    let last_stderr = stderr_handle.join().unwrap_or_default();

    if cancel.is_cancelled() {
        on_event(DownloadEvent::Cancelled);
        return;
    }

    match status {
        Ok(s) if s.success() => {
            // Safety net for MP4: if the source only had AV1/HEVC/VP9 or Opus audio (which Windows
            // Movies & TV plays as audio-only), automatically transcode to universal H.264 + AAC MP4.
            if req.mode == MediaMode::Video
                && req.video_container != "mkv"
                && !final_file.is_empty()
            {
                if let Err(err) = ensure_compatible_mp4(
                    tools,
                    Path::new(&final_file),
                    &cancel,
                    &mut on_event,
                ) {
                    if cancel.is_cancelled() {
                        on_event(DownloadEvent::Cancelled);
                        return;
                    }
                    // Non-fatal fallback: keep downloaded file if transcode failed unexpectedly,
                    // or report only when file vanished.
                    if !Path::new(&final_file).exists() {
                        on_event(DownloadEvent::Error(err));
                        return;
                    }
                }
            }

            let file_size = if !final_file.is_empty() {
                std::fs::metadata(&final_file)
                    .map(|m| format_bytes(m.len()))
                    .unwrap_or_else(|_| "—".to_string())
            } else {
                "—".to_string()
            };
            on_event(DownloadEvent::Finished {
                file_path: final_file,
                file_size,
            });
        }
        Ok(_) => {
            let msg = friendly_error(&last_stderr, platform);
            on_event(DownloadEvent::Error(if msg.is_empty() {
                "Download failed.".to_string()
            } else {
                msg
            }));
        }
        Err(e) => {
            on_event(DownloadEvent::Error(format!("Process error: {e}")));
        }
    }
}

/// Probes an MP4 file and transcodes only incompatible streams (AV1/HEVC/VP9 video or Opus audio)
/// into H.264 (yuv420p) + AAC so Windows Movies & TV plays video and audio natively.
fn ensure_compatible_mp4<F>(
    tools: &ToolStatus,
    file_path: &Path,
    cancel: &Arc<CancelHandle>,
    on_event: &mut F,
) -> Result<(), String>
where
    F: FnMut(DownloadEvent),
{
    let (Some(ffprobe), Some(ffmpeg)) = (tools.ffprobe_path.as_ref(), tools.ffmpeg_path.as_ref())
    else {
        return Ok(());
    };

    #[derive(Deserialize)]
    struct ProbeOut {
        streams: Option<Vec<ProbeStream>>,
    }
    #[derive(Deserialize)]
    struct ProbeStream {
        codec_type: Option<String>,
        codec_name: Option<String>,
        pix_fmt: Option<String>,
    }

    let probe = new_hidden_command(ffprobe)
        .args([
            "-v",
            "error",
            "-show_entries",
            "stream=codec_type,codec_name,pix_fmt",
            "-of",
            "json",
        ])
        .arg(file_path)
        .output()
        .map_err(|e| format!("ffprobe failed: {e}"))?;

    if !probe.status.success() {
        return Ok(());
    }

    let parsed: ProbeOut = match serde_json::from_slice(&probe.stdout) {
        Ok(p) => p,
        Err(_) => return Ok(()),
    };

    let mut video_codec = String::new();
    let mut video_pix_fmt = String::new();
    let mut audio_codec = String::new();

    for st in parsed.streams.unwrap_or_default() {
        match st.codec_type.as_deref() {
            Some("video") if video_codec.is_empty() => {
                video_codec = st.codec_name.unwrap_or_default().to_ascii_lowercase();
                video_pix_fmt = st.pix_fmt.unwrap_or_default().to_ascii_lowercase();
            }
            Some("audio") if audio_codec.is_empty() => {
                audio_codec = st.codec_name.unwrap_or_default().to_ascii_lowercase();
            }
            _ => {}
        }
    }

    let video_ok = video_codec.is_empty()
        || (video_codec == "h264"
            && (video_pix_fmt.is_empty()
                || video_pix_fmt == "yuv420p"
                || video_pix_fmt == "yuvj420p"));
    let audio_ok = audio_codec.is_empty() || audio_codec == "aac" || audio_codec == "mp3";

    if video_ok && audio_ok {
        return Ok(());
    }

    on_event(DownloadEvent::PostProcess {
        stage: if !video_ok {
            "Converting to H.264 MP4...".to_string()
        } else {
            "Converting audio to AAC...".to_string()
        },
    });

    let tmp_path = file_path.with_extension("yoinker_compat.mp4");
    let mut cmd = new_hidden_command(ffmpeg);
    cmd.arg("-y").arg("-i").arg(file_path);

    if video_ok {
        cmd.args(["-c:v", "copy"]);
    } else {
        cmd.args([
            "-c:v",
            "libx264",
            "-preset",
            "fast",
            "-crf",
            "19",
            "-pix_fmt",
            "yuv420p",
        ]);
    }

    if audio_ok {
        cmd.args(["-c:a", "copy"]);
    } else {
        cmd.args(["-c:a", "aac", "-b:a", "192k"]);
    }

    cmd.args(["-movflags", "+faststart"])
        .arg(&tmp_path)
        .stdout(Stdio::null())
        .stderr(Stdio::null());

    let mut child = cmd.spawn().map_err(|e| format!("ffmpeg failed: {e}"))?;
    cancel.set_pid(Some(child.id()));
    let res = child.wait();
    cancel.set_pid(None);

    if cancel.is_cancelled() {
        let _ = std::fs::remove_file(&tmp_path);
        return Err("Cancelled".to_string());
    }

    match res {
        Ok(s) if s.success() && tmp_path.is_file() => {
            if std::fs::remove_file(file_path).is_ok() {
                if let Err(e) = std::fs::rename(&tmp_path, file_path) {
                    return Err(format!("Failed to finalize MP4: {e}"));
                }
            } else {
                let _ = std::fs::remove_file(&tmp_path);
            }
            Ok(())
        }
        _ => {
            let _ = std::fs::remove_file(&tmp_path);
            Err("MP4 compatibility conversion failed.".to_string())
        }
    }
}

fn effective_res(width: Option<u32>, height: Option<u32>) -> u32 {
    match (width, height) {
        (Some(w), Some(h)) if w > 0 && h > 0 => w.min(h),
        (_, Some(h)) => h,
        (Some(w), None) => w,
        (None, None) => 0,
    }
}

fn normalize_height(h: u32) -> u32 {
    match h {
        2000..=2300 => 2160,
        1300..=1550 => 1440,
        1000..=1150 => 1080,
        680..=780 => 720,
        520..=600 => 540,
        440..=519 => 480,
        320..=400 => 360,
        220..=270 => 240,
        140..=180 => 144,
        other => other,
    }
}

fn short_codec(vcodec: &str) -> String {
    let lower = vcodec.to_ascii_lowercase();
    if lower.starts_with("av01") {
        "AV1".to_string()
    } else if lower.starts_with("vp9") || lower.starts_with("vp09") {
        "VP9".to_string()
    } else if lower.starts_with("avc") || lower.starts_with("h264") {
        "H.264".to_string()
    } else if lower.starts_with("hev") || lower.starts_with("hvc") || lower.starts_with("bytevc1") {
        "HEVC".to_string()
    } else {
        String::new()
    }
}

fn parse_percent(s: &str) -> f32 {
    s.trim()
        .trim_end_matches('%')
        .trim()
        .parse::<f32>()
        .unwrap_or(0.0)
}

fn clean_metric(s: &str) -> String {
    let t = s.trim();
    if t.is_empty()
        || t.eq_ignore_ascii_case("na")
        || t.eq_ignore_ascii_case("unknown")
        || t == "N/A"
    {
        "—".to_string()
    } else {
        t.to_string()
    }
}

pub fn format_duration(secs_f: f64) -> String {
    let total = secs_f.round() as u64;
    let h = total / 3600;
    let m = (total % 3600) / 60;
    let s = total % 60;
    if h > 0 {
        format!("{h}:{m:02}:{s:02}")
    } else {
        format!("{m}:{s:02}")
    }
}

pub fn format_views(v: u64) -> String {
    if v >= 1_000_000_000 {
        format!("{:.1}B views", v as f64 / 1_000_000_000.0)
    } else if v >= 1_000_000 {
        format!("{:.1}M views", v as f64 / 1_000_000.0)
    } else if v >= 1_000 {
        format!("{:.1}K views", v as f64 / 1_000.0)
    } else {
        format!("{v} views")
    }
}

pub fn format_bytes(bytes: u64) -> String {
    const KB: f64 = 1024.0;
    const MB: f64 = KB * 1024.0;
    const GB: f64 = MB * 1024.0;
    let b = bytes as f64;
    if b >= GB {
        format!("{:.2} GB", b / GB)
    } else if b >= MB {
        format!("{:.1} MB", b / MB)
    } else if b >= KB {
        format!("{:.0} KB", b / KB)
    } else {
        format!("{bytes} B")
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn detects_major_platforms_automatically() {
        assert_eq!(
            detect_platform("https://www.youtube.com/watch?v=dQw4w9WgXcQ"),
            (Platform::YouTube, "YouTube".to_string())
        );
        assert_eq!(
            detect_platform("https://youtu.be/dQw4w9WgXcQ"),
            (Platform::YouTube, "YouTube".to_string())
        );
        assert_eq!(
            detect_platform("https://www.youtube.com/shorts/abc123"),
            (Platform::YouTubeShorts, "YouTube Shorts".to_string())
        );
        assert_eq!(
            detect_platform("https://www.tiktok.com/@user/video/71234567890"),
            (Platform::TikTok, "TikTok".to_string())
        );
        assert_eq!(
            detect_platform("https://vm.tiktok.com/ZM8xxxxxx/"),
            (Platform::TikTok, "TikTok".to_string())
        );
        assert_eq!(
            detect_platform("https://www.instagram.com/reel/C8xyz123/"),
            (Platform::Instagram, "Instagram Reel".to_string())
        );
        assert_eq!(
            detect_platform("https://instagram.com/p/C8xyz123/"),
            (Platform::Instagram, "Instagram".to_string())
        );
        assert_eq!(
            detect_platform("https://x.com/someone/status/123456"),
            (Platform::X, "X".to_string())
        );
        assert_eq!(effective_res(Some(1080), Some(1920)), 1080);
        assert_eq!(effective_res(Some(1920), Some(1080)), 1080);
    }
}

