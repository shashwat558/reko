//! Camera recording: a window that previews the camera and records it, with
//! the prompter running under the camera while you read.
//!
//! The browser engine does the capture and encoding (getUserMedia +
//! MediaRecorder); this side opens the window, makes capture work on Linux,
//! and streams the encoded chunks straight to a file so a long take never sits
//! in memory.

use crate::state::AppState;
use anyhow::{anyhow, Context, Result};
use parking_lot::Mutex;
use serde::Serialize;
use std::collections::HashMap;
use std::fs::File;
use std::io::Write;
use std::path::{Path, PathBuf};
use tauri::{AppHandle, Emitter, Manager, WebviewUrl, WebviewWindow, WebviewWindowBuilder, WindowEvent};

pub const LABEL: &str = "recorder";

/// Recordings being written, by id.
#[derive(Default)]
pub struct Recordings {
    open: Mutex<HashMap<String, Writing>>,
}

struct Writing {
    file: File,
    path: PathBuf,
    bytes: u64,
}

#[derive(Serialize)]
pub struct Started {
    pub id: String,
    pub path: String,
}

#[derive(Serialize)]
pub struct Finished {
    pub path: String,
    pub bytes: u64,
}

/// Where recordings go: ~/Videos/Reko (or the platform's equivalent).
pub fn folder() -> PathBuf {
    dirs::video_dir()
        .or_else(dirs::home_dir)
        .unwrap_or_else(std::env::temp_dir)
        .join("Reko")
}

