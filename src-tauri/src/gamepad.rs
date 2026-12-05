//! Game controllers as remotes (Xbox, PlayStation, Switch Pro, 8BitDo…).
//!
//!   A / Cross, Start        play / pause
//!   D-pad up / down         faster / slower
//!   D-pad left / right, LB / RB   jump back / forward
//!   B / Circle              back to start
//!   Y / Triangle            show / hide prompter
//!   Select / Back           switch scroll mode

use gilrs::{Button, EventType, Gilrs};
use std::time::Duration;
use tauri::{AppHandle, Emitter};

fn action_for(button: Button) -> Option<&'static str> {
    Some(match button {
        Button::South | Button::Start => "toggle",
        Button::DPadUp => "faster",
        Button::DPadDown => "slower",
        Button::DPadLeft | Button::LeftTrigger => "back",
        Button::DPadRight | Button::RightTrigger => "forward",
        Button::East => "restart",
        Button::North => "visibility",
        Button::Select => "mode",
        _ => return None,
    })
}

/// Watch for controllers on a background thread for the life of the app.
pub fn spawn(app: AppHandle) {
    let _ = std::thread::Builder::new().name("reko-gamepad".into()).spawn(move || {
        let mut gilrs = match Gilrs::new() {
            Ok(g) => g,
            Err(e) => {
                log::info!("game controllers unavailable: {e}");
                return;
            }
        };
        let names = |g: &Gilrs| g.gamepads().map(|(_, p)| p.name().to_string()).collect::<Vec<_>>();
        let _ = app.emit("reko:gamepads", names(&gilrs));
        loop {
            while let Some(ev) = gilrs.next_event_blocking(Some(Duration::from_millis(500))) {
                match ev.event {
                    EventType::ButtonPressed(b, _) => {
                        if let Some(a) = action_for(b) {
                            crate::dispatch(&app, a);
                        }
                    }
                    EventType::Connected | EventType::Disconnected => {
                        let _ = app.emit("reko:gamepads", names(&gilrs));
                    }
                    _ => {}
                }
            }
        }
    });
}

pub fn connected() -> Vec<String> {
    // A short-lived handle just to list devices for the settings panel.
    Gilrs::new().map(|g| g.gamepads().map(|(_, p)| p.name().to_string()).collect()).unwrap_or_default()
}
