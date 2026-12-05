//! The floating prompter window.

use crate::state::{AppState, Geometry};
use serde::Serialize;
use tauri::{AppHandle, Emitter, LogicalPosition, LogicalSize, Manager, WebviewUrl, WebviewWindow, WebviewWindowBuilder, WindowEvent};

pub const LABEL: &str = "prompter";

#[derive(Serialize, Clone)]
#[serde(rename_all = "camelCase")]
pub struct MonitorInfo {
    pub index: usize,
    pub name: String,
    pub x: f64,
    pub y: f64,
    pub width: f64,
    pub height: f64,
    pub primary: bool,
}

pub fn monitors(app: &AppHandle) -> Vec<MonitorInfo> {
    let primary = app.primary_monitor().ok().flatten().and_then(|m| m.name().cloned());
    app.available_monitors()
        .unwrap_or_default()
        .into_iter()
        .enumerate()
        .map(|(i, m)| {
            let s = m.scale_factor();
            let pos = m.position().to_logical::<f64>(s);
            let size = m.size().to_logical::<f64>(s);
            let name = m.name().cloned().unwrap_or_else(|| format!("Display {}", i + 1));
            MonitorInfo {
                index: i,
                primary: primary.as_deref() == Some(name.as_str()),
                name,
                x: pos.x,
                y: pos.y,
                width: size.width,
                height: size.height,
            }
        })
        .collect()
}

fn primary_area(app: &AppHandle) -> (f64, f64, f64, f64) {
    let all = monitors(app);
    all.iter()
        .find(|m| m.primary)
        .or(all.first())
        .map(|m| (m.x, m.y, m.width, m.height))
        .unwrap_or((0.0, 0.0, 1920.0, 1080.0))
}

/// Default spot: top centre, just under the usual webcam position.
fn default_geometry(app: &AppHandle) -> Geometry {
    let (x, y, w, _h) = primary_area(app);
    let pw = 760f64.min(w - 40.0);
    let ph = 260.0;
    Geometry { x: x + (w - pw) / 2.0, y: y + 8.0, w: pw, h: ph }
}

fn saved_geometry(app: &AppHandle) -> Option<Geometry> {
    let state = app.state::<AppState>();
    let g: Geometry = serde_json::from_str(&state.store.get_kv("prompter_geometry").ok()??).ok()?;
    // Ignore a saved spot that is no longer on any connected display.
    let visible = monitors(app).iter().any(|m| {
        g.x + g.w / 2.0 >= m.x && g.x + g.w / 2.0 < m.x + m.width && g.y + 20.0 >= m.y && g.y < m.y + m.height
    });
    (visible && g.w >= 200.0 && g.h >= 80.0).then_some(g)
}

/// The display whose area contains the middle of `g`.
fn monitor_for(app: &AppHandle, g: &Geometry) -> Option<MonitorInfo> {
    let (cx, cy) = (g.x + g.w / 2.0, g.y + g.h / 2.0);
    monitors(app).into_iter().find(|m| cx >= m.x && cx < m.x + m.width && cy >= m.y && cy < m.y + m.height)
}

pub fn save_geometry(app: &AppHandle) {
    let state = app.state::<AppState>();
    let g = *state.geometry.lock();
    if let Some(g) = g {
        if let Ok(json) = serde_json::to_string(&g) {
            let _ = state.store.set_kv("prompter_geometry", &json);
            // Also remember it per display, so moving between screens restores each spot.
            if let Some(m) = monitor_for(app, &g) {
                let _ = state.store.set_kv(&format!("prompter_geometry:{}", m.name), &json);
            }
        }
    }
}

fn saved_for_monitor(app: &AppHandle, m: &MonitorInfo) -> Option<Geometry> {
    let json = app.state::<AppState>().store.get_kv(&format!("prompter_geometry:{}", m.name)).ok()??;
    let g: Geometry = serde_json::from_str(&json).ok()?;
    (monitor_for(app, &g).map(|x| x.name) == Some(m.name.clone())).then_some(g)
}

// ---- hiding from screen capture ---------------------------------------------

/// How well this OS can keep the prompter out of screen shares and recordings.
pub fn capture_support() -> &'static str {
    if cfg!(target_os = "windows") {
        "full"
    } else if cfg!(target_os = "macos") {
        "partial"
    } else {
        "none"
    }
}

pub fn capture_protection(app: &AppHandle) -> bool {
    capture_support() != "none"
        && app.state::<AppState>().store.get_kv("hide_from_capture").ok().flatten().as_deref() != Some("0")
}

