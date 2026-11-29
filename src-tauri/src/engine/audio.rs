//! Decode any common audio file to mono 16 kHz f32, the format both Whisper and
//! the diarization models expect.

use std::fs::File;
use std::io::{Read, Seek, SeekFrom};
use std::path::Path;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::Arc;

use anyhow::{anyhow, Context, Result};
use rubato::{FftFixedIn, Resampler};
use symphonia::core::audio::SampleBuffer;
use symphonia::core::codecs::{DecoderOptions, CODEC_TYPE_NULL};
use symphonia::core::errors::Error as SymphoniaError;
use symphonia::core::formats::FormatOptions;
use symphonia::core::io::{MediaSource, MediaSourceStream};
use symphonia::core::meta::MetadataOptions;
use symphonia::core::probe::Hint;

pub const SAMPLE_RATE: u32 = 16_000;

/// Decode `path` to mono samples at [`SAMPLE_RATE`].
///
/// `on_progress` receives the fraction of the file decoded (0.0–1.0): from the
/// frame count when the container gives one, otherwise from the position in
/// the file (an MP4 from a video site may give no count; its audio and video
/// are interleaved, so the position follows the audio). `should_stop` is
/// polled between packets.
pub fn load_mono_16k(
    path: &Path,
    mut on_progress: impl FnMut(f32),
    should_stop: impl Fn() -> bool,
) -> Result<Vec<f32>> {
    let (mono, rate) = decode_mono(path, &mut on_progress, &should_stop)?;
    if rate == SAMPLE_RATE {
        return Ok(mono);
    }
    resample(&mono, rate, SAMPLE_RATE)
}

fn decode_mono(
    path: &Path,
    on_progress: &mut impl FnMut(f32),
    should_stop: &impl Fn() -> bool,
) -> Result<(Vec<f32>, u32)> {
    let (file, position) = PositionedFile::open(path).with_context(|| format!("cannot open {}", path.display()))?;
    let file_len = file.byte_len().unwrap_or(0);
    let mss = MediaSourceStream::new(Box::new(file), Default::default());
    let mut hint = Hint::new();
    if let Some(ext) = path.extension().and_then(|e| e.to_str()) {
        hint.with_extension(ext);
    }
    let probed = symphonia::default::get_probe()
        .format(&hint, mss, &FormatOptions::default(), &MetadataOptions::default())
        .context("unsupported or damaged audio file")?;
    let mut format = probed.format;
    let track = format
        .tracks()
        .iter()
        .find(|t| t.codec_params.codec != CODEC_TYPE_NULL)
        .ok_or_else(|| anyhow!("the file contains no audio track"))?;
    let track_id = track.id;
    let total_frames = track.codec_params.n_frames;
    let mut rate = track.codec_params.sample_rate.unwrap_or(0);
    let mut decoder = symphonia::default::get_codecs()
        .make(&track.codec_params, &DecoderOptions::default())
        .context("unsupported audio codec")?;

    let mut mono = Vec::new();
    let mut buf: Option<SampleBuffer<f32>> = None;
    let mut decoded_frames: u64 = 0;
    loop {
        if should_stop() {
            return Err(anyhow!(super::CANCELLED));
        }
        let packet = match format.next_packet() {
            Ok(p) => p,
            Err(SymphoniaError::IoError(e)) if e.kind() == std::io::ErrorKind::UnexpectedEof => break,
            Err(SymphoniaError::ResetRequired) => break,
            Err(e) => return Err(e).context("error while reading the audio file"),
        };
        if packet.track_id() != track_id {
            continue;
        }
        let decoded = match decoder.decode(&packet) {
            Ok(d) => d,
            // A corrupt packet is skipped rather than failing a long recording.
            Err(SymphoniaError::DecodeError(_)) => continue,
            Err(e) => return Err(e).context("error while decoding the audio file"),
        };
        let spec = *decoded.spec();
        rate = spec.rate;
        let channels = spec.channels.count().max(1);
        let sb = buf.get_or_insert_with(|| SampleBuffer::new(decoded.capacity() as u64, spec));
        if sb.capacity() < decoded.capacity() * channels {
            *sb = SampleBuffer::new(decoded.capacity() as u64, spec);
        }
        sb.copy_interleaved_ref(decoded);
        let samples = sb.samples();
        mono.extend(samples.chunks(channels).map(|f| f.iter().sum::<f32>() / channels as f32));
        decoded_frames += (samples.len() / channels) as u64;
        if let Some(total) = total_frames.filter(|t| *t > 0) {
            on_progress((decoded_frames as f32 / total as f32).min(1.0));
        } else if file_len > 0 {
            on_progress((position.load(Ordering::Relaxed) as f32 / file_len as f32).min(1.0));
        }
    }
    if mono.is_empty() || rate == 0 {
        return Err(anyhow!("the file contains no audio"));
    }
    Ok((mono, rate))
}