/// A file name that's safe on every platform.
fn clean_name(name: &str) -> String {
    let cleaned: String = name
        .chars()
        .map(|c| if c.is_control() || r#"<>:"/\|?*"#.contains(c) { ' ' } else { c })
        .collect();
    let cleaned = cleaned.split_whitespace().collect::<Vec<_>>().join(" ");
    let cleaned: String = cleaned.chars().take(80).collect();
    let cleaned = cleaned.trim_matches(|c: char| c == '.' || c.is_whitespace()).to_string();
    if cleaned.is_empty() { "Recording".into() } else { cleaned }
}

fn unique(dir: &Path, base: &str, ext: &str) -> PathBuf {
    let mut path = dir.join(format!("{base}.{ext}"));
    let mut n = 2;
    while path.exists() {
        path = dir.join(format!("{base} ({n}).{ext}"));
        n += 1;
    }
    path
}

impl Recordings {
    pub fn begin(&self, name: &str, ext: &str) -> Result<Started> {
        let ext = match ext {
            "mp4" | "webm" | "mkv" | "mov" => ext,
            _ => return Err(anyhow!("unsupported recording format: {ext}")),
        };
        let dir = folder();
        std::fs::create_dir_all(&dir).with_context(|| format!("couldn't create {}", dir.display()))?;
        let path = unique(&dir, &clean_name(name), ext);
        let file = File::create(&path).with_context(|| format!("couldn't create {}", path.display()))?;
        let id = uuid::Uuid::new_v4().simple().to_string();
        log::info!("recording to {}", path.display());
        self.open.lock().insert(id.clone(), Writing { file, path: path.clone(), bytes: 0 });
        Ok(Started { id, path: path.to_string_lossy().into_owned() })
    }

    pub fn write(&self, id: &str, data: &[u8]) -> Result<()> {
        let mut open = self.open.lock();
        let w = open.get_mut(id).ok_or_else(|| anyhow!("no recording {id}"))?;
        w.file.write_all(data).context("couldn't write the recording (is the disk full?)")?;
        w.bytes += data.len() as u64;
        Ok(())
    }

    pub fn end(&self, id: &str) -> Result<Finished> {
        let mut w = self.open.lock().remove(id).ok_or_else(|| anyhow!("no recording {id}"))?;
        w.file.flush()?;
        w.file.sync_all().ok();
        log::info!("recording saved: {} ({} bytes)", w.path.display(), w.bytes);
        Ok(Finished { path: w.path.to_string_lossy().into_owned(), bytes: w.bytes })
    }

    /// Stop writing and delete the file (a take you threw away, or one with no data).
    pub fn discard(&self, id: &str) {
        if let Some(w) = self.open.lock().remove(id) {
            drop(w.file);
            let _ = std::fs::remove_file(&w.path);
        }
    }

    pub fn active(&self) -> bool {
        !self.open.lock().is_empty()
    }
}

pub fn window(app: &AppHandle) -> Option<WebviewWindow> {
    app.get_webview_window(LABEL)
}

/// Open the recorder (or bring it forward).
pub fn open(app: &AppHandle) -> tauri::Result<()> {
    if let Some(win) = window(app) {
        win.unminimize()?;
        win.show()?;
        win.set_focus()?;
        return Ok(());
    }
    // The hum filter's microphone must exist before the page first lists
    // devices, or WebKit won't be able to open it (see cleanmic.rs).
    #[cfg(target_os = "linux")]
    if let Err(e) = crate::cleanmic::start() {
        log::info!("hum filter unavailable: {e:#}");
    }
    let win = WebviewWindowBuilder::new(app, LABEL, WebviewUrl::App("index.html#/recorder".into()))
        .title("Reko Recorder")
        .inner_size(760.0, 600.0)
        .min_inner_size(520.0, 460.0)
        .decorations(false)
        .resizable(true)
        .center()
        .build()?;
    allow_capture(&win);
    let handle = app.clone();
    win.on_window_event(move |e| {
        match e {
            WindowEvent::CloseRequested { api, .. } => {
                // Let the page stop and save before the window goes away.
                if handle.state::<AppState>().recordings.active() {
                    api.prevent_close();
                    let _ = handle.emit_to(LABEL, "reko:rec-close", ());
                }
            }
            #[cfg(target_os = "linux")]
            WindowEvent::Destroyed => crate::cleanmic::stop(),
            _ => {}
        }
    });
    Ok(())
}

/// Start or stop recording from a hotkey, the tray or the phone.
pub fn toggle(app: &AppHandle) {
    if window(app).is_some() {
        let _ = app.emit_to(LABEL, "reko:rec-toggle", ());
    } else {
        let _ = open(app);
    }
}

/// WebKitGTK turns camera access off and denies permission requests unless
/// the app handles them. The recorder only ever loads Reko's own page.
#[cfg(target_os = "linux")]
fn allow_capture(win: &WebviewWindow) {
    let r = win.with_webview(|wv| {
        use webkit2gtk::glib::prelude::*;
        use webkit2gtk::{PermissionRequestExt, SettingsExt, UserMediaPermissionRequest, WebViewExt};
        let view = wv.inner();
        if let Some(settings) = WebViewExt::settings(&view) {
            settings.set_enable_media_stream(true);
            settings.set_enable_mediasource(true);
            settings.set_media_playback_requires_user_gesture(false);
            // Test pattern camera and tone microphone, for testing without a real camera.
            if std::env::var_os("REKO_MOCK_CAMERA").is_some() {
                settings.set_enable_mock_capture_devices(true);
            }
        }
        view.connect_permission_request(|_, request| {
            if request.is::<UserMediaPermissionRequest>() {
                request.allow();
                true
            } else {
                false
            }
        });
    });
    if let Err(e) = r {
        log::warn!("couldn't set up camera access: {e}");
    }
}

#[cfg(not(target_os = "linux"))]
fn allow_capture(_win: &WebviewWindow) {}

/// Open a file with the default app.
pub fn open_path(path: &str) -> Result<()> {
    let path = Path::new(path);
    if !path.exists() {
        return Err(anyhow!("{} no longer exists", path.display()));
    }
    #[cfg(target_os = "linux")]
    let mut cmd = {
        let mut c = std::process::Command::new("xdg-open");
        c.arg(path);
        c
    };
    #[cfg(target_os = "macos")]
    let mut cmd = {
        let mut c = std::process::Command::new("open");
        c.arg(path);
        c
    };
    #[cfg(target_os = "windows")]
    let mut cmd = {
        let mut c = std::process::Command::new("cmd");
        c.args(["/C", "start", ""]).arg(path);
        c
    };
    cmd.spawn().context("couldn't open the file")?;
    Ok(())
}

/// Show a file in the file manager, selected where the platform allows.
pub fn reveal(path: &str) -> Result<()> {
    let p = Path::new(path);
    let target = if p.exists() { p.to_path_buf() } else { folder() };
    #[cfg(target_os = "linux")]
    {
        // The FileManager1 D-Bus interface selects the file (Nautilus, Dolphin,
        // Nemo…); fall back to opening the folder.
        let uri = format!("file://{}", target.to_string_lossy());
        let ok = std::process::Command::new("gdbus")
            .args([
                "call", "--session", "--dest", "org.freedesktop.FileManager1",
                "--object-path", "/org/freedesktop/FileManager1",
                "--method", "org.freedesktop.FileManager1.ShowItems", &format!("['{uri}']"), "",
            ])
            .output()
            .map(|o| o.status.success())
            .unwrap_or(false);
        if !ok {
            let dir = if target.is_dir() { target.clone() } else { target.parent().map(Path::to_path_buf).unwrap_or_else(folder) };
            std::process::Command::new("xdg-open").arg(dir).spawn().context("couldn't open the folder")?;
        }
    }
    #[cfg(target_os = "macos")]
    std::process::Command::new("open").arg("-R").arg(&target).spawn().context("couldn't open Finder")?;
    #[cfg(target_os = "windows")]
    std::process::Command::new("explorer").arg(format!("/select,{}", target.display())).spawn().context("couldn't open Explorer")?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn names_are_safe() {
        assert_eq!(clean_name("Q3: launch / plan?"), "Q3 launch plan");
        assert_eq!(clean_name("  ...  "), "Recording");
        assert_eq!(clean_name("Welcome to Reko 2026-12-06 14-03"), "Welcome to Reko 2026-12-06 14-03");
    }

    #[test]
    fn writes_and_discards() {
        let dir = std::env::temp_dir().join(format!("reko-rec-test-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let a = unique(&dir, "take", "webm");
        std::fs::write(&a, b"x").unwrap();
        assert_eq!(unique(&dir, "take", "webm"), dir.join("take (2).webm"));
        std::fs::remove_dir_all(&dir).unwrap();
    }
}
