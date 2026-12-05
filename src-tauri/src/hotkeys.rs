//! System-wide shortcuts.
//!
//! macOS, Windows and X11 sessions use the global-shortcut plugin. GNOME on
//! Wayland (46 and older) gives apps no way to grab keys, so there Reko adds
//! GNOME custom shortcuts that run `reko --action <name>`; the single-instance
//! plugin forwards those to the running app.

use crate::state::AppState;
use anyhow::{Context, Result};
use serde::Serialize;
use std::collections::BTreeMap;
use std::process::Command;
use tauri::{AppHandle, Manager};

pub const ACTIONS: &[(&str, &str, &str)] = &[
    ("toggle", "Play / pause", "Ctrl+Alt+Space"),
    ("faster", "Faster", "Ctrl+Alt+Equal"),
    ("slower", "Slower", "Ctrl+Alt+Minus"),
    ("back", "Jump back", "Ctrl+Alt+PageUp"),
    ("forward", "Jump forward", "Ctrl+Alt+PageDown"),
    ("restart", "Back to start", "Ctrl+Alt+Home"),
    ("visibility", "Show / hide prompter", "Ctrl+Alt+H"),
    ("lock", "Lock / unlock prompter", "Ctrl+Alt+L"),
    ("mode", "Switch scroll mode", "Ctrl+Alt+M"),
    ("record", "Start / stop recording", "Ctrl+Alt+R"),
];

pub type Bindings = BTreeMap<String, String>;

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct HotkeyInfo {
    /// "gnome" when shortcuts must be installed into GNOME settings, else "native".
    pub mode: &'static str,
    pub installed: bool,
    pub bindings: Bindings,
    pub labels: BTreeMap<String, String>,
    pub errors: Vec<String>,
}

pub fn defaults() -> Bindings {
    ACTIONS.iter().map(|(a, _, k)| (a.to_string(), k.to_string())).collect()
}

pub fn is_gnome_wayland() -> bool {
    if !cfg!(target_os = "linux") {
        return false;
    }
    let wayland = std::env::var("XDG_SESSION_TYPE").map(|v| v == "wayland").unwrap_or(false)
        || std::env::var_os("WAYLAND_DISPLAY").is_some();
    let gnome = std::env::var("XDG_CURRENT_DESKTOP").map(|v| v.to_uppercase().contains("GNOME")).unwrap_or(false);
    wayland && gnome
}

pub fn load(app: &AppHandle) -> Bindings {
    let state = app.state::<AppState>();
    let mut b = defaults();
    if let Ok(Some(json)) = state.store.get_kv("hotkeys") {
        if let Ok(saved) = serde_json::from_str::<Bindings>(&json) {
            for (k, v) in saved {
                if b.contains_key(&k) {
                    b.insert(k, v);
                }
            }
        }
    }
    b
}

pub fn info(app: &AppHandle) -> HotkeyInfo {
    let gnome = is_gnome_wayland();
    let errors = app.state::<AppState>().hotkey_errors.lock().clone();
    HotkeyInfo {
        mode: if gnome { "gnome" } else { "native" },
        installed: if gnome { gnome_installed() } else { true },
        bindings: load(app),
        labels: ACTIONS.iter().map(|(a, l, _)| (a.to_string(), l.to_string())).collect(),
        errors,
    }
}

/// Register the saved bindings. On GNOME Wayland this only refreshes the
/// installed GNOME shortcuts, if the user installed them.
pub fn apply(app: &AppHandle) {
    let bindings = load(app);
    let mut errors = Vec::new();
    if is_gnome_wayland() {
        if gnome_installed() {
            if let Err(e) = gnome_install(&bindings) {
                errors.push(format!("{e:#}"));
            }
        }
    } else {
        errors = native_register(app, &bindings);
    }
    *app.state::<AppState>().hotkey_errors.lock() = errors;
}

