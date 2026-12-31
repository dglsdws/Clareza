//! Clareza — BIM viewer and coordination tool.

#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod app;
mod app_icon;
mod awake;
mod dock;
mod file_dialog;
mod gpu;
mod mark;
mod open_files;
mod overlay;
mod picking;
mod prefs;
mod renderer;
mod theme;
mod viewcube;
mod walk;

use clareza_core::{
    camera, clashes, clearance, colorize, index, issues, measure, naming, rules, scene, section,
    session, table,
};

/// Name of the preferences folder; the window title is another.
const APP_ID: &str = "clareza";

/// Leaves the folder of the file that was double-clicked, where Windows starts
/// the program: a library the graphics card looks for by name alone would also
/// be looked for there, and a project's folder could bring a false one. Before
/// anything else, with the files to open already in full.
fn leave_folder(files: impl Iterator<Item = std::ffi::OsString>) -> Vec<std::path::PathBuf> {
    let files = files.map(std::path::PathBuf::from);
    let files = files
        .map(|f| std::path::absolute(&f).unwrap_or(f))
        .collect();
    if cfg!(windows)
        && let Ok(own) = std::env::current_exe()
        && let Some(folder) = own.parent()
    {
        let _ = std::env::set_current_dir(folder);
    }
    files
}

fn main() -> eframe::Result {
    let initial = leave_folder(std::env::args_os().skip(1));
    // Performance measurement (CLAREZA_BENCH): no vsync, to measure the real
    // time of each frame.
    let mut wgpu_options = eframe::egui_wgpu::WgpuConfiguration::default();
    let prefs = prefs::Prefs::saved(APP_ID);
    gpu::configure(&mut wgpu_options, prefs.view.gpu);
    if std::env::var_os("CLAREZA_BENCH").is_some() {
        wgpu_options.surface.present_mode = eframe::wgpu::PresentMode::AutoNoVsync;
    }
    let options = eframe::NativeOptions {
        viewport: eframe::egui::ViewportBuilder::default()
            .with_title(clareza_i18n::NAME)
            // On Linux, how the desktop finds the icon and the name.
            .with_app_id(APP_ID)
            .with_icon(app_icon::data())
            // A fixed size did not fit on 1080p screens at 125% scale (the
            // status bar went behind the taskbar). Opens maximized; after that
            // eframe remembers the size and position the user left.
            .with_inner_size([1280.0, 760.0])
            .with_min_inner_size([900.0, 560.0])
            .with_maximized(true)
            .with_drag_and_drop(true),
        renderer: eframe::Renderer::Wgpu,
        wgpu_options,
        ..Default::default()
    };
    open_files::listen();
    let result = eframe::run_native(
        APP_ID,
        options,
        Box::new(move |cc| {
            app_icon::set(cc);
            open_files::wake(&cc.egui_ctx);
            Ok(Box::new(app::ClarezaApp::new(cc, initial)))
        }),
    );
    if let Err(e) = &result {
        explain_failure(e, &prefs);
    }
    result
}

/// The window did not open: without this the program just vanished, since on
/// Windows it has no console.
fn explain_failure(error: &eframe::Error, prefs: &prefs::Prefs) {
    let _ = prefs.language.apply();
    rfd::MessageDialog::new()
        .set_level(rfd::MessageLevel::Error)
        .set_title(clareza_i18n::NAME)
        .set_description(clareza_i18n::t!(
            "window-failed-to-open",
            error = error.to_string()
        ))
        .show();
}

#[cfg(all(test, windows))]
mod tests {
    use super::*;

    /// The current folder belongs to the whole process, so this part runs in
    /// another one.
    #[test]
    #[ignore = "started by `the_folder_of_the_file_is_left`"]
    fn leaves_the_folder() {
        let start = std::env::current_dir().unwrap();
        let files = leave_folder(["model.ifc".into()].into_iter());
        assert_eq!(files, [start.join("model.ifc")]);
        let own = std::env::current_exe().unwrap();
        assert_eq!(std::env::current_dir().ok().as_deref(), own.parent());
        assert_ne!(std::env::current_dir().unwrap(), start);
    }

    #[test]
    fn the_folder_of_the_file_is_left() {
        let child = std::process::Command::new(std::env::current_exe().unwrap())
            .args(["--exact", "tests::leaves_the_folder", "--ignored"])
            .current_dir(std::env::temp_dir())
            .output()
            .unwrap();
        let said = String::from_utf8_lossy(&child.stdout);
        assert!(
            child.status.success() && said.contains("1 passed"),
            "{said}"
        );
    }
}