pub fn set_capture_protection(app: &AppHandle, on: bool) -> tauri::Result<()> {
    let _ = app.state::<AppState>().store.set_kv("hide_from_capture", if on { "1" } else { "0" });
    if let Some(win) = window(app) {
        win.set_content_protected(on && capture_support() != "none")?;
    }
    Ok(())
}

// ---- docking to the top edge (and around the notch) ---------------------------

#[derive(Serialize, Clone, Default)]
#[serde(rename_all = "camelCase")]
pub struct DockInfo {
    pub docked: bool,
    /// Camera notch size in points (MacBooks), so the text starts below it.
    pub notch_width: f64,
    pub notch_height: f64,
}

pub fn dock_top(app: &AppHandle, on: bool) -> tauri::Result<DockInfo> {
    let Some(win) = window(app) else { return Ok(DockInfo::default()) };
    if win.is_fullscreen().unwrap_or(false) {
        win.set_fullscreen(false)?;
    }
    let scale = win.scale_factor()?;
    let size = win.inner_size()?.to_logical::<f64>(scale);
    let pos = win.outer_position()?.to_logical::<f64>(scale);
    let m = win.current_monitor()?.or(app.primary_monitor()?);
    let Some(m) = m else { return Ok(DockInfo::default()) };
    let ms = m.scale_factor();
    let mpos = m.position().to_logical::<f64>(ms);
    let msize = m.size().to_logical::<f64>(ms);

    #[allow(unused_mut)]
    let mut info = DockInfo { docked: on, ..Default::default() };
    #[cfg(target_os = "macos")]
    {
        if on {
            if let Some((w, h)) = crate::macos::notch(&win) {
                info.notch_width = w;
                info.notch_height = h;
            }
        }
        crate::macos::float_everywhere(&win, on);
    }
    *app.state::<AppState>().docked.lock() = on;

    if on {
        // Wide enough to frame the notch, centred under the camera, flush with the top.
        let w = size.width.max(info.notch_width + 240.0).min(msize.width);
        let h = size.height.max(info.notch_height + 120.0);
        win.set_size(LogicalSize::new(w, h))?;
        win.set_position(LogicalPosition::new(mpos.x + (msize.width - w) / 2.0, mpos.y))?;
    } else {
        win.set_position(LogicalPosition::new(pos.x, (pos.y).max(mpos.y + 40.0)))?;
    }
    win.set_always_on_top(true)?;
    app.emit_to(LABEL, "reko:docked", info.clone())?;
    Ok(info)
}

fn track_geometry(win: &WebviewWindow) {
    let app = win.app_handle().clone();
    let w = win.clone();
    win.on_window_event(move |ev| match ev {
        WindowEvent::Moved(_) | WindowEvent::Resized(_) => {
            if w.is_fullscreen().unwrap_or(false) {
                return;
            }
            if let (Ok(pos), Ok(size), Ok(scale)) = (w.outer_position(), w.inner_size(), w.scale_factor()) {
                let p = pos.to_logical::<f64>(scale);
                let s = size.to_logical::<f64>(scale);
                let g = Geometry { x: p.x, y: p.y, w: s.width, h: s.height };
                *app.state::<AppState>().geometry.lock() = Some(g);
                // Dragged away from the top edge: no longer docked.
                let docked = *app.state::<AppState>().docked.lock();
                if docked {
                    if let Some(m) = monitor_for(&app, &g) {
                        if g.y > m.y + 60.0 {
                            *app.state::<AppState>().docked.lock() = false;
                            #[cfg(target_os = "macos")]
                            crate::macos::float_everywhere(&w, false);
                            let _ = app.emit_to(LABEL, "reko:docked", DockInfo::default());
                        }
                    }
                }
            }
        }
        WindowEvent::CloseRequested { .. } | WindowEvent::Destroyed => {
            save_geometry(&app);
            *app.state::<AppState>().locked.lock() = false;
            *app.state::<AppState>().docked.lock() = false;
            if let Some(v) = app.state::<AppState>().voice.lock().take() {
                v.stop();
            }
            let _ = app.emit("reko:prompter-closed", ());
        }
        _ => {}
    });
}

fn place(win: &WebviewWindow, g: Geometry) {
    let _ = win.set_size(LogicalSize::new(g.w, g.h));
    let _ = win.set_position(LogicalPosition::new(g.x, g.y));
    let _ = win.set_always_on_top(true);
}

pub fn window(app: &AppHandle) -> Option<WebviewWindow> {
    app.get_webview_window(LABEL)
}

