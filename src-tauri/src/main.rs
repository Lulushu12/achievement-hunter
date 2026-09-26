#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

fn main() {
    // WebKitGTK on NVIDIA + Wayland: the DMA-BUF renderer crashes (Error 71) and disabling it
    // entirely leaves smeared trails in the transparent overlay. Shared-memory DMA-BUF avoids both.
    #[cfg(target_os = "linux")]
    if std::env::var_os("WEBKIT_DMABUF_RENDERER_FORCE_SHM").is_none() {
        std::env::set_var("WEBKIT_DISABLE_DMABUF_RENDERER", "0");
        std::env::set_var("WEBKIT_DMABUF_RENDERER_FORCE_SHM", "1");
    }
    achievement_hunter_lib::run()
}
