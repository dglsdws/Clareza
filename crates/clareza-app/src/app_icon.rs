//! Window icon. `eframe` shrinks a single image to every size; in this module
//! the window uses the drawing for each size from the `.exe` (see `build.rs`).
//! On macOS the icon is the one of the `.app` (`clareza-icon.icns`), which has
//! the margin that the Dock expects.

use eframe::egui;

/// For `eframe`: none on Windows, where [`set`] sets it, and on macOS.
pub fn data() -> egui::IconData {
    #[cfg(any(windows, target_os = "macos"))]
    return egui::IconData::default();
    #[cfg(not(any(windows, target_os = "macos")))]
    eframe::icon_data::from_png_bytes(include_bytes!(
        "../../../images/clareza/png/clareza-icon-1024.png"
    ))
    .unwrap_or_default()
}

#[cfg(windows)]
pub fn set(cc: &eframe::CreationContext<'_>) {
    use winit::dpi::PhysicalSize;
    use winit::platform::windows::{IconExtWindows, WindowExtWindows};
    use winit::window::Icon;

    let Some(window) = cc.winit_window() else {
        return;
    };
    // 16 in the title bar and 32 in the taskbar, at the screen scale.
    let load = |points: f64| {
        let px = (points * window.scale_factor()).round() as u32;
        Icon::from_resource(1, Some(PhysicalSize::new(px, px))).ok()
    };
    window.set_window_icon(load(16.0));
    window.set_taskbar_icon(load(32.0));
}

#[cfg(not(windows))]
pub fn set(_: &eframe::CreationContext<'_>) {}
