//! `cargo xtask screenshots <models folder> <images folder> [page]`: makes
//! the images of the documentation, or of one page, in each language.
//!
//! It is a test of the window that only runs when asked for: this way the code
//! that clicks through the program stays out of the published one.

use std::ffi::OsString;
use std::path::Path;
use std::process::{Command, Stdio};

pub fn run(root: &Path, models: &Path, out: &Path, page: Option<OsString>) -> Result<(), String> {
    // The scripts run in the program of the command line.
    let built = Command::new(env!("CARGO"))
        .current_dir(root)
        .args(["build", "-p", "clareza-cli"])
        .args(page.is_none().then_some("--release"))
        .status();
    if !built.is_ok_and(|s| s.success()) {
        return Err("the command line was not built".into());
    }
    let full = |p: &Path| std::path::absolute(p).map_err(|e| format!("{}: {e}", p.display()));
    let done = Command::new(env!("CARGO"))
        .current_dir(root)
        // Opening the models takes most of the time, so --release makes them all
        // sooner; for one page, it takes longer to compile than it saves.
        .args(["test", "-p", "clareza-app"])
        .args(page.is_none().then_some("--release"))
        .args(["--bin", "clareza-app", "--"])
        .args(["--ignored", "--exact", "app::shots::documentation"])
        .env("CLAREZA_SHOTS_MODELS", full(models)?)
        .env("CLAREZA_SHOTS_OUT", full(out)?)
        .envs(page.map(|p| ("CLAREZA_SHOTS_PAGE", p)))
        .status()
        .map_err(|e| format!("cargo: {e}"))?;
    if !done.success() {
        return Err("the images were not all made".into());
    }
    for lang in ["en", "pt-BR"] {
        let page = full(&out.join(lang).join("report.html"))?;
        if page.exists() {
            shoot_page(&page, &page.with_file_name("report-page.png"))?;
            std::fs::remove_file(&page).map_err(|e| format!("{}: {e}", page.display()))?;
        }
    }
    Ok(())
}

/// Image of the start of a page, in the first browser found.
fn shoot_page(page: &Path, image: &Path) -> Result<(), String> {
    const BROWSERS: [&str; 5] = [
        r"C:\Program Files (x86)\Microsoft\Edge\Application\msedge.exe",
        r"C:\Program Files\Google\Chrome\Application\chrome.exe",
        "/Applications/Google Chrome.app/Contents/MacOS/Google Chrome",
        "google-chrome",
        "chromium",
    ];
    // A profile of its own: the one in use stays out of it.
    let profile = std::env::temp_dir().join("clareza-shots-browser");
    let option = |name: &str, value: &Path| {
        let mut o = OsString::from(name);
        o.push(value);
        o
    };
    for browser in BROWSERS {
        let done = Command::new(browser)
            .args(["--headless", "--disable-gpu", "--no-first-run"])
            .args(["--hide-scrollbars", "--force-device-scale-factor=1.5"])
            .arg("--window-size=1100,860")
            .arg(option("--user-data-dir=", &profile))
            .arg(option("--screenshot=", image))
            .arg(page)
            .stderr(Stdio::null())
            .status();
        if done.is_ok_and(|s| s.success()) && image.exists() {
            return Ok(());
        }
    }
    Err(format!("no browser could show {}", page.display()))
}