fn native_register(app: &AppHandle, bindings: &Bindings) -> Vec<String> {
    use tauri_plugin_global_shortcut::{GlobalShortcutExt, ShortcutState};
    let gs = app.global_shortcut();
    let _ = gs.unregister_all();
    let mut errors = Vec::new();
    for (action, accel) in bindings {
        if accel.trim().is_empty() {
            continue;
        }
        let action = action.clone();
        let res = gs.on_shortcut(accel.as_str(), move |app, _sc, ev| {
            if ev.state == ShortcutState::Pressed {
                crate::dispatch(app, &action);
            }
        });
        if let Err(e) = res {
            errors.push(format!("{accel}: {e}"));
        }
    }
    errors
}

// ---- GNOME custom keybindings -------------------------------------------

const MEDIA_KEYS: &str = "org.gnome.settings-daemon.plugins.media-keys";
const CUSTOM_SCHEMA: &str = "org.gnome.settings-daemon.plugins.media-keys.custom-keybinding";
const CUSTOM_BASE: &str = "/org/gnome/settings-daemon/plugins/media-keys/custom-keybindings/";

fn gsettings(args: &[&str]) -> Result<String> {
    let out = Command::new("gsettings").args(args).output().context("running gsettings")?;
    anyhow::ensure!(out.status.success(), "gsettings {}: {}", args.join(" "), String::from_utf8_lossy(&out.stderr).trim());
    Ok(String::from_utf8_lossy(&out.stdout).trim().to_string())
}

/// Parse a GVariant string array like `['/a/', '/b/']` or `@as []`.
fn parse_str_array(s: &str) -> Vec<String> {
    let mut out = Vec::new();
    let mut cur = String::new();
    let mut in_str = false;
    let mut chars = s.chars();
    while let Some(c) = chars.next() {
        match (in_str, c) {
            (false, '\'') => in_str = true,
            (true, '\\') => {
                if let Some(n) = chars.next() {
                    cur.push(n);
                }
            }
            (true, '\'') => {
                in_str = false;
                out.push(std::mem::take(&mut cur));
            }
            (true, c) => cur.push(c),
            _ => {}
        }
    }
    out
}

fn gv_str(s: &str) -> String {
    format!("'{}'", s.replace('\\', "\\\\").replace('\'', "\\'"))
}

fn gv_array(items: &[String]) -> String {
    if items.is_empty() {
        return "@as []".into();
    }
    format!("[{}]", items.iter().map(|s| gv_str(s)).collect::<Vec<_>>().join(", "))
}

fn is_ours(path: &str) -> bool {
    path.starts_with(&format!("{CUSTOM_BASE}reko-"))
}

fn gnome_installed() -> bool {
    gsettings(&["get", MEDIA_KEYS, "custom-keybindings"])
        .map(|s| parse_str_array(&s).iter().any(|p| is_ours(p)))
        .unwrap_or(false)
}

/// Convert a plugin-style accelerator ("Ctrl+Alt+PageUp") to GTK syntax ("<Control><Alt>Page_Up").
pub fn to_gtk_accel(accel: &str) -> Option<String> {
    let parts: Vec<&str> = accel.split('+').map(str::trim).filter(|p| !p.is_empty()).collect();
    let (key, mods) = parts.split_last()?;
    let mut out = String::new();
    for m in mods {
        out.push_str(match m.to_lowercase().as_str() {
            "ctrl" | "control" | "cmdorctrl" | "commandorcontrol" => "<Control>",
            "alt" | "option" => "<Alt>",
            "shift" => "<Shift>",
            "super" | "meta" | "cmd" | "command" => "<Super>",
            _ => return None,
        });
    }
    let k = key.strip_prefix("Key").filter(|r| r.len() == 1).unwrap_or(key);
    let k = k.strip_prefix("Digit").filter(|r| r.len() == 1).unwrap_or(k);
    let gtk = match k {
        "Space" => "space".to_string(),
        "Equal" | "=" => "equal".to_string(),
        "Minus" | "-" => "minus".to_string(),
        "PageUp" => "Page_Up".to_string(),
        "PageDown" => "Page_Down".to_string(),
        "ArrowUp" | "Up" => "Up".to_string(),
        "ArrowDown" | "Down" => "Down".to_string(),
        "ArrowLeft" | "Left" => "Left".to_string(),
        "ArrowRight" | "Right" => "Right".to_string(),
        "Comma" => "comma".to_string(),
        "Period" => "period".to_string(),
        "Slash" => "slash".to_string(),
        "Enter" | "Return" => "Return".to_string(),
        "Escape" => "Escape".to_string(),
        "Home" | "End" | "Insert" | "Delete" | "Tab" => k.to_string(),
        k if k.len() == 1 => k.to_lowercase(),
        k if k.starts_with('F') && k[1..].parse::<u8>().is_ok() => k.to_string(),
        _ => return None,
    };
    out.push_str(&gtk);
    Some(out)
}

