mod follow;
mod gamepad;
mod hotkeys;
#[cfg(target_os = "macos")]
mod macos;
mod models;
mod prompter;
mod remote;
mod state;
mod store;
mod voice;

use state::AppState;
use store::{Script, ScriptMeta, Store};
use tauri::menu::{Menu, MenuItem, PredefinedMenuItem};
use tauri::tray::TrayIconBuilder;
use tauri::{AppHandle, Emitter, Manager, WindowEvent};

type CmdResult<T> = Result<T, String>;

fn err<E: std::fmt::Display>(e: E) -> String {
    format!("{e:#}")
}

/// Run a named action from a hotkey, the tray or the command line.
/// Window-level actions are handled here; scrolling ones go to the prompter.
pub fn dispatch(app: &AppHandle, action: &str) {
    match action {
        "visibility" => prompter::toggle_visibility(app),
        "lock" => prompter::toggle_locked(app),
        "close" => prompter::close(app),
        "show-main" => show_main(app),
        "remote" => {
            show_main(app);
            let _ = app.emit_to("main", "reko:show-remote", ());
        }
        _ => {
            if prompter::window(app).is_none() {
                if action == "toggle" {
                    prompter::toggle_visibility(app);
                }
                return;
            }
            let _ = app.emit_to(prompter::LABEL, "reko:action", action);
        }
    }
}

fn show_main(app: &AppHandle) {
    if let Some(w) = app.get_webview_window("main") {
        let _ = w.unminimize();
        let _ = w.show();
        let _ = w.set_focus();
    }
}

fn handle_args(app: &AppHandle, args: &[String]) {
    if let Some(action) = args.iter().position(|a| a == "--action").and_then(|i| args.get(i + 1)) {
        dispatch(app, action);
    } else {
        show_main(app);
    }
}

// ---- commands -------------------------------------------------------------

#[tauri::command]
fn list_scripts(state: tauri::State<AppState>) -> CmdResult<Vec<ScriptMeta>> {
    state.store.list().map_err(err)
}

#[tauri::command]
fn get_script(state: tauri::State<AppState>, id: String) -> CmdResult<Option<Script>> {
    state.store.get(&id).map_err(err)
}

#[tauri::command]
fn create_script(state: tauri::State<AppState>, title: String, body: String) -> CmdResult<Script> {
    state.store.create(&title, &body).map_err(err)
}

#[tauri::command]
fn update_script(app: AppHandle, state: tauri::State<AppState>, id: String, title: String, body: String) -> CmdResult<i64> {
    let t = state.store.update(&id, &title, &body).map_err(err)?;
    let _ = app.emit_to(prompter::LABEL, "reko:script-updated", &id);
    Ok(t)
}

#[tauri::command]
fn delete_script(app: AppHandle, state: tauri::State<AppState>, id: String) -> CmdResult<()> {
    state.store.delete(&id).map_err(err)?;
    if state.current.lock().as_deref() == Some(id.as_str()) {
        prompter::close(&app);
    }
    Ok(())
}

#[tauri::command]
fn get_setting(state: tauri::State<AppState>, key: String) -> CmdResult<Option<String>> {
    state.store.get_kv(&format!("setting:{key}")).map_err(err)
}

#[tauri::command]
fn set_setting(state: tauri::State<AppState>, key: String, value: String) -> CmdResult<()> {
    state.store.set_kv(&format!("setting:{key}"), &value).map_err(err)
}

#[tauri::command]
fn open_prompter(app: AppHandle, id: String) -> CmdResult<()> {
    prompter::open(&app, id).map_err(err)
}

#[tauri::command]
fn current_script(state: tauri::State<AppState>) -> Option<String> {
    state.current.lock().clone()
}

#[tauri::command]
fn prompter_open(app: AppHandle) -> bool {
    prompter::window(&app).is_some()
}

#[tauri::command]
fn run_action(app: AppHandle, action: String) {
    dispatch(&app, &action);
}

#[tauri::command]
fn set_locked(app: AppHandle, locked: bool) -> CmdResult<()> {
    prompter::set_locked(&app, locked).map_err(err)
}

#[tauri::command]
fn is_locked(state: tauri::State<AppState>) -> bool {
    *state.locked.lock()
}

#[tauri::command]
fn list_monitors(app: AppHandle) -> Vec<prompter::MonitorInfo> {
    prompter::monitors(&app)
}

#[tauri::command]
fn prompter_to_monitor(app: AppHandle, index: usize, fullscreen: bool) -> CmdResult<()> {
    prompter::to_monitor(&app, index, fullscreen).map_err(err)
}

#[tauri::command]
fn snap_to_camera(app: AppHandle) -> CmdResult<()> {
    prompter::snap_to_camera(&app).map_err(err)
}

#[tauri::command]
fn hotkey_info(app: AppHandle) -> hotkeys::HotkeyInfo {
    hotkeys::info(&app)
}

