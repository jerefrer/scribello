//! Keeps macOS from slowing a transcription down.
//!
//! When Scribello is hidden or behind other windows, App Nap judges it idle
//! and throttles it: a two-hour transcription slowed to a crawl, and sped up
//! again as soon as the window came back to the front. Declaring the work as
//! user-initiated keeps full speed and stops the Mac from going to sleep on
//! its own until the transcription ends.

/// Held for the length of a transcription; ends the declaration when dropped.
#[cfg(target_os = "macos")]
pub struct Activity(objc2::rc::Retained<objc2::runtime::ProtocolObject<dyn objc2_foundation::NSObjectProtocol>>);

#[cfg(target_os = "macos")]
impl Activity {
    pub fn begin(reason: &str) -> Self {
        use objc2_foundation::{NSActivityOptions, NSProcessInfo, NSString};
        let token = NSProcessInfo::processInfo()
            .beginActivityWithOptions_reason(NSActivityOptions::UserInitiated, &NSString::from_str(reason));
        Self(token)
    }
}

#[cfg(target_os = "macos")]
impl Drop for Activity {
    fn drop(&mut self) {
        // SAFETY: the token was returned by `beginActivityWithOptions_reason`
        // and is ended exactly once, here.
        unsafe { objc2_foundation::NSProcessInfo::processInfo().endActivity(&self.0) };
    }
}

/// Other systems do not throttle background apps this way.
#[cfg(not(target_os = "macos"))]
pub struct Activity;

#[cfg(not(target_os = "macos"))]
impl Activity {
    pub fn begin(_reason: &str) -> Self {
        Activity
    }
}
