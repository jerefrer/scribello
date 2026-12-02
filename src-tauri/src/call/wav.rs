//! Mono 16-bit PCM WAV writer that stays readable if the app dies mid-call.
//!
//! The header sizes are rewritten and synced every [`HEADER_REFRESH_SAMPLES`]
//! samples, so a crash loses at most the last couple of seconds.

use std::fs::File;
use std::io::{Seek, SeekFrom, Write};
use std::path::Path;

use anyhow::{Context, Result};

use crate::engine::audio::SAMPLE_RATE;

const HEADER_LEN: u64 = 44;
/// 2 s of audio.
const HEADER_REFRESH_SAMPLES: u64 = 2 * SAMPLE_RATE as u64;

pub struct WavWriter {
    file: File,
    /// Encoded samples not yet written to the file.
    pending: Vec<u8>,
    samples_written: u64,
    samples_at_last_refresh: u64,
}

impl WavWriter {
    pub fn create(path: &Path) -> Result<Self> {
        let mut file = File::create(path).with_context(|| format!("creating {}", path.display()))?;
        file.write_all(&header(0)).context("writing the WAV header")?;
        Ok(Self { file, pending: Vec::new(), samples_written: 0, samples_at_last_refresh: 0 })
    }

    pub fn write(&mut self, samples: &[f32]) -> Result<()> {
        self.pending.reserve(samples.len() * 2);
        for &sample in samples {
            // The clamp keeps the scaled value inside i16, so the cast cannot wrap.
            let value = (sample.clamp(-1.0, 1.0) * f32::from(i16::MAX)).round() as i16;
            self.pending.extend_from_slice(&value.to_le_bytes());
        }
        self.samples_written += samples.len() as u64;
        if self.samples_written - self.samples_at_last_refresh >= HEADER_REFRESH_SAMPLES {
            self.flush_with_header()?;
        }
        Ok(())
    }

    /// Flush everything and return the duration in seconds.
    pub fn finish(mut self) -> Result<f64> {
        self.flush_with_header()?;
        Ok(self.samples_written as f64 / f64::from(SAMPLE_RATE))
    }

    fn flush_with_header(&mut self) -> Result<()> {
        self.file.write_all(&self.pending).context("writing WAV samples")?;
        self.pending.clear();
        let data_len = self.samples_written * 2;
        self.file.seek(SeekFrom::Start(0)).context("seeking to the WAV header")?;
        self.file.write_all(&header(data_len)).context("rewriting the WAV header")?;
        self.file.seek(SeekFrom::Start(HEADER_LEN + data_len)).context("seeking to the WAV end")?;
        self.file.sync_data().context("syncing the WAV file")?;
        self.samples_at_last_refresh = self.samples_written;
        Ok(())
    }
}

fn header(data_len: u64) -> [u8; HEADER_LEN as usize] {
    // WAV sizes are 32-bit; a call never gets near 4 GiB (about 37 hours).
    let data_len = u32::try_from(data_len).unwrap_or(u32::MAX - 36);
    let mut h = [0u8; HEADER_LEN as usize];
    h[0..4].copy_from_slice(b"RIFF");
    h[4..8].copy_from_slice(&(36 + data_len).to_le_bytes());
    h[8..16].copy_from_slice(b"WAVEfmt ");
    h[16..20].copy_from_slice(&16u32.to_le_bytes());
    h[20..22].copy_from_slice(&1u16.to_le_bytes()); // PCM
    h[22..24].copy_from_slice(&1u16.to_le_bytes()); // mono
    h[24..28].copy_from_slice(&SAMPLE_RATE.to_le_bytes());
    h[28..32].copy_from_slice(&(SAMPLE_RATE * 2).to_le_bytes()); // byte rate
    h[32..34].copy_from_slice(&2u16.to_le_bytes()); // block align
    h[34..36].copy_from_slice(&16u16.to_le_bytes()); // bits per sample
    h[36..40].copy_from_slice(b"data");
    h[40..44].copy_from_slice(&data_len.to_le_bytes());
    h
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::engine::audio::load_mono_16k;

    fn temp_wav(name: &str) -> std::path::PathBuf {
        std::env::temp_dir().join(format!("scribello-wav-test-{}-{name}.wav", std::process::id()))
    }

    fn tone(seconds: usize) -> Vec<f32> {
        (0..seconds * SAMPLE_RATE as usize).map(|i| (i as f32 * 0.05).sin() * 0.5).collect()
    }

    #[test]
    fn wav_roundtrip_duration() {
        let path = temp_wav("roundtrip");
        let mut writer = WavWriter::create(&path).unwrap();
        writer.write(&tone(3)).unwrap();
        let duration = writer.finish().unwrap();
        let samples = load_mono_16k(&path, |_| {}, || false).unwrap();
        std::fs::remove_file(&path).unwrap();
        assert_eq!(duration, 3.0);
        assert_eq!(samples.len(), 48_000);
    }

    #[test]
    fn wav_is_readable_after_drop_without_finish() {
        let path = temp_wav("crash");
        let mut writer = WavWriter::create(&path).unwrap();
        // 0.1 s chunks, as the session writes, so the 2 s refresh boundary
        // decides what survives: 4 s are on disk, the last second is not.
        for chunk in tone(5).chunks(SAMPLE_RATE as usize / 10) {
            writer.write(chunk).unwrap();
        }
        drop(writer);
        let samples = load_mono_16k(&path, |_| {}, || false).unwrap();
        std::fs::remove_file(&path).unwrap();
        let rate = SAMPLE_RATE as usize;
        assert!(samples.len() >= 4 * rate && samples.len() < 5 * rate, "decoded {} samples", samples.len());
    }
}