#[tauri::command]
fn set_hotkeys(app: AppHandle, state: tauri::State<AppState>, bindings: hotkeys::Bindings) -> CmdResult<hotkeys::HotkeyInfo> {
    state.store.set_kv("hotkeys", &serde_json::to_string(&bindings).map_err(err)?).map_err(err)?;
    hotkeys::apply(&app);
    Ok(hotkeys::info(&app))
}

#[tauri::command]
fn install_gnome_hotkeys(app: AppHandle) -> CmdResult<hotkeys::HotkeyInfo> {
    hotkeys::gnome_install(&hotkeys::load(&app)).map_err(err)?;
    Ok(hotkeys::info(&app))
}

#[tauri::command]
fn remove_gnome_hotkeys(app: AppHandle) -> CmdResult<hotkeys::HotkeyInfo> {
    hotkeys::gnome_remove().map_err(err)?;
    Ok(hotkeys::info(&app))
}

#[tauri::command]
fn read_text_file(path: String) -> CmdResult<String> {
    let bytes = std::fs::read(&path).map_err(err)?;
    if bytes.len() > 5 * 1024 * 1024 {
        return Err("That file is over 5 MB, which is too big for a script.".into());
    }
    Ok(String::from_utf8_lossy(&bytes).replace("\r\n", "\n"))
}

#[tauri::command]
fn write_text_file(path: String, contents: String) -> CmdResult<()> {
    std::fs::write(&path, contents).map_err(err)
}

#[tauri::command]
fn list_models() -> Vec<models::ModelInfo> {
    models::list()
}

#[tauri::command]
async fn install_model(app: AppHandle, id: String) -> CmdResult<Vec<models::ModelInfo>> {
    {
        let state = app.state::<AppState>();
        let mut d = state.downloading.lock();
        if d.is_some() {
            return Err("Another download is running.".into());
        }
        *d = Some(id.clone());
    }
    let a = app.clone();
    let res = tauri::async_runtime::spawn_blocking(move || models::install(&a, &id)).await;
    *app.state::<AppState>().downloading.lock() = None;
    res.map_err(err)?.map_err(err)?;
    Ok(models::list())
}

#[tauri::command]
fn cancel_download() {
    models::cancel();
}

#[tauri::command]
fn remove_model(id: String) -> CmdResult<Vec<models::ModelInfo>> {
    models::remove(&id).map_err(err)?;
    Ok(models::list())
}

#[tauri::command]
fn list_inputs() -> Vec<voice::InputDevice> {
    voice::input_devices()
}

#[tauri::command]
async fn start_voice(app: AppHandle, opts: voice::StartOptions) -> CmdResult<()> {
    if let Some(old) = app.state::<AppState>().voice.lock().take() {
        old.stop();
    }
    let a = app.clone();
    let session = tauri::async_runtime::spawn_blocking(move || voice::start(a, opts)).await.map_err(err)?.map_err(err)?;
    *app.state::<AppState>().voice.lock() = Some(session);
    Ok(())
}

#[tauri::command]
fn stop_voice(state: tauri::State<AppState>) {
    if let Some(s) = state.voice.lock().take() {
        s.stop();
    }
}

#[tauri::command]
fn voice_set_word(state: tauri::State<AppState>, word: usize) {
    if let Some(s) = state.voice.lock().as_ref() {
        s.set_word(word);
    }
}

#[tauri::command]
fn capture_info(app: AppHandle) -> serde_json::Value {
    serde_json::json!({ "support": prompter::capture_support(), "enabled": prompter::capture_protection(&app) })
}

#[tauri::command]
fn set_capture_protection(app: AppHandle, enabled: bool) -> CmdResult<()> {
    prompter::set_capture_protection(&app, enabled).map_err(err)
}

// Async so the macOS notch lookup can hop to the main thread without blocking it.
#[tauri::command]
async fn dock_top(app: AppHandle, enabled: bool) -> CmdResult<prompter::DockInfo> {
    prompter::dock_top(&app, enabled).map_err(err)
}

#[tauri::command]
async fn remote_start(app: AppHandle) -> CmdResult<remote::RemoteInfo> {
    if let Some(r) = app.state::<AppState>().remote.lock().as_ref() {
        return Ok(r.info());
    }
    let r = remote::start(app.clone()).await.map_err(err)?;
    let info = r.info();
    *app.state::<AppState>().remote.lock() = Some(r);
    Ok(info)
}

#[tauri::command]
fn remote_stop(app: AppHandle) {
    if let Some(r) = app.state::<AppState>().remote.lock().take() {
        r.stop(&app);
    }
}

#[tauri::command]
fn remote_info(state: tauri::State<AppState>) -> remote::RemoteInfo {
    state.remote.lock().as_ref().map(|r| r.info()).unwrap_or(remote::RemoteInfo { running: false, url: None, qr_svg: None, clients: 0 })
}

#[tauri::command]
fn gamepads() -> Vec<String> {
    gamepad::connected()
}

#[tauri::command]
fn platform_info() -> serde_json::Value {
    serde_json::json!({
        "os": std::env::consts::OS,
        "gnomeWayland": hotkeys::is_gnome_wayland(),
    })
}

