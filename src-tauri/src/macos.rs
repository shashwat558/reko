//! macOS window details the cross-platform API doesn't cover: floating over
//! full-screen apps and every Space, sitting above the menu bar when docked
//! to the top edge, and finding the camera notch.

use objc2::MainThreadMarker;
use objc2_app_kit::{NSWindow, NSWindowCollectionBehavior};
use tauri::WebviewWindow;

// From NSWindow.h: NSFloatingWindowLevel = 3, NSStatusWindowLevel = 25 (above the menu bar).
const FLOATING: isize = 3;
const STATUS: isize = 25;

fn with_ns_window<R: Send + 'static>(win: &WebviewWindow, f: impl FnOnce(&NSWindow) -> R + Send + 'static) -> Option<R> {
    let ptr = win.ns_window().ok()? as usize;
    let (tx, rx) = std::sync::mpsc::channel();
    win.run_on_main_thread(move || {
        if MainThreadMarker::new().is_none() || ptr == 0 {
            return;
        }
        // SAFETY: Tauri gives us the live NSWindow pointer and we're on the main thread.
        let ns: &NSWindow = unsafe { &*(ptr as *const NSWindow) };
        let _ = tx.send(f(ns));
    })
    .ok()?;
    rx.recv_timeout(std::time::Duration::from_secs(2)).ok()
}

/// Float over everything, including full-screen apps, on every Space.
pub fn float_everywhere(win: &WebviewWindow, above_menu_bar: bool) {
    let _ = with_ns_window(win, move |ns| {
        ns.setCollectionBehavior(
            NSWindowCollectionBehavior::CanJoinAllSpaces
                | NSWindowCollectionBehavior::FullScreenAuxiliary
                | NSWindowCollectionBehavior::Stationary
                | NSWindowCollectionBehavior::IgnoresCycle,
        );
        ns.setLevel(if above_menu_bar { STATUS } else { FLOATING });
    });
}

/// The camera notch on the window's screen as (width, height) in points.
pub fn notch(win: &WebviewWindow) -> Option<(f64, f64)> {
    with_ns_window(win, |ns| {
        let screen = ns.screen()?;
        let top = screen.safeAreaInsets().top;
        if top <= 0.0 {
            return None;
        }
        let frame = screen.frame();
        let left = screen.auxiliaryTopLeftArea();
        let right = screen.auxiliaryTopRightArea();
        let width = frame.size.width - left.size.width - right.size.width;
        Some((width.max(0.0), top))
    })
    .flatten()
}
