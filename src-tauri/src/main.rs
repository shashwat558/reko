#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

fn main() {
    #[cfg(target_os = "linux")]
    {
        // Native Wayland does not let apps keep a window above others, which a
        // prompter needs. XWayland does, so run the UI there unless asked not to.
        if std::env::var_os("REKO_NATIVE_WAYLAND").is_none() {
            std::env::set_var("GDK_BACKEND", "x11");
        }
        // Avoids blank webviews on hybrid Intel/NVIDIA laptops.
        if std::env::var_os("WEBKIT_DISABLE_DMABUF_RENDERER").is_none() {
            std::env::set_var("WEBKIT_DISABLE_DMABUF_RENDERER", "1");
        }
    }
    reko_lib::run()
}
