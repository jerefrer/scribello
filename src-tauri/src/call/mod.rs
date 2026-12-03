//! Recording a call: the sound of the other side (system output) plus,
//! optionally, the user's microphone.

pub mod capture;
pub mod live;
mod mixer;
mod segmenter;
pub mod session;
mod wav;

use std::sync::{Condvar, Mutex, PoisonError};
use std::time::Duration;

use serde::Serialize;

/// Stops in progress: the session has left the app state, but `call.wav` is
/// still being finished. Quitting waits for them, or the end of the
/// recording would be cut.
#[derive(Default)]
pub struct Stopping {
    count: Mutex<usize>,
    done: Condvar,
}

/// One stop in progress, until dropped.
pub struct StopInProgress<'a>(&'a Stopping);

impl Stopping {
    pub fn begin(&self) -> StopInProgress<'_> {
        // A panic while holding this lock leaves a plain counter: still usable.
        *self.count.lock().unwrap_or_else(PoisonError::into_inner) += 1;
        StopInProgress(self)
    }

    /// Waits until no stop is in progress, at most `limit`. Returns whether
    /// they all finished.
    pub fn wait(&self, limit: Duration) -> bool {
        let count = self.count.lock().unwrap_or_else(PoisonError::into_inner);
        let (count, waited) = self.done.wait_timeout_while(count, limit, |n| *n > 0).unwrap_or_else(PoisonError::into_inner);
        drop(count);
        !waited.timed_out()
    }
}

impl Drop for StopInProgress<'_> {
    fn drop(&mut self) {
        let mut count = self.0.count.lock().unwrap_or_else(PoisonError::into_inner);
        *count = count.saturating_sub(1);
        self.0.done.notify_all();
    }
}

/// Whether this machine can capture call audio.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(tag = "kind", rename_all = "camelCase")]
pub enum Support {
    Ready,
    Unsupported { reason: String },
}

/// Capturing the system output needs Core Audio process taps, which cpal
/// supports from macOS 14.6.
#[cfg(any(target_os = "macos", test))]
fn macos_version_is_supported(major: i64, minor: i64) -> bool {
    (major, minor) >= (14, 6)
}

#[cfg(target_os = "macos")]
pub fn support() -> Support {
    let version = objc2_foundation::NSProcessInfo::processInfo().operatingSystemVersion();
    if macos_version_is_supported(version.majorVersion as i64, version.minorVersion as i64) {
        Support::Ready
    } else {
        Support::Unsupported {
            reason: format!(
                "Recording a call needs macOS 14.6 or later (this Mac runs {}.{}).",
                version.majorVersion, version.minorVersion
            ),
        }
    }
}

#[cfg(target_os = "windows")]
pub fn support() -> Support {
    Support::Ready
}

#[cfg(not(any(target_os = "macos", target_os = "windows")))]
pub fn support() -> Support {
    Support::Unsupported { reason: "Recording a call is only available on macOS and Windows.".into() }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[cfg(target_os = "macos")]
    #[test]
    fn support_is_ready_on_this_mac() {
        // Assumes the test host runs macOS 14.6 or later.
        assert_eq!(support(), Support::Ready);
    }

    #[test]
    fn should_reject_macos_before_14_6() {
        assert!(!macos_version_is_supported(14, 5));
        assert!(!macos_version_is_supported(13, 9));
    }

    #[test]
    fn should_accept_macos_14_6_and_later() {
        assert!(macos_version_is_supported(14, 6));
        assert!(macos_version_is_supported(15, 0));
    }

    #[test]
    fn should_not_wait_when_no_stop_is_in_progress() {
        // Arrange
        let stopping = Stopping::default();

        // Act + Assert
        assert!(stopping.wait(Duration::ZERO));
    }

    #[test]
    fn should_give_up_waiting_while_a_stop_is_still_in_progress() {
        // Arrange
        let stopping = Stopping::default();
        let _stop = stopping.begin();

        // Act
        let finished = stopping.wait(Duration::from_millis(20));

        // Assert
        assert!(!finished);
    }

    #[test]
    fn should_wait_for_a_stop_finishing_on_another_thread() {
        // Arrange
        let stopping = std::sync::Arc::new(Stopping::default());
        let (started_tx, started) = std::sync::mpsc::channel();
        let worker = {
            let stopping = stopping.clone();
            std::thread::spawn(move || {
                let _stop = stopping.begin();
                started_tx.send(()).unwrap();
                std::thread::sleep(Duration::from_millis(50));
            })
        };
        started.recv().unwrap();

        // Act
        let finished = stopping.wait(Duration::from_secs(5));

        // Assert
        assert!(finished);
        worker.join().unwrap();
    }

    #[test]
    fn should_serialize_support_with_a_kind_tag() {
        let json = serde_json::to_string(&Support::Unsupported { reason: "x".into() }).unwrap();
        assert_eq!(json, r#"{"kind":"unsupported","reason":"x"}"#);
        assert_eq!(serde_json::to_string(&Support::Ready).unwrap(), r#"{"kind":"ready"}"#);
    }
}
