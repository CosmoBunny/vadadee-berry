#![warn(clippy::all, rust_2018_idioms)]

pub mod action_tab;
pub mod animation;
pub mod app;
pub mod audio_extract;
pub mod av_ui;
pub mod blend;
pub mod canvas;
pub mod collab;
pub mod commands;
pub mod cv;
pub mod document;
pub mod export_audio;
pub mod export_render;
pub mod export_types;
pub mod export_worker;
pub mod fonts;
pub mod gradient_ui;
pub mod history;
pub mod icons;
pub mod io;
pub mod layer_cache;
pub mod left_dock;
#[cfg(not(any(target_os = "android", target_os = "ios")))]
pub mod mcp;
pub mod node_editor_ui;
pub mod path_physics;
pub mod perf;
pub mod platform;
pub mod raster;
pub mod recorder;
pub mod render;
pub mod render_pipeline;
#[cfg(not(any(target_os = "android", target_os = "ios")))]
pub mod screen_capture;
pub mod selection;
pub mod shading;
pub mod spatial_index;
pub mod state;
pub mod sys_stats;
pub mod text_glyph;
pub mod theme;
pub mod tools;
pub mod ui;
pub mod vblua;
pub mod video_decode;

use app::VadadeeBerryApp;

/// Must match `eframe::NativeOptions::multisampling` — shading WGSL pipelines use the same MSAA count as egui.
pub const VIEWPORT_MSAA_SAMPLES: u32 = 4;

/// Studio mark from `assets/logo.svg` (left 100×100 tile). Used as the window/taskbar icon.
#[cfg(not(target_os = "android"))]
fn app_icon() -> egui::IconData {
    let image = image::load_from_memory(include_bytes!("../assets/icon_studio.png"))
        .expect("assets/icon_studio.png")
        .into_rgba8();
    let (width, height) = image.dimensions();
    egui::IconData {
        rgba: image.into_raw(),
        width,
        height,
    }
}

fn native_options() -> eframe::NativeOptions {
    #[cfg(target_os = "android")]
    {
        eframe::NativeOptions {
            viewport: egui::ViewportBuilder::default()
                .with_title("Vadadee Berry")
                .with_fullscreen(true),
            multisampling: VIEWPORT_MSAA_SAMPLES as u16,
            ..Default::default()
        }
    }
    #[cfg(not(target_os = "android"))]
    {
        eframe::NativeOptions {
            viewport: egui::ViewportBuilder::default()
                .with_inner_size([1400.0, 900.0])
                .with_min_inner_size([800.0, 500.0])
                .with_title("Vadadee Berry — vector editor")
                .with_icon(app_icon()),
            multisampling: VIEWPORT_MSAA_SAMPLES as u16,
            ..Default::default()
        }
    }
}

/// Silence alsa-lib's default stderr error handler on Linux.
///
/// cpal/rodio retry audio device opens and xrun recovery; when the device is
/// busy/unavailable alsa-lib prints to stderr on every attempt, which floods
/// systemd-journald and burns CPU. We surface errors through our own rate-limited
/// logging instead.
#[cfg(target_os = "linux")]
fn silence_alsa_error_handler() {
    use std::ffi::c_int;
    use std::sync::Once;
    static ONCE: Once = Once::new();
    ONCE.call_once(|| {
        // C-variadic fn definitions are unstable in Rust; a non-variadic fn with
        // the same leading args is ABI-compatible on Linux (extra args ignored).
        unsafe extern "C" fn silent_alsa_handler(
            _file: *const std::ffi::c_char,
            _line: c_int,
            _function: *const std::ffi::c_char,
            _err: c_int,
            _fmt: *const std::ffi::c_char,
        ) {
        }
        unsafe extern "C" {
            fn snd_lib_error_set_handler(
                handler: Option<unsafe extern "C" fn()>,
            ) -> c_int;
        }
        let handler: unsafe extern "C" fn() =
            unsafe { std::mem::transmute(silent_alsa_handler as *const ()) };
        unsafe {
            snd_lib_error_set_handler(Some(handler));
        }
    });
}

fn init_logging() {
    #[cfg(target_os = "linux")]
    silence_alsa_error_handler();
    #[cfg(target_os = "android")]
    {
        android_logger::init_once(
            android_logger::Config::default().with_max_level(log::LevelFilter::Info),
        );
    }
    #[cfg(all(not(target_os = "android"), not(target_arch = "wasm32")))]
    {
        let _ = env_logger::Builder::from_env(env_logger::Env::default().default_filter_or("info"))
            .filter_module("egui_winit::clipboard", log::LevelFilter::Off)
            .filter_module("symphonia_format_isomp4", log::LevelFilter::Off)
            .filter_module("symphonia_bundle", log::LevelFilter::Off)
            // probe reach EOF spam on tiny/non-audio files (e.g. still images on Video tracks)
            .filter_module("symphonia_core", log::LevelFilter::Off)
            .filter_module("symphonia_core::probe", log::LevelFilter::Off)
            .filter_module("symphonia", log::LevelFilter::Off)
            // usvg spams WARN for every SVG text element using a font not in its DB;
            // our canvas handles font loading separately so this is always safe to mute.
            .filter_module("usvg::parser::text", log::LevelFilter::Off)
            // Portal ScreenCast / zbus Request noise during capture (Linux).
            // zbus INFO/WARN about proxy cache + GetAll is noise, not a real failure.
            .filter_module("zbus", log::LevelFilter::Error)
            .filter_module("zbus::proxy", log::LevelFilter::Error)
            .filter_module("zbus::connection", log::LevelFilter::Error)
            .filter_module("ashpd", log::LevelFilter::Warn)
            // rodio underrun spam while UI is busy
            .filter_module("rodio", log::LevelFilter::Error)
            .filter_module("cpal", log::LevelFilter::Error)
            .try_init();
    }
}

/// Desktop entry (Linux, Windows, macOS).
pub fn run_desktop() -> eframe::Result<()> {
    init_logging();
    eframe::run_native(
        "vadadee-berry",
        native_options(),
        Box::new(|cc| Ok(Box::new(VadadeeBerryApp::new(cc)))),
    )
}

/// iOS host entry, called once from the Swift application shell on the main
/// thread (winit's iOS backend requires the event loop on the main thread).
/// eframe drives the editor from here and never returns.
#[cfg(target_os = "ios")]
#[unsafe(no_mangle)]
pub extern "C" fn vadadee_berry_ios_main() {
    if let Err(err) = run_desktop() {
        log::error!("eframe exited with error: {err}");
    }
}

#[cfg(target_os = "android")]
pub static ANDROID_APP: std::sync::OnceLock<winit::platform::android::activity::AndroidApp> =
    std::sync::OnceLock::new();

#[cfg(target_os = "android")]
#[unsafe(no_mangle)]
fn android_main(app: winit::platform::android::activity::AndroidApp) {
    init_logging();
    ANDROID_APP.set(app.clone()).ok();
    let mut options = native_options();
    options.android_app = Some(app);
    if let Err(err) = eframe::run_native(
        "vadadee-berry",
        options,
        Box::new(|cc| Ok(Box::new(VadadeeBerryApp::new(cc)))),
    ) {
        log::error!("eframe exited with error: {err}");
    }
}
