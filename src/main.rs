#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod win32;
mod ytdlp;

use slint::{ComponentHandle, Model, ModelRc, SharedString, VecModel};
use std::path::PathBuf;
use std::rc::Rc;
use std::sync::{Arc, Mutex};
use std::time::Duration;
use ytdlp::{CancelHandle, DownloadEvent, DownloadRequest, MediaMode, ToolStatus, VideoInfo};

slint::include_modules!();

struct AppState {
    tools: ToolStatus,
    output_dir: PathBuf,
    current_info: Option<VideoInfo>,
    active_cancel: Option<Arc<CancelHandle>>,
}

fn main() -> Result<(), slint::PlatformError> {
    let app = AppWindow::new()?;

    let initial_dir = ytdlp::default_download_dir();
    app.set_output_dir(SharedString::from(initial_dir.to_string_lossy().as_ref()));

    let history_model: Rc<VecModel<HistoryItem>> = Rc::new(VecModel::default());
    app.set_history(ModelRc::from(history_model.clone()));

    let state = Arc::new(Mutex::new(AppState {
        tools: ToolStatus {
            ytdlp_path: None,
            ffmpeg_path: None,
            ffprobe_path: None,
        },
        output_dir: initial_dir,
        current_info: None,
        active_cancel: None,
    }));

    // Detect yt-dlp & ffmpeg on a lightweight background thread so startup is instant
    {
        let weak = app.as_weak();
        let state_bg = Arc::clone(&state);
        std::thread::spawn(move || {
            let detected = ytdlp::detect_tools();
            let ready = detected.ytdlp_path.is_some();
            let status_text = if ready {
                String::new()
            } else {
                "yt-dlp missing".to_string()
            };
            if let Ok(mut guard) = state_bg.lock() {
                guard.tools = detected;
            }
            let _ = slint::invoke_from_event_loop(move || {
                if let Some(ui) = weak.upgrade() {
                    ui.set_tools_ready(ready);
                    ui.set_tools_status(SharedString::from(status_text));
                    ui.set_tools_checked(true);
                }
            });
        });
    }

    // Live URL platform auto-detection on typing/pasting
    {
        let weak = app.as_weak();
        app.on_url_edited(move |text| {
            let Some(ui) = weak.upgrade() else { return };
            let (_, label) = ytdlp::detect_platform(text.as_str());
            ui.set_detected_platform(SharedString::from(label));
        });
    }

    // Paste from clipboard (auto-detects platform & triggers fetch if clipboard contains an http(s) URL)
    {
        let weak = app.as_weak();
        app.on_paste_clicked(move || {
            let Some(ui) = weak.upgrade() else { return };
            if let Ok(mut cb) = arboard::Clipboard::new() {
                if let Ok(text) = cb.get_text() {
                    let trimmed = text.trim();
                    if !trimmed.is_empty() {
                        ui.set_url_text(SharedString::from(trimmed));
                        let (_, label) = ytdlp::detect_platform(trimmed);
                        ui.set_detected_platform(SharedString::from(label));
                        if (trimmed.starts_with("http://") || trimmed.starts_with("https://"))
                            && ui.get_tools_ready()
                            && !ui.get_is_analyzing()
                            && !ui.get_is_downloading()
                        {
                            ui.invoke_analyze_clicked();
                        }
                    }
                }
            }
        });
    }

    // Clear URL & video info
    {
        let weak = app.as_weak();
        let state_c = Arc::clone(&state);
        app.on_clear_url_clicked(move || {
            let Some(ui) = weak.upgrade() else { return };
            ui.set_url_text(SharedString::default());
            ui.set_detected_platform(SharedString::default());
            ui.set_has_video_info(false);
            ui.set_has_stream_url(false);
            ui.set_stream_copied(false);
            if let Ok(mut guard) = state_c.lock() {
                guard.current_info = None;
            }
        });
    }

    // Quality selection callbacks
    {
        let weak = app.as_weak();
        app.on_select_video_quality(move |idx| {
            let Some(ui) = weak.upgrade() else { return };
            ui.set_selected_video_quality(idx);
            let qualities = ui.get_video_qualities();
            if let Some(item) = qualities.row_data(idx as usize) {
                ui.set_selected_video_detail(item.detail);
            }
        });
    }

    {
        let weak = app.as_weak();
        app.on_select_audio_quality(move |idx| {
            let Some(ui) = weak.upgrade() else { return };
            ui.set_selected_audio_quality(idx);
        });
    }

    // Copy direct stream URL
    {
        let weak = app.as_weak();
        let state_c = Arc::clone(&state);
        app.on_copy_stream_clicked(move || {
            let stream_url = state_c
                .lock()
                .ok()
                .and_then(|g| g.current_info.as_ref().map(|i| i.stream_url.clone()))
                .unwrap_or_default();
            if stream_url.is_empty() {
                return;
            }
            if let Ok(mut cb) = arboard::Clipboard::new() {
                let _ = cb.set_text(stream_url);
            }
            if let Some(ui) = weak.upgrade() {
                ui.set_stream_copied(true);
                let weak_reset = weak.clone();
                slint::Timer::single_shot(Duration::from_millis(1600), move || {
                    if let Some(ui) = weak_reset.upgrade() {
                        ui.set_stream_copied(false);
                    }
                });
            }
        });
    }

    // Analyze URL callback
    {
        let weak = app.as_weak();
        let state_c = Arc::clone(&state);
        app.on_analyze_clicked(move || {
            let Some(ui) = weak.upgrade() else { return };
            let url = ui.get_url_text().trim().to_string();
            if url.is_empty() || ui.get_is_analyzing() || ui.get_is_downloading() {
                return;
            }

            let tools = match state_c.lock() {
                Ok(g) => g.tools.clone(),
                Err(_) => return,
            };

            ui.set_is_analyzing(true);
            ui.set_stream_copied(false);
            ui.set_status_visible(false);

            let weak_bg = weak.clone();
            let state_bg = Arc::clone(&state_c);

            std::thread::spawn(move || {
                let result = ytdlp::analyze_url(&tools, &url);
                let _ = slint::invoke_from_event_loop(move || {
                    let Some(ui) = weak_bg.upgrade() else { return };
                    ui.set_is_analyzing(false);

                    match result {
                        Ok(info) => {
                            let meta = if info.views_text.is_empty() {
                                info.duration_text.clone()
                            } else {
                                format!("{}  •  {}", info.duration_text, info.views_text)
                            };

                            ui.set_video_title(SharedString::from(info.title.as_str()));
                            ui.set_video_channel(SharedString::from(info.channel.as_str()));
                            ui.set_video_meta(SharedString::from(meta));
                            ui.set_video_platform(SharedString::from(info.platform.as_str()));
                            ui.set_has_stream_url(!info.stream_url.is_empty());
                            ui.set_has_video_info(true);

                            // Keep at most 7 clean quality chips so the row stays crisp and single-line
                            let items: Vec<QualityItem> = info
                                .qualities
                                .iter()
                                .take(7)
                                .map(|q| QualityItem {
                                    label: SharedString::from(q.label.as_str()),
                                    height: q.height as i32,
                                    detail: SharedString::from(q.detail.as_str()),
                                })
                                .collect();

                            let first_detail = items
                                .first()
                                .map(|i| i.detail.clone())
                                .unwrap_or_default();

                            ui.set_video_qualities(ModelRc::new(VecModel::from(items)));
                            ui.set_selected_video_quality(0);
                            ui.set_selected_video_detail(first_detail);

                            if let Ok(mut guard) = state_bg.lock() {
                                guard.current_info = Some(info);
                            }
                        }
                        Err(err) => {
                            ui.set_has_video_info(false);
                            ui.set_has_stream_url(false);
                            ui.set_status_visible(true);
                            ui.set_status_title(SharedString::from("Fetch failed"));
                            ui.set_status_detail(SharedString::from(err));
                            ui.set_status_eta(SharedString::default());
                            ui.set_progress(0.0);
                            ui.set_progress_text(SharedString::from("—"));
                            ui.set_last_download_done(false);
                        }
                    }
                });
            });
        });
    }

    // Folder pick & open callbacks
    {
        let weak = app.as_weak();
        let state_c = Arc::clone(&state);
        app.on_pick_folder_clicked(move || {
            let current = state_c
                .lock()
                .ok()
                .map(|g| g.output_dir.clone())
                .unwrap_or_else(ytdlp::default_download_dir);

            if let Some(picked) = rfd::FileDialog::new()
                .set_title("Save Location")
                .set_directory(&current)
                .pick_folder()
            {
                if let Ok(mut guard) = state_c.lock() {
                    guard.output_dir = picked.clone();
                }
                if let Some(ui) = weak.upgrade() {
                    ui.set_output_dir(SharedString::from(picked.to_string_lossy().as_ref()));
                }
            }
        });
    }

    {
        let state_c = Arc::clone(&state);
        app.on_open_folder_clicked(move || {
            if let Ok(guard) = state_c.lock() {
                ytdlp::open_folder(&guard.output_dir);
            }
        });
    }

    {
        app.on_reveal_file_clicked(move |path| {
            ytdlp::reveal_file_in_explorer(path.as_str());
        });
    }

    // Cancel active download
    {
        let state_c = Arc::clone(&state);
        app.on_cancel_download_clicked(move || {
            if let Ok(guard) = state_c.lock() {
                if let Some(cancel) = &guard.active_cancel {
                    cancel.cancel();
                }
            }
        });
    }

    // Start download
    {
        let weak = app.as_weak();
        let state_c = Arc::clone(&state);

        app.on_download_clicked(move || {
            let Some(ui) = weak.upgrade() else { return };
            let url = ui.get_url_text().trim().to_string();
            if url.is_empty() || ui.get_is_downloading() || ui.get_is_analyzing() {
                return;
            }

            let mode = if ui.get_mode_index() == 0 {
                MediaMode::Video
            } else {
                MediaMode::Audio
            };

            let container = if ui.get_container_index() == 1 {
                "mkv".to_string()
            } else {
                "mp4".to_string()
            };

            let (video_height, quality_label) = if mode == MediaMode::Video {
                let idx = ui.get_selected_video_quality().max(0) as usize;
                let qualities = ui.get_video_qualities();
                if let Some(q) = qualities.row_data(idx) {
                    (q.height.max(0) as u32, format!("{} {}", q.label, container.to_uppercase()))
                } else {
                    (0, format!("Best {}", container.to_uppercase()))
                }
            } else {
                let audio_idx = ui.get_selected_audio_quality();
                let fmt = match audio_idx {
                    1 => "M4A",
                    2 => "Opus",
                    3 => "WAV",
                    _ => "MP3",
                };
                (0, fmt.to_string())
            };

            let audio_format = match ui.get_selected_audio_quality() {
                1 => "m4a",
                2 => "opus",
                3 => "wav",
                _ => "mp3",
            }
            .to_string();

            let (tools, output_dir, known_title) = match state_c.lock() {
                Ok(mut guard) => {
                    let cancel = CancelHandle::new();
                    guard.active_cancel = Some(cancel);
                    let title = guard
                        .current_info
                        .as_ref()
                        .filter(|i| i.url == url)
                        .map(|i| i.title.clone())
                        .unwrap_or_default();
                    (guard.tools.clone(), guard.output_dir.clone(), title)
                }
                Err(_) => return,
            };

            let cancel = match state_c.lock() {
                Ok(g) => match &g.active_cancel {
                    Some(c) => Arc::clone(c),
                    None => return,
                },
                Err(_) => return,
            };

            let req = DownloadRequest {
                url: url.clone(),
                output_dir,
                mode,
                video_height,
                video_container: container,
                audio_format,
            };

            ui.set_is_downloading(true);
            ui.set_status_visible(true);
            ui.set_status_title(SharedString::from(format!("Yoinking — {quality_label}")));
            ui.set_status_detail(SharedString::from("Starting..."));
            ui.set_status_eta(SharedString::default());
            ui.set_progress(0.0);
            ui.set_progress_text(SharedString::from("0%"));
            ui.set_last_download_done(false);
            ui.set_last_download_path(SharedString::default());

            let weak_bg = weak.clone();
            let state_bg = Arc::clone(&state_c);

            std::thread::spawn(move || {
                ytdlp::run_download(&tools, &req, cancel, |event| {
                    let weak_ev = weak_bg.clone();
                    let state_ev = Arc::clone(&state_bg);
                    let q_label = quality_label.clone();
                    let fallback_title = known_title.clone();

                    let _ = slint::invoke_from_event_loop(move || {
                        let Some(ui) = weak_ev.upgrade() else { return };

                        match event {
                            DownloadEvent::Progress {
                                percent,
                                speed,
                                downloaded,
                                total,
                                eta,
                                stage,
                            } => {
                                ui.set_status_title(SharedString::from(format!("{stage} — {q_label}")));
                                ui.set_progress(percent / 100.0);
                                ui.set_progress_text(SharedString::from(format!("{percent:.1}%")));
                                ui.set_status_detail(SharedString::from(format!(
                                    "{speed}  •  {downloaded} / {total}"
                                )));
                                ui.set_status_eta(SharedString::from(format!("ETA {eta}")));
                            }
                            DownloadEvent::PostProcess { stage } => {
                                ui.set_status_title(SharedString::from(stage));
                                ui.set_progress(1.0);
                                ui.set_progress_text(SharedString::from("..."));
                                ui.set_status_detail(SharedString::from(q_label.as_str()));
                                ui.set_status_eta(SharedString::default());
                            }
                            DownloadEvent::Finished {
                                file_path,
                                file_size,
                            } => {
                                if let Ok(mut guard) = state_ev.lock() {
                                    guard.active_cancel = None;
                                }
                                ui.set_is_downloading(false);
                                ui.set_progress(1.0);
                                ui.set_progress_text(SharedString::from("100%"));
                                ui.set_status_title(SharedString::from("Yoinked"));
                                ui.set_status_detail(SharedString::from(format!(
                                    "{q_label}  •  {file_size}"
                                )));
                                ui.set_status_eta(SharedString::default());
                                ui.set_last_download_done(true);
                                ui.set_last_download_path(SharedString::from(file_path.as_str()));

                                let display_title = if !fallback_title.is_empty() {
                                    fallback_title
                                } else {
                                    std::path::Path::new(&file_path)
                                        .file_stem()
                                        .map(|s| s.to_string_lossy().to_string())
                                        .unwrap_or_else(|| "Downloaded File".to_string())
                                };

                                let history_rc = ui.get_history();
                                if let Some(model) = history_rc.as_any().downcast_ref::<VecModel<HistoryItem>>() {
                                    model.insert(
                                        0,
                                        HistoryItem {
                                            title: SharedString::from(display_title),
                                            meta: SharedString::from(format!("{q_label}  •  {file_size}")),
                                            file_path: SharedString::from(file_path),
                                        },
                                    );
                                    if model.row_count() > 30 {
                                        model.remove(model.row_count() - 1);
                                    }
                                }
                            }
                            DownloadEvent::Cancelled => {
                                if let Ok(mut guard) = state_ev.lock() {
                                    guard.active_cancel = None;
                                }
                                ui.set_is_downloading(false);
                                ui.set_status_title(SharedString::from("Cancelled"));
                                ui.set_status_detail(SharedString::default());
                                ui.set_status_eta(SharedString::default());
                                ui.set_progress(0.0);
                                ui.set_progress_text(SharedString::from("—"));
                                ui.set_last_download_done(false);
                            }
                            DownloadEvent::Error(err) => {
                                if let Ok(mut guard) = state_ev.lock() {
                                    guard.active_cancel = None;
                                }
                                ui.set_is_downloading(false);
                                ui.set_status_title(SharedString::from("Failed"));
                                ui.set_status_detail(SharedString::from(err));
                                ui.set_status_eta(SharedString::default());
                                ui.set_progress(0.0);
                                ui.set_progress_text(SharedString::from("—"));
                                ui.set_last_download_done(false);
                            }
                        }
                    });
                });
            });
        });
    }

    // Show window and apply pitch-black native Windows titlebar
    app.show()?;
    win32::apply_dark_titlebar(app.window());
    let run_res = app.run();

    // Ensure no background yt-dlp/ffmpeg process survives window close
    if let Ok(mut guard) = state.lock() {
        if let Some(cancel) = guard.active_cancel.take() {
            cancel.cancel();
        }
    }

    run_res
}
