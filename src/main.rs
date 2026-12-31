#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

#[cfg(target_os = "ios")]
use nsh_platform_ios as native;
#[cfg(target_os = "linux")]
use nsh_platform_linux as native;
#[cfg(target_os = "macos")]
use nsh_platform_macos as native;
#[cfg(target_os = "windows")]
use nsh_platform_windows as native;

#[cfg(target_os = "macos")]
mod mac_editor;

#[cfg(target_os = "macos")]
fn set_app_icon() {
    use native::{
        objc2::{AnyThread, MainThreadMarker},
        objc2_app_kit::{NSApplication, NSImage},
        objc2_foundation::NSData,
    };

    let mt = MainThreadMarker::new().expect("Dusk starts on the main thread");
    let data = NSData::with_bytes(include_bytes!("../assets/icon.png"));
    if let Some(icon) = NSImage::initWithData(NSImage::alloc(), &data) {
        // SAFETY: AppKit receives a valid image on the main thread.
        unsafe { NSApplication::sharedApplication(mt).setApplicationIconImage(Some(&icon)) };
    }
}

#[cfg(target_os = "ios")]
fn main() {
    native::run_app(native::AppSource::Rust(dusk::root()), Default::default());
}

#[cfg(not(target_os = "ios"))]
fn main() -> std::process::ExitCode {
    #[cfg(target_os = "macos")]
    set_app_icon();
    #[cfg(target_os = "macos")]
    let _editor_menu = mac_editor::EditorMenu::install();
    let options = native::AppOptions {
        title: "Dusk".into(),
        app_id: "app.dusk.notes".into(),
        size: (1160, 784),
        appearance: native::Appearance::Dark,
        limits: native::Limits::standalone(),
        ..Default::default()
    };
    let code = native::run_app(native::AppSource::Rust(dusk::root()), options);
    #[cfg(target_os = "linux")]
    return std::process::ExitCode::from(code.get());
    #[cfg(not(target_os = "linux"))]
    code
}