pub fn open(app: &AppHandle, script_id: String) -> tauri::Result<()> {
    *app.state::<AppState>().current.lock() = Some(script_id.clone());
    if let Some(win) = window(app) {
        app.emit_to(LABEL, "reko:load", script_id)?;
        win.show()?;
        win.set_always_on_top(true)?;
        win.set_focus()?;
        return Ok(());
    }
    let g = saved_geometry(app).unwrap_or_else(|| default_geometry(app));
    log::debug!("prompter geometry {g:?}; monitors {:?}", monitors(app).iter().map(|m| (m.x, m.y, m.width, m.height, m.primary)).collect::<Vec<_>>());
    let win = WebviewWindowBuilder::new(app, LABEL, WebviewUrl::App("index.html#/prompter".into()))
        .title("Reko Prompter")
        .inner_size(g.w, g.h)
        .min_inner_size(240.0, 90.0)
        .position(g.x, g.y)
        .decorations(false)
        .transparent(true)
        .shadow(false)
        .always_on_top(true)
        .visible_on_all_workspaces(true)
        .skip_taskbar(true)
        .resizable(true)
        .content_protected(capture_protection(app))
        .build()?;
    #[cfg(target_os = "macos")]
    crate::macos::float_everywhere(&win, false);
    *app.state::<AppState>().geometry.lock() = Some(g);
    place(&win, g);
    track_geometry(&win);
    // Mutter ignores the size and position asked for at creation time under
    // XWayland; apply them again once the window is mapped.
    let w2 = win.clone();
    std::thread::spawn(move || {
        for delay in [80, 250] {
            std::thread::sleep(std::time::Duration::from_millis(delay));
            place(&w2, g);
        }
    });
    Ok(())
}

pub fn close(app: &AppHandle) {
    if let Some(win) = window(app) {
        save_geometry(app);
        let _ = win.close();
    }
}

pub fn toggle_visibility(app: &AppHandle) {
    let Some(win) = window(app) else {
        // Nothing open yet: open the most recent script.
        let recent = app.state::<AppState>().store.list().ok().and_then(|l| l.into_iter().next());
        let id = app.state::<AppState>().current.lock().clone().or(recent.map(|m| m.id));
        if let Some(id) = id {
            let _ = open(app, id);
        }
        return;
    };
    if win.is_visible().unwrap_or(true) {
        let _ = app.emit_to(LABEL, "reko:action", "pause");
        let _ = win.hide();
    } else {
        let _ = win.show();
        let _ = win.set_always_on_top(true);
    }
}

pub fn set_locked(app: &AppHandle, locked: bool) -> tauri::Result<()> {
    let Some(win) = window(app) else { return Ok(()) };
    win.set_ignore_cursor_events(locked)?;
    *app.state::<AppState>().locked.lock() = locked;
    app.emit("reko:locked", locked)?;
    Ok(())
}

pub fn toggle_locked(app: &AppHandle) {
    let locked = *app.state::<AppState>().locked.lock();
    let _ = set_locked(app, !locked);
}

/// Move the prompter to a display, optionally filling it (for glass rigs and
/// second screens).
pub fn to_monitor(app: &AppHandle, index: usize, fullscreen: bool) -> tauri::Result<()> {
    let Some(win) = window(app) else { return Ok(()) };
    let Some(m) = monitors(app).into_iter().find(|m| m.index == index) else { return Ok(()) };
    if win.is_fullscreen().unwrap_or(false) {
        win.set_fullscreen(false)?;
    }
    if fullscreen {
        win.set_position(LogicalPosition::new(m.x + 10.0, m.y + 10.0))?;
        win.set_fullscreen(true)?;
    } else if let Some(g) = saved_for_monitor(app, &m) {
        win.set_size(LogicalSize::new(g.w, g.h))?;
        win.set_position(LogicalPosition::new(g.x, g.y))?;
    } else {
        let w = 760f64.min(m.width - 40.0);
        win.set_size(LogicalSize::new(w, 260.0))?;
        win.set_position(LogicalPosition::new(m.x + (m.width - w) / 2.0, m.y + 8.0))?;
    }
    win.set_always_on_top(true)?;
    Ok(())
}

/// Snap back to the top-centre spot under the webcam on the window's current display.
pub fn snap_to_camera(app: &AppHandle) -> tauri::Result<()> {
    let Some(win) = window(app) else { return Ok(()) };
    let scale = win.scale_factor()?;
    let size = win.inner_size()?.to_logical::<f64>(scale);
    let m = win.current_monitor()?.or(app.primary_monitor()?);
    if let Some(m) = m {
        let s = m.scale_factor();
        let pos = m.position().to_logical::<f64>(s);
        let msize = m.size().to_logical::<f64>(s);
        win.set_position(LogicalPosition::new(pos.x + (msize.width - size.width) / 2.0, pos.y + 8.0))?;
    }
    Ok(())
}