fn launch_command() -> String {
    // Inside an AppImage the binary lives in a temporary mount; point at the AppImage itself.
    let exe = std::env::var("APPIMAGE")
        .ok()
        .or_else(|| std::env::current_exe().ok().map(|p| p.to_string_lossy().into_owned()))
        .unwrap_or_else(|| "reko".into());
    format!("'{}'", exe.replace('\'', "'\\''"))
}

pub fn gnome_install(bindings: &Bindings) -> Result<()> {
    let mut list: Vec<String> =
        parse_str_array(&gsettings(&["get", MEDIA_KEYS, "custom-keybindings"])?).into_iter().filter(|p| !is_ours(p)).collect();
    let cmd = launch_command();
    for (action, label, _) in ACTIONS {
        let Some(accel) = bindings.get(*action) else { continue };
        if accel.trim().is_empty() {
            continue;
        }
        let gtk = to_gtk_accel(accel).with_context(|| format!("can't use {accel} as a GNOME shortcut"))?;
        let path = format!("{CUSTOM_BASE}reko-{action}/");
        let schema = format!("{CUSTOM_SCHEMA}:{path}");
        gsettings(&["set", &schema, "name", &gv_str(&format!("Reko: {label}"))])?;
        gsettings(&["set", &schema, "command", &gv_str(&format!("{cmd} --action {action}"))])?;
        gsettings(&["set", &schema, "binding", &gv_str(&gtk)])?;
        list.push(path);
    }
    gsettings(&["set", MEDIA_KEYS, "custom-keybindings", &gv_array(&list)])?;
    Ok(())
}

pub fn gnome_remove() -> Result<()> {
    let all = parse_str_array(&gsettings(&["get", MEDIA_KEYS, "custom-keybindings"])?);
    for p in all.iter().filter(|p| is_ours(p)) {
        let _ = Command::new("gsettings").args(["reset-recursively", &format!("{CUSTOM_SCHEMA}:{p}")]).status();
    }
    let keep: Vec<String> = all.into_iter().filter(|p| !is_ours(p)).collect();
    gsettings(&["set", MEDIA_KEYS, "custom-keybindings", &gv_array(&keep)])?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn gtk_accels() {
        assert_eq!(to_gtk_accel("Ctrl+Alt+Space").unwrap(), "<Control><Alt>space");
        assert_eq!(to_gtk_accel("Ctrl+Alt+PageUp").unwrap(), "<Control><Alt>Page_Up");
        assert_eq!(to_gtk_accel("Ctrl+Shift+KeyR").unwrap(), "<Control><Shift>r");
        assert_eq!(to_gtk_accel("Alt+F5").unwrap(), "<Alt>F5");
        assert!(to_gtk_accel("Hyper+X").is_none());
    }

    #[test]
    fn gvariant_arrays() {
        assert_eq!(parse_str_array("@as []"), Vec::<String>::new());
        assert_eq!(parse_str_array("['/a/', '/b\\'c/']"), vec!["/a/".to_string(), "/b'c/".to_string()]);
        assert_eq!(gv_array(&["/a/".into()]), "['/a/']");
    }
}