// ---- app ------------------------------------------------------------------

fn build_tray(app: &AppHandle) -> tauri::Result<()> {
    let open = MenuItem::with_id(app, "show-main", "Open Reko", true, None::<&str>)?;
    let toggle = MenuItem::with_id(app, "toggle", "Play / pause", true, None::<&str>)?;
    let vis = MenuItem::with_id(app, "visibility", "Show / hide prompter", true, None::<&str>)?;
    let lock = MenuItem::with_id(app, "lock", "Lock / unlock prompter", true, None::<&str>)?;
    let close = MenuItem::with_id(app, "close", "Close prompter", true, None::<&str>)?;
    let remote = MenuItem::with_id(app, "remote", "Phone remote…", true, None::<&str>)?;
    let quit = MenuItem::with_id(app, "quit", "Quit Reko", true, None::<&str>)?;
    let sep = PredefinedMenuItem::separator(app)?;
    let sep2 = PredefinedMenuItem::separator(app)?;
    let menu = Menu::with_items(app, &[&open, &remote, &sep, &toggle, &vis, &lock, &close, &sep2, &quit])?;
    TrayIconBuilder::with_id("reko")
        .icon(app.default_window_icon().cloned().expect("icon"))
        .tooltip("Reko")
        .menu(&menu)
        .show_menu_on_left_click(true)
        .on_menu_event(|app, event| match event.id.as_ref() {
            "quit" => {
                prompter::save_geometry(app);
                app.exit(0);
            }
            other => dispatch(app, other),
        })
        .build(app)?;
    Ok(())
}

/// `reko --install-model <id>`
pub fn install_model_cli(id: &str) -> anyhow::Result<()> {
    models::install_with(id, &|r, t, stage| eprint!("\r{stage} {:.1}/{:.1} MB   ", r as f64 / 1e6, t as f64 / 1e6))?;
    eprintln!("\ninstalled {id}: {}", models::installed(id));
    Ok(())
}

pub fn gate_test(wav: &str) -> anyhow::Result<()> {
    voice::gate_test(wav)
}

pub fn mic_test(secs: u64) -> anyhow::Result<()> {
    voice::mic_test(secs)
}

/// `reko --voice-test <model id> <file.wav> [script text]`
pub fn voice_test(args: &[String]) -> anyhow::Result<()> {
    let model = args.first().ok_or_else(|| anyhow::anyhow!("model id"))?;
    let wav = args.get(1).ok_or_else(|| anyhow::anyhow!("wav file"))?;
    voice::file_test(model, wav, args.get(2).map(String::as_str))
}

#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn run() {
    env_logger::Builder::from_env(env_logger::Env::default().default_filter_or("info")).init();
    let store = Store::open().expect("opening the Reko library");

    tauri::Builder::default()
        .plugin(tauri_plugin_single_instance::init(|app, args, _cwd| handle_args(app, &args)))
        .plugin(tauri_plugin_global_shortcut::Builder::new().build())
        .plugin(tauri_plugin_dialog::init())
        .manage(AppState::new(store))
        .setup(|app| {
            let handle = app.handle().clone();
            build_tray(&handle)?;
            if let Some(main) = handle.get_webview_window("main") {
                // Same XWayland quirk as the prompter: re-apply the initial size.
                let m = main.clone();
                std::thread::spawn(move || {
                    std::thread::sleep(std::time::Duration::from_millis(120));
                    let _ = m.set_size(tauri::LogicalSize::new(1180.0, 760.0));
                    let _ = m.center();
                });
            }
            hotkeys::apply(&handle);
            gamepad::spawn(handle.clone());
            let args: Vec<String> = std::env::args().collect();
            if args.iter().any(|a| a == "--action") {
                handle_args(&handle, &args);
            }
            Ok(())
        })
        .on_window_event(|win, ev| {
            // Closing the library keeps Reko in the tray so hotkeys keep working.
            if win.label() == "main" {
                if let WindowEvent::CloseRequested { api, .. } = ev {
                    api.prevent_close();
                    let _ = win.hide();
                }
            }
        })
        .invoke_handler(tauri::generate_handler![
            list_scripts,
            get_script,
            create_script,
            update_script,
            delete_script,
            get_setting,
            set_setting,
            open_prompter,
            current_script,
            prompter_open,
            run_action,
            set_locked,
            is_locked,
            list_monitors,
            prompter_to_monitor,
            snap_to_camera,
            hotkey_info,
            set_hotkeys,
            install_gnome_hotkeys,
            remove_gnome_hotkeys,
            read_text_file,
            write_text_file,
            platform_info,
            list_models,
            install_model,
            cancel_download,
            remove_model,
            list_inputs,
            start_voice,
            stop_voice,
            voice_set_word,
            capture_info,
            set_capture_protection,
            dock_top,
            remote_start,
            remote_stop,
            remote_info,
            gamepads,
        ])
        .run(tauri::generate_context!())
        .expect("error while running Reko");
}
