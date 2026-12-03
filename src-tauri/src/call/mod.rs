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

/// The call being recorded: none, one starting, or one recording.
///
/// The lock inside is only ever held for a moment, never while a call starts
/// or stops: starting takes seconds (the running transcription is cancelled)
/// and the main thread (Quit, closing the main window, synchronous commands)
/// reads the slot, so it must never wait on a call starting.
pub struct Slot<S> {
    state: Mutex<SlotState<S>>,
    settled: Condvar,
}

enum SlotState<S> {
    Free,
    /// Reserved by a start in progress.
    Starting,
    Taken(S),
}

/// What the slot holds, as [`Slot::peek`] sees it.
#[derive(Debug, PartialEq, Eq)]
pub enum Peek<T> {
    Free,
    Starting,
    Taken(T),
}

/// The right to fill a reserved slot. Dropped unfilled (the start failed or
/// panicked), it frees the slot.
pub struct Reservation<'a, S> {
    slot: &'a Slot<S>,
    filled: bool,
}

impl<S> Default for Slot<S> {
    fn default() -> Self {
        Self { state: Mutex::new(SlotState::Free), settled: Condvar::new() }
    }
}

impl<S> Slot<S> {
    fn lock(&self) -> std::sync::MutexGuard<'_, SlotState<S>> {
        // Every change is a single assignment: the state stays valid even if
        // a thread panicked while holding the lock.
        self.state.lock().unwrap_or_else(PoisonError::into_inner)
    }

    /// Reserves the slot for a start; `None` while a call starts or records.
    pub fn reserve(&self) -> Option<Reservation<'_, S>> {
        let mut state = self.lock();
        if !matches!(*state, SlotState::Free) {
            return None;
        }
        *state = SlotState::Starting;
        Some(Reservation { slot: self, filled: false })
    }

    /// Whether a call is starting or recording.
    pub fn is_busy(&self) -> bool {
        !matches!(*self.lock(), SlotState::Free)
    }

    /// Looks at the call recording, if any, through `f`.
    pub fn peek<T>(&self, f: impl FnOnce(&S) -> T) -> Peek<T> {
        match &*self.lock() {
            SlotState::Free => Peek::Free,
            SlotState::Starting => Peek::Starting,
            SlotState::Taken(s) => Peek::Taken(f(s)),
        }
    }

    /// Takes the call recording out of the slot. While one is starting,
    /// waits for it at most `limit`; `None` if there is still none then.
    pub fn take(&self, limit: Duration) -> Option<S> {
        let state = self.lock();
        let (mut state, _) = self
            .settled
            .wait_timeout_while(state, limit, |s| matches!(s, SlotState::Starting))
            .unwrap_or_else(PoisonError::into_inner);
        if !matches!(*state, SlotState::Taken(_)) {
            return None;
        }
        match std::mem::replace(&mut *state, SlotState::Free) {
            SlotState::Taken(s) => Some(s),
            // Checked just above, under the same lock.
            _ => None,
        }
    }
}

impl<S> Reservation<'_, S> {
    /// Puts the started call in the slot.
    pub fn fill(mut self, session: S) {
        *self.slot.lock() = SlotState::Taken(session);
        self.filled = true;
        self.slot.settled.notify_all();
    }
}

impl<S> Drop for Reservation<'_, S> {
    fn drop(&mut self) {
        if !self.filled {
            *self.slot.lock() = SlotState::Free;
            self.slot.settled.notify_all();
        }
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
    fn should_count_a_call_starting_as_busy() {
        // Arrange
        let slot = Slot::<String>::default();

        // Act
        let reservation = slot.reserve();

        // Assert
        assert!(reservation.is_some());
        assert!(slot.is_busy());
        assert_eq!(slot.peek(|s| s.clone()), Peek::Starting);
    }

    #[test]
    fn should_refuse_a_second_start_while_one_is_starting() {
        // Arrange
        let slot = Slot::<String>::default();
        let _first = slot.reserve();

        // Act
        let second = slot.reserve();

        // Assert
        assert!(second.is_none());
    }

    #[test]
    fn should_refuse_a_start_while_a_call_is_recording() {
        // Arrange
        let slot = Slot::default();
        slot.reserve().unwrap().fill("call-1".to_string());

        // Act + Assert
        assert!(slot.reserve().is_none());
        assert_eq!(slot.peek(|s| s.clone()), Peek::Taken("call-1".to_string()));
    }

    #[test]
    fn should_free_the_slot_when_a_start_fails() {
        // Arrange
        let slot = Slot::<String>::default();
        let reservation = slot.reserve().unwrap();

        // Act: the start returned an error before filling the slot
        drop(reservation);

        // Assert
        assert!(!slot.is_busy());
        assert!(slot.reserve().is_some());
    }

    #[test]
    fn should_free_the_slot_when_a_start_panics() {
        // Arrange
        let slot = std::sync::Arc::new(Slot::<String>::default());

        // Act
        let starting = slot.clone();
        let outcome = std::thread::spawn(move || {
            let _reservation = starting.reserve().unwrap();
            panic!("start failed");
        })
        .join();

        // Assert
        assert!(outcome.is_err());
        assert!(!slot.is_busy());
    }

    #[test]
    fn should_take_the_call_and_free_the_slot() {
        // Arrange
        let slot = Slot::default();
        slot.reserve().unwrap().fill("call-1".to_string());

        // Act
        let taken = slot.take(Duration::ZERO);

        // Assert
        assert_eq!(taken.as_deref(), Some("call-1"));
        assert!(!slot.is_busy());
    }

    #[test]
    fn should_take_nothing_when_no_call_is_recorded() {
        let slot = Slot::<String>::default();
        assert_eq!(slot.take(Duration::ZERO), None);
    }

    #[test]
    fn should_wait_for_a_call_starting_before_taking_it() {
        // Arrange
        let slot = std::sync::Arc::new(Slot::default());
        let (reserved_tx, reserved) = std::sync::mpsc::channel();
        let starter = {
            let slot = slot.clone();
            std::thread::spawn(move || {
                let reservation = slot.reserve().unwrap();
                reserved_tx.send(()).unwrap();
                std::thread::sleep(Duration::from_millis(50));
                reservation.fill("call-1".to_string());
            })
        };
        reserved.recv().unwrap();

        // Act
        let taken = slot.take(Duration::from_secs(5));

        // Assert
        assert_eq!(taken.as_deref(), Some("call-1"));
        starter.join().unwrap();
    }

    #[test]
    fn should_give_up_taking_a_call_that_is_still_starting() {
        // Arrange
        let slot = Slot::<String>::default();
        let _reservation = slot.reserve();

        // Act
        let taken = slot.take(Duration::from_millis(20));

        // Assert
        assert_eq!(taken, None);
        assert!(slot.is_busy());
    }

    #[test]
    fn should_serialize_support_with_a_kind_tag() {
        let json = serde_json::to_string(&Support::Unsupported { reason: "x".into() }).unwrap();
        assert_eq!(json, r#"{"kind":"unsupported","reason":"x"}"#);
        assert_eq!(serde_json::to_string(&Support::Ready).unwrap(), r#"{"kind":"ready"}"#);
    }
}
