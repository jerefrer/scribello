//! Recording a call: the sound of the other side (system output) plus,
//! optionally, the user's microphone.

pub mod capture;
pub mod live;
mod mixer;
mod segmenter;
pub mod session;
mod wav;

use serde::Serialize;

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
    fn should_serialize_support_with_a_kind_tag() {
        let json = serde_json::to_string(&Support::Unsupported { reason: "x".into() }).unwrap();
        assert_eq!(json, r#"{"kind":"unsupported","reason":"x"}"#);
        assert_eq!(serde_json::to_string(&Support::Ready).unwrap(), r#"{"kind":"ready"}"#);
    }
}