/// A file that publishes how far it has been read.
struct PositionedFile {
    file: File,
    len: u64,
    position: Arc<AtomicU64>,
}

impl PositionedFile {
    fn open(path: &Path) -> std::io::Result<(Self, Arc<AtomicU64>)> {
        let file = File::open(path)?;
        let len = file.metadata()?.len();
        let position = Arc::new(AtomicU64::new(0));
        Ok((Self { file, len, position: position.clone() }, position))
    }
}

impl Read for PositionedFile {
    fn read(&mut self, buf: &mut [u8]) -> std::io::Result<usize> {
        let n = self.file.read(buf)?;
        self.position.fetch_add(n as u64, Ordering::Relaxed);
        Ok(n)
    }
}

impl Seek for PositionedFile {
    fn seek(&mut self, pos: SeekFrom) -> std::io::Result<u64> {
        let at = self.file.seek(pos)?;
        self.position.store(at, Ordering::Relaxed);
        Ok(at)
    }
}

impl MediaSource for PositionedFile {
    fn is_seekable(&self) -> bool {
        true
    }

    fn byte_len(&self) -> Option<u64> {
        Some(self.len)
    }
}

fn resample(input: &[f32], from: u32, to: u32) -> Result<Vec<f32>> {
    const CHUNK: usize = 8192;
    let mut resampler = FftFixedIn::<f32>::new(from as usize, to as usize, CHUNK, 2, 1)?;
    let mut out = Vec::with_capacity(input.len() * to as usize / from as usize + CHUNK);
    let mut pos = 0;
    while pos + CHUNK <= input.len() {
        let res = resampler.process(&[&input[pos..pos + CHUNK]], None)?;
        out.extend_from_slice(&res[0]);
        pos += CHUNK;
    }
    if pos < input.len() {
        let res = resampler.process_partial(Some(&[&input[pos..]]), None)?;
        out.extend_from_slice(&res[0]);
    }
    // Flush the resampler's internal delay so the tail is not cut.
    let res = resampler.process_partial::<&[f32]>(None, None)?;
    out.extend_from_slice(&res[0]);
    let delay = resampler.output_delay();
    let expected = (input.len() as u64 * to as u64 / from as u64) as usize;
    let end = (delay + expected).min(out.len());
    Ok(out[delay.min(end)..end].to_vec())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn should_report_the_read_position_when_reading_and_seeking() {
        // Arrange
        let dir = std::env::temp_dir().join(format!("scribello-pos-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let path = dir.join("bytes.bin");
        std::fs::write(&path, vec![0u8; 1000]).unwrap();
        let (mut source, position) = PositionedFile::open(&path).unwrap();
        let mut buf = [0u8; 300];

        // Act
        std::io::Read::read(&mut source, &mut buf).unwrap();
        let after_read = position.load(Ordering::Relaxed);
        std::io::Seek::seek(&mut source, std::io::SeekFrom::Start(900)).unwrap();
        let after_seek = position.load(Ordering::Relaxed);
        std::fs::remove_dir_all(&dir).ok();

        // Assert
        assert_eq!((after_read, after_seek, source.byte_len()), (300, 900, Some(1000)));
    }

    #[test]
    fn should_keep_duration_and_tone_when_resampling_44100_to_16000() {
        // Arrange: one second of a 440 Hz tone at 44.1 kHz.
        let input: Vec<f32> =
            (0..44_100).map(|i| (i as f32 * 440.0 * std::f32::consts::TAU / 44_100.0).sin()).collect();

        // Act
        let out = resample(&input, 44_100, 16_000).unwrap();

        // Assert: same duration, and the waveform lines up with a 16 kHz tone.
        assert_eq!(out.len(), 16_000);
        let err: f32 = (1000..15_000)
            .map(|i| (out[i] - (i as f32 * 440.0 * std::f32::consts::TAU / 16_000.0).sin()).abs())
            .sum::<f32>()
            / 14_000.0;
        assert!(err < 0.05, "mean error {err}");
    }
}
