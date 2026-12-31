//! macOS slows down programs whose windows are all covered ("App Nap"), which
//! is where Clareza stays while the person talks to an AI program: its answers
//! would take long to arrive.

/// While it exists, macOS leaves Clareza at full speed. The computer still
/// sleeps as usual. The other systems do not need it.
pub struct Awake {
    /// The system ends the activity when this is released.
    #[cfg(target_os = "macos")]
    _activity:
        objc2::rc::Retained<objc2::runtime::ProtocolObject<dyn objc2::runtime::NSObjectProtocol>>,
}

impl Awake {
    #[cfg(target_os = "macos")]
    pub fn new() -> Self {
        use objc2_foundation::{NSActivityOptions, NSProcessInfo, ns_string};
        let options = NSActivityOptions::UserInitiatedAllowingIdleSystemSleep;
        let reason = ns_string!("Answering an AI program");
        Self {
            _activity: NSProcessInfo::processInfo()
                .beginActivityWithOptions_reason(options, reason),
        }
    }

    #[cfg(not(target_os = "macos"))]
    pub fn new() -> Self {
        Self {}
    }
}
