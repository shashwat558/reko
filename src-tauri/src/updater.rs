//! Updates from GitHub Releases, verified against the public key in
//! tauri.conf.json before anything is installed.
//!
//! Windows, macOS and the Linux AppImage replace themselves. A .deb or .rpm
//! install can't (the package manager owns those files), so there the update
//! only links to the release page.

use crate::state::AppState;
use anyhow::{anyhow, Result};
use serde::Serialize;
use std::time::Duration;
use tauri::{AppHandle, Emitter, Manager};
use tauri_plugin_updater::UpdaterExt;

pub const RELEASES: &str = "https://github.com/shashwat558/reko/releases/latest";
const AUTO_KEY: &str = "check_updates";

#[derive(Serialize, Clone, Debug)]
#[serde(rename_all = "camelCase")]
pub struct UpdateInfo {
    pub version: String,
    pub current: String,
    pub notes: Option<String>,
    /// False for .deb/.rpm installs: download from `url` instead.
    pub can_install: bool,
    pub url: String,
}

#[derive(Serialize, Clone)]
struct Progress {
    received: u64,
    total: Option<u64>,
}

/// Can this copy of Reko replace itself?
fn self_updating() -> bool {
    if cfg!(target_os = "linux") {
        // The AppImage runtime sets $APPIMAGE to the file being run.
        std::env::var_os("APPIMAGE").is_some()
    } else {
        true
    }
}

pub fn auto_enabled(app: &AppHandle) -> bool {
    let store = &app.state::<AppState>().store;
    store.get_kv(AUTO_KEY).ok().flatten().map(|v| v != "false").unwrap_or(true)
}

pub fn set_auto(app: &AppHandle, on: bool) -> Result<()> {
    app.state::<AppState>().store.set_kv(AUTO_KEY, if on { "true" } else { "false" })
}

pub async fn check(app: &AppHandle) -> Result<Option<UpdateInfo>> {
    let update = app.updater()?.check().await.map_err(|e| {
        log::info!("update check: {e}");
        anyhow!("Couldn't check for updates. Check your internet connection and try again.")
    })?;
    Ok(update.map(|u| UpdateInfo {
        version: u.version.clone(),
        current: u.current_version.clone(),
        notes: u.body.clone().filter(|b| !b.trim().is_empty()),
        can_install: self_updating(),
        url: RELEASES.into(),
    }))
}

/// Download, verify and install the update, then restart into it.
pub async fn install(app: &AppHandle) -> Result<()> {
    if !self_updating() {
        return Err(anyhow!("this copy of Reko was installed with a package manager; download the new version from {RELEASES}"));
    }
    let update = app.updater()?.check().await?.ok_or_else(|| anyhow!("no update available"))?;
    let mut received = 0u64;
    let handle = app.clone();
    update
        .download_and_install(
            move |chunk, total| {
                received += chunk as u64;
                let _ = handle.emit("reko:update-progress", Progress { received, total });
            },
            || {},
        )
        .await?;
    log::info!("update to {} installed, restarting", update.version);
    crate::prompter::save_geometry(app);
    app.restart();
}

/// Check shortly after start and then twice a day, telling the library window
/// when something new is out.
pub fn spawn_auto_check(app: AppHandle) {
    if cfg!(debug_assertions) {
        return; // dev builds would always look out of date
    }
    tauri::async_runtime::spawn(async move {
        tokio::time::sleep(Duration::from_secs(20)).await;
        loop {
            if auto_enabled(&app) {
                match check(&app).await {
                    Ok(Some(info)) => {
                        log::info!("update available: {}", info.version);
                        let _ = app.emit_to("main", "reko:update-available", &info);
                    }
                    Ok(None) => log::debug!("up to date"),
                    Err(e) => log::info!("update check failed: {e:#}"),
                }
            }
            tokio::time::sleep(Duration::from_secs(12 * 3600)).await;
        }
    });
}
