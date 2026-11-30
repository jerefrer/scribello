//! The `media://` protocol: the recordings the player reads, in pieces.
//!
//! Tauri's `asset://` protocol answers a request without a Range header with
//! the whole file, read into memory. WebKit's media player opens a file that
//! way, and gave up on a 280 MB video ("source not supported") while an
//! 850 KB cut of it played. Here every answer is a partial one of a few MB,
//! which tells the player to fetch the rest by range as it needs it.

use std::fs::File;
use std::io::{Read, Seek, SeekFrom};
use std::path::{Path, PathBuf};

use tauri::http::{header, Response, StatusCode};

/// The most sent in one answer.
const PIECE: u64 = 4 * 1024 * 1024;

/// Only recordings are served, not any file on disk.
const MEDIA: &[(&str, &str)] = &[
    ("mp3", "audio/mpeg"),
    ("m4a", "audio/mp4"),
    ("aac", "audio/aac"),
    ("wav", "audio/wav"),
    ("flac", "audio/flac"),
    ("ogg", "audio/ogg"),
    ("oga", "audio/ogg"),
    ("opus", "audio/ogg"),
    ("aiff", "audio/aiff"),
    ("aif", "audio/aiff"),
    ("caf", "audio/x-caf"),
    ("mp4", "video/mp4"),
    ("mov", "video/quicktime"),
    ("webm", "video/webm"),
];

fn mime(path: &Path) -> Option<&'static str> {
    let ext = path.extension()?.to_str()?.to_lowercase();
    MEDIA.iter().find(|(e, _)| *e == ext).map(|(_, m)| *m)
}

/// The file a `media://localhost/<percent-encoded path>` URL points to.
pub fn path_from_uri(uri_path: &str) -> PathBuf {
    let encoded = uri_path.trim_start_matches('/');
    PathBuf::from(percent_encoding::percent_decode_str(encoded).decode_utf8_lossy().into_owned())
}

/// The first byte range of a `bytes=start-end` header; `None` for anything
/// else, which is served from the start.
fn first_range(header: Option<&str>) -> Option<(u64, Option<u64>)> {
    let spec = header?.strip_prefix("bytes=")?.split(',').next()?.trim();
    let (start, end) = spec.split_once('-')?;
    let start: u64 = start.parse().ok()?;
    let end = if end.is_empty() { None } else { Some(end.parse().ok()?) };
    Some((start, end))
}

fn empty(status: StatusCode) -> Response<Vec<u8>> {
    let mut r = Response::new(Vec::new());
    *r.status_mut() = status;
    r
}

/// Answer a request for `path` with the given Range header.
pub fn serve(path: &Path, range: Option<&str>) -> Response<Vec<u8>> {
    let Some(mime) = mime(path) else { return empty(StatusCode::FORBIDDEN) };
    let Ok(mut file) = File::open(path) else { return empty(StatusCode::NOT_FOUND) };
    let Ok(len) = file.metadata().map(|m| m.len()) else { return empty(StatusCode::NOT_FOUND) };
    let (start, end) = first_range(range).unwrap_or((0, None));
    if start >= len {
        let mut r = empty(StatusCode::RANGE_NOT_SATISFIABLE);
        if let Ok(v) = format!("bytes */{len}").parse() {
            r.headers_mut().insert(header::CONTENT_RANGE, v);
        }
        return r;
    }
    let end = end.unwrap_or(len - 1).min(len - 1).min(start + PIECE - 1);
    let mut body = vec![0; (end - start + 1) as usize];
    if file.seek(SeekFrom::Start(start)).and_then(|_| file.read_exact(&mut body)).is_err() {
        return empty(StatusCode::INTERNAL_SERVER_ERROR);
    }
    let mut r = Response::new(body);
    *r.status_mut() = StatusCode::PARTIAL_CONTENT;
    let h = r.headers_mut();
    for (name, value) in [
        (header::CONTENT_TYPE, mime.to_string()),
        (header::ACCEPT_RANGES, "bytes".to_string()),
        (header::CONTENT_RANGE, format!("bytes {start}-{end}/{len}")),
        (header::CONTENT_LENGTH, (end - start + 1).to_string()),
    ] {
        if let Ok(v) = value.parse() {
            h.insert(name, v);
        }
    }
    r
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A 10 MB file of a known pattern, removed when dropped.
    struct Sample(PathBuf);

    impl Sample {
        fn new(name: &str) -> Self {
            let dir = std::env::temp_dir().join(format!("scribello-media-{}-{name}", std::process::id()));
            std::fs::create_dir_all(&dir).unwrap();
            let path = dir.join(name);
            let bytes: Vec<u8> = (0..10 * 1024 * 1024).map(|i| (i % 251) as u8).collect();
            std::fs::write(&path, bytes).unwrap();
            Sample(path)
        }
    }

    impl Drop for Sample {
        fn drop(&mut self) {
            std::fs::remove_dir_all(self.0.parent().unwrap()).ok();
        }
    }

    fn header<'a>(r: &'a Response<Vec<u8>>, name: header::HeaderName) -> &'a str {
        r.headers().get(name).and_then(|v| v.to_str().ok()).unwrap_or("")
    }

    #[test]
    fn should_answer_with_a_first_piece_when_the_player_asks_for_the_whole_file() {
        // Arrange
        let f = Sample::new("talk.mp4");

        // Act
        let r = serve(&f.0, None);

        // Assert
        assert_eq!(r.status(), StatusCode::PARTIAL_CONTENT);
        assert_eq!(header(&r, header::CONTENT_RANGE), format!("bytes 0-{}/{}", PIECE - 1, 10 * 1024 * 1024));
        assert_eq!(r.body().len() as u64, PIECE);
    }

    #[test]
    fn should_serve_exactly_the_bytes_asked_for_in_the_middle() {
        // Arrange
        let f = Sample::new("talk.m4a");

        // Act
        let r = serve(&f.0, Some("bytes=1000-1009"));

        // Assert
        let want: Vec<u8> = (1000..1010).map(|i| (i % 251) as u8).collect();
        assert_eq!((header(&r, header::CONTENT_RANGE), r.body().clone()), ("bytes 1000-1009/10485760", want));
    }

    #[test]
    fn should_refuse_a_range_past_the_end() {
        // Arrange
        let f = Sample::new("talk.mp3");

        // Act
        let r = serve(&f.0, Some("bytes=20000000-"));

        // Assert
        assert_eq!(r.status(), StatusCode::RANGE_NOT_SATISFIABLE);
    }

    #[test]
    fn should_refuse_a_file_that_is_not_a_recording() {
        // Arrange
        let f = Sample::new("notes.txt");

        // Act
        let r = serve(&f.0, None);

        // Assert
        assert_eq!(r.status(), StatusCode::FORBIDDEN);
    }

    #[test]
    fn should_decode_the_path_when_it_has_dashes_and_commas() {
        // Act
        let p = path_from_uri("/%2FUsers%2Fme%2FTara%20%E2%80%93%20clip%2C%20test.mp4");

        // Assert
        assert_eq!(p, PathBuf::from("/Users/me/Tara – clip, test.mp4"));
    }
}
