//! Files opened from outside, with the program already running or starting. On
//! Windows and Linux they come as arguments. macOS tells the program instead,
//! with a call to the application delegate (`application:openURLs:`).

use std::path::PathBuf;

/// Listens for the files. Call before the event loop starts: when a double
/// click opens the program, macOS sends the files before the window exists.
#[cfg(not(target_os = "macos"))]
pub fn listen() {}

/// Repaints the window when files arrive.
#[cfg(not(target_os = "macos"))]
pub fn wake(_: &eframe::egui::Context) {}

/// Files that arrived since the last call.
#[cfg(not(target_os = "macos"))]
pub fn take() -> Vec<PathBuf> {
    Vec::new()
}

#[cfg(target_os = "macos")]
pub use mac::{listen, take, wake};

// Why `unsafe`: `winit` 0.30 owns the delegate, does not pass this call on, and
// panics if the delegate is replaced (rust-windowing/winit#4458). What is left
// is to add the method to its class while the program runs. That is a call to
// the Objective-C runtime, and Rust cannot check the types on the other side.
//
// The other ways also need `unsafe`, here or inside a dependency: a handler in
// `NSAppleEventManager`, or a crate that wraps it.
//
// `winit` 0.31 has no delegate and lets the program set its own. When `eframe`
// moves to it, `add_method` finds no delegate and the files stop arriving, with
// no error: replace this module with a delegate of our own.
#[cfg(target_os = "macos")]
#[allow(unsafe_code)]
mod mac {
    use super::PathBuf;
    use std::ptr::NonNull;
    use std::sync::{Mutex, OnceLock, PoisonError};

    use block2::RcBlock;
    use objc2::ffi::class_addMethod;
    use objc2::runtime::{AnyClass, AnyObject, Imp, NSObjectProtocol, Sel};
    use objc2::{MainThreadMarker, sel};
    use objc2_app_kit::{NSApplication, NSApplicationWillFinishLaunchingNotification};
    use objc2_foundation::{NSArray, NSNotification, NSNotificationCenter, NSURL};

    static ARRIVED: Mutex<Vec<PathBuf>> = Mutex::new(Vec::new());
    static WINDOW: OnceLock<eframe::egui::Context> = OnceLock::new();

    type OpenUrls = extern "C-unwind" fn(&AnyObject, Sel, &NSApplication, &NSArray<NSURL>);

    pub fn listen() {
        // At this moment the delegate is already in place, and the files have
        // not been delivered yet.
        let started = RcBlock::new(|_: NonNull<NSNotification>| {
            if let Some(main) = MainThreadMarker::new() {
                add_method(main);
            }
        });
        // SAFETY: the notification has no object to match and the block, which
        // captures nothing, runs on the thread that posts it, the main one.
        let observer = unsafe {
            NSNotificationCenter::defaultCenter().addObserverForName_object_queue_usingBlock(
                Some(NSApplicationWillFinishLaunchingNotification),
                None,
                None,
                &started,
            )
        };
        // Lives as long as the program.
        std::mem::forget(observer);
    }

    pub fn wake(window: &eframe::egui::Context) {
        let _ = WINDOW.set(window.clone());
    }

    pub fn take() -> Vec<PathBuf> {
        std::mem::take(&mut *ARRIVED.lock().unwrap_or_else(PoisonError::into_inner))
    }

    fn add_method(main: MainThreadMarker) {
        let app = NSApplication::sharedApplication(main);
        let Some(delegate) = app.delegate() else {
            return;
        };
        if delegate.respondsToSelector(sel!(application:openURLs:)) {
            // `winit` started to handle it.
            return;
        }
        let object: &AnyObject = delegate.as_ref();
        let class: *const AnyClass = object.class();
        // SAFETY: the function has the signature that AppKit calls: it returns
        // nothing ("v") and takes the object, the selector and two objects
        // ("@:@@"). The class is registered and does not have the method yet.
        unsafe {
            let open: Imp = std::mem::transmute::<OpenUrls, Imp>(open_urls);
            class_addMethod(
                class.cast_mut(),
                sel!(application:openURLs:),
                open,
                c"v@:@@".as_ptr(),
            );
        }
        // AppKit may have noted, when it received the delegate, what it answers.
        app.setDelegate(None);
        app.setDelegate(Some(&delegate));
    }

    extern "C-unwind" fn open_urls(
        _: &AnyObject,
        _: Sel,
        _: &NSApplication,
        urls: &NSArray<NSURL>,
    ) {
        let files = (urls.iter())
            .filter(|u| u.isFileURL())
            .filter_map(|u| u.path())
            .map(|p| PathBuf::from(p.to_string()));
        ARRIVED
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .extend(files);
        if let Some(window) = WINDOW.get() {
            window.request_repaint();
        }
    }
}
