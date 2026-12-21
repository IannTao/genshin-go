//! Runs the Rust application directly on the machine's native backend.

#![cfg_attr(target_os = "windows", windows_subsystem = "windows")]

#[cfg(target_os = "linux")]
use nsh_platform_linux as platform;
#[cfg(target_os = "macos")]
use nsh_platform_macos as platform;
#[cfg(target_os = "windows")]
use nsh_platform_windows as platform;

/// Development-build window/taskbar icon (`cargo run` and `nsh run` compile
/// this entry directly, so no packaged `nsh\icon.ico` sits next to the exe):
/// walk up from the exe (and the working directory) to the workspace root
/// holding `docs/design/icons/app-icon.ico`, the export of `nsh.json`
/// `"icon"`. The packaged runner reads its own `nsh\icon.ico` instead, and
/// Windows prefers the executable's embedded icon when it has one, so a
/// missing file here only falls back to the platform default icon.
#[cfg(any(target_os = "windows", target_os = "macos"))]
fn app_icon_path() -> Option<std::path::PathBuf> {
    let mut candidates = Vec::new();
    if let Ok(exe) = std::env::current_exe() {
        for ancestor in exe.ancestors() {
            candidates.push(ancestor.join("docs/design/icons/app-icon.ico"));
        }
    }
    if let Ok(cwd) = std::env::current_dir() {
        candidates.push(cwd.join("docs/design/icons/app-icon.ico"));
    }
    candidates.into_iter().find(|path| path.is_file())
}

#[cfg(any(target_os = "linux", target_os = "macos", target_os = "windows"))]
fn main() -> impl std::process::Termination {
    #[cfg(target_os = "windows")]
    {
        nsh_app_genshin_go::prepare_desktop_environment();
        if let Some(code) = nsh_app_genshin_go::prepare_desktop_guard() {
            std::process::exit(code);
        }
    }
    let _log_directory = genshin_go_workbench::logging::init();
    #[cfg(target_os = "windows")]
    if let Some(code) = nsh_app_genshin_go::prepare_desktop_host() {
        std::process::exit(code);
    }
    #[cfg(target_os = "windows")]
    nsh_app_genshin_go::enable_desktop_self_elevation();
    #[cfg(target_os = "windows")]
    if let Some(code) = nsh_app_genshin_go::prepare_desktop_instance() {
        std::process::exit(code);
    }
    // The hidden title bar, its height and the window's minimum size come
    // from `main_window_options`, the same launch options `nsh run` and the
    // packaged runners read from `nsh.json` `"window"`.
    platform::run_app(
        platform::AppSource::Rust(
            platform::Root::of::<nsh_app_genshin_go::App>()
                .main_window(nsh_app_genshin_go::main_window_options()),
        ),
        platform::AppOptions {
            title: "Genshin-Go".to_owned(),
            #[cfg(any(target_os = "linux", target_os = "windows"))]
            app_id: "com.example.genshingo".to_owned(),
            #[cfg(any(target_os = "macos", target_os = "windows"))]
            icon: app_icon_path(),
            size: nsh_app_genshin_go::WINDOW_SIZE,
            // Single-instance is owned by `genshin_go_workbench::instance`
            // keyed by the resolved data directory, not by the app id.
            #[cfg(target_os = "windows")]
            single_instance: false,
            ..Default::default()
        },
    )
}

#[cfg(not(any(target_os = "linux", target_os = "macos", target_os = "windows")))]
compile_error!(
    "Run this binary on macOS, Windows or Linux; use the TSX entry with nsh run for iOS and Android."
);
