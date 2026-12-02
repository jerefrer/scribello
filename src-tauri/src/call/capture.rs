//! Capture the call (system output) and the microphone as 16 kHz mono.
//!
//! The cpal callbacks only downmix and hand the samples to a bounded queue;
//! resampling runs on a forwarding thread per stream, so an audio callback
//! never blocks.

use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::mpsc::{sync_channel, SyncSender, TrySendError};
use std::time::Instant;
use std::sync::Arc;
use std::thread::JoinHandle;

use anyhow::{anyhow, Context, Result};
use cpal::traits::{DeviceTrait, HostTrait, StreamTrait};
use cpal::{ErrorKind, SampleFormat, SizedSample};
use rubato::{FftFixedIn, Resampler};
use serde::Serialize;

use crate::engine::audio::SAMPLE_RATE;

/// Raw mono blocks waiting for the forwarding thread, per stream.
const QUEUE_BLOCKS: usize = 256;
const RESAMPLER_CHUNK: usize = 1024;
/// After a stop, how long a forwarder keeps trying to hand a frame to a full
/// consumer queue before it gives the frame up.
const STOP_GRACE: std::time::Duration = std::time::Duration::from_millis(250);
const RETRY_EVERY: std::time::Duration = std::time::Duration::from_millis(2);

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Stream {
    Call,
    Mic,
}

/// What capture sends: 16 kHz mono blocks, or a stream failure to surface.
#[derive(Debug, Clone)]
pub enum Frame {
    Audio { source: Stream, samples: Vec<f32> },
    Error(String),
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct MicInfo {
    pub id: String,
    pub name: String,
    pub is_default: bool,
}

/// Averages interleaved channels into mono.
pub(crate) struct Downmixer {
    channels: usize,
}

impl Downmixer {
    pub(crate) fn new(channels: usize) -> Self {
        Self { channels: channels.max(1) }
    }

    /// Converts to f32 and averages in one pass, so a callback allocates once.
    pub(crate) fn process<T>(&self, interleaved: &[T]) -> Vec<f32>
    where
        T: SizedSample,
        f32: cpal::FromSample<T>,
    {
        let n = self.channels as f32;
        interleaved
            .chunks_exact(self.channels)
            .map(|f| f.iter().map(|s| s.to_sample::<f32>()).sum::<f32>() / n)
            .collect()
    }
}

/// Streaming mono resampler from any rate to [`SAMPLE_RATE`].
pub(crate) struct StreamResampler {
    inner: Option<FftFixedIn<f32>>,
    pending: Vec<f32>,
    from_rate: u32,
    /// Leading output samples still to discard: the filter's delay.
    skip: usize,
    input_total: u64,
    output_total: u64,
}

impl StreamResampler {
    pub(crate) fn new(from_rate: u32) -> Result<Self> {
        let inner = if from_rate == SAMPLE_RATE {
            None
        } else {
            Some(FftFixedIn::<f32>::new(from_rate as usize, SAMPLE_RATE as usize, RESAMPLER_CHUNK, 2, 1)?)
        };
        let skip = inner.as_ref().map_or(0, |r| r.output_delay());
        Ok(Self { inner, pending: Vec::new(), from_rate, skip, input_total: 0, output_total: 0 })
    }

    /// Drop the filter delay at the start and count what leaves.
    fn emit(&mut self, mut out: Vec<f32>) -> Vec<f32> {
        let cut = self.skip.min(out.len());
        out.drain(..cut);
        self.skip -= cut;
        self.output_total += out.len() as u64;
        out
    }

    /// Feed more input; returns the output that is ready.
    pub(crate) fn push(&mut self, input: &[f32]) -> Result<Vec<f32>> {
        let Some(resampler) = self.inner.as_mut() else {
            return Ok(input.to_vec());
        };
        self.pending.extend_from_slice(input);
        self.input_total += input.len() as u64;
        let mut out = Vec::new();
        loop {
            let need = resampler.input_frames_next();
            if self.pending.len() < need {
                break;
            }
            let res = resampler.process(&[&self.pending[..need]], None)?;
            out.extend_from_slice(&res[0]);
            self.pending.drain(..need);
        }
        Ok(self.emit(out))
    }

    /// Drain what is left at the end of a stream.
    pub(crate) fn flush(&mut self) -> Result<Vec<f32>> {
        let Some(resampler) = self.inner.as_mut() else {
            return Ok(Vec::new());
        };
        let mut out = Vec::new();
        if !self.pending.is_empty() {
            let res = resampler.process_partial(Some(&[&self.pending[..]]), None)?;
            out.extend_from_slice(&res[0]);
            self.pending.clear();
        }
        let res = resampler.process_partial::<&[f32]>(None, None)?;
        out.extend_from_slice(&res[0]);
        // Zero padding makes the last chunk overshoot; keep the true duration.
        let expected = self.input_total * SAMPLE_RATE as u64 / self.from_rate as u64;
        let mut out = self.emit(out);
        let room = expected.saturating_sub(self.output_total - out.len() as u64) as usize;
        self.output_total -= (out.len() - out.len().min(room)) as u64;
        out.truncate(room);
        Ok(out)
    }
}

/// Running capture. Dropping it stops the streams and drains the queues.
pub struct Capture {
    // Streams first: dropping them closes the queues, which ends the threads.
    streams: Vec<cpal::Stream>,
    stop: Arc<AtomicBool>,
    threads: Vec<JoinHandle<()>>,
    drops: Vec<(Stream, Arc<AtomicU64>)>,
}

impl Drop for Capture {
    fn drop(&mut self) {
        // Tell the forwarders first: with a full, unread consumer queue they
        // would otherwise block, and the joins below would never return.
        self.stop.store(true, Ordering::Relaxed);
        self.streams.clear();
        for thread in self.threads.drain(..) {
            if thread.join().is_err() {
                log::warn!("a capture forwarding thread panicked");
            }
        }
        for (source, drops) in &self.drops {
            let dropped = drops.load(Ordering::Relaxed);
            if dropped > 0 {
                log::warn!("capture dropped {dropped} blocks of {source:?} audio");
            }
        }
    }
}

/// Start capturing the system output as [`Stream::Call`] and, when `mic` names
/// a cpal device id, that microphone as [`Stream::Mic`].
pub fn start_capture(mic: Option<&str>, tx: SyncSender<Frame>) -> Result<Capture> {
    let host = cpal::default_host();
    let output = host.default_output_device().ok_or_else(|| anyhow!("no audio output device to record"))?;
    let mic_device = match mic {
        Some(id) => {
            let device_id: cpal::DeviceId = id.parse().map_err(|e| anyhow!("invalid microphone id {id:?}: {e}"))?;
            Some(host.device_by_id(&device_id).ok_or_else(|| anyhow!("the microphone is no longer available"))?)
        }
        None => None,
    };

    let mut capture = Capture { streams: Vec::new(), stop: Arc::new(AtomicBool::new(false)), threads: Vec::new(), drops: Vec::new() };
    // On failure the partial `capture` is dropped, which stops what started.
    // The call stream is an input stream built on the output device: cpal
    // records the system output through a process tap (macOS) or WASAPI
    // loopback (Windows).
    let call_config = output.default_output_config().context("cannot read the output device format")?;
    spawn_stream(&mut capture, &output, call_config, Stream::Call, &tx)?;
    if let Some(device) = mic_device {
        let config = device.default_input_config().context("cannot read the microphone format")?;
        spawn_stream(&mut capture, &device, config, Stream::Mic, &tx)?;
    }
    for stream in &capture.streams {
        stream.play().context("cannot start the audio stream")?;
    }
    Ok(capture)
}

fn spawn_stream(
    capture: &mut Capture,
    device: &cpal::Device,
    supported: cpal::SupportedStreamConfig,
    source: Stream,
    tx: &SyncSender<Frame>,
) -> Result<()> {
    let config = supported.config();
    let rate = config.sample_rate;
    let downmixer = Downmixer::new(config.channels as usize);
    let (raw_tx, raw_rx) = sync_channel::<Vec<f32>>(QUEUE_BLOCKS);
    let drops = Arc::new(AtomicU64::new(0));
    let error_tx = tx.clone();
    let on_error = move |e: cpal::Error| {
        if e.kind() == ErrorKind::DeviceChanged {
            log::info!("{source:?} audio rerouted: {e}");
            return;
        }
        log::warn!("{source:?} audio stream error: {e}");
        // Best effort: the consumer may be gone or busy.
        let _ = error_tx.try_send(Frame::Error(format!("{source:?} audio stream error: {e}")));
    };
    let stream = match supported.sample_format() {
        SampleFormat::F32 => build::<f32>(device, config, downmixer, raw_tx, drops.clone(), on_error),
        SampleFormat::I16 => build::<i16>(device, config, downmixer, raw_tx, drops.clone(), on_error),
        SampleFormat::I32 => build::<i32>(device, config, downmixer, raw_tx, drops.clone(), on_error),
        other => Err(anyhow!("unsupported audio sample format {other:?}")),
    }?;

    let mut resampler = StreamResampler::new(rate)?;
    let out = tx.clone();
    let stop = capture.stop.clone();
    let thread = std::thread::Builder::new()
        .name(format!("capture-{source:?}"))
        .spawn(move || {
            let forward = |samples: Vec<f32>| {
                samples.is_empty() || send_until_stopped(&out, Frame::Audio { source, samples }, &stop)
            };
            for block in raw_rx {
                match resampler.push(&block) {
                    Ok(samples) => {
                        if !forward(samples) {
                            return;
                        }
                    }
                    Err(e) => {
                        log::warn!("{source:?} resampling failed: {e}");
                        send_until_stopped(&out, Frame::Error(format!("{source:?} resampling failed: {e}")), &stop);
                        return;
                    }
                }
            }
            match resampler.flush() {
                Ok(samples) => {
                    forward(samples);
                }
                Err(e) => log::warn!("{source:?} resampler flush failed: {e}"),
            }
        })
        .context("cannot start the capture thread")?;

    capture.streams.push(stream);
    capture.threads.push(thread);
    capture.drops.push((source, drops));
    Ok(())
}

/// Hand `frame` to the consumer without ever blocking for good. While running
/// it waits for room; once `stop` is set it retries for [`STOP_GRACE`] so the
/// last frames still reach a live consumer, then gives up. Returns whether the
/// frame was delivered.
fn send_until_stopped(tx: &SyncSender<Frame>, mut frame: Frame, stop: &AtomicBool) -> bool {
    let mut stopped_at: Option<Instant> = None;
    loop {
        match tx.try_send(frame) {
            Ok(()) => return true,
            Err(TrySendError::Disconnected(_)) => return false,
            Err(TrySendError::Full(back)) => frame = back,
        }
        if stop.load(Ordering::Relaxed) {
            let since = *stopped_at.get_or_insert_with(Instant::now);
            if since.elapsed() >= STOP_GRACE {
                return false;
            }
        }
        std::thread::sleep(RETRY_EVERY);
    }
}

fn build<T>(
    device: &cpal::Device,
    config: cpal::StreamConfig,
    downmixer: Downmixer,
    raw_tx: SyncSender<Vec<f32>>,
    drops: Arc<AtomicU64>,
    on_error: impl FnMut(cpal::Error) + Send + 'static,
) -> Result<cpal::Stream>
where
    T: SizedSample + Send + 'static,
    f32: cpal::FromSample<T>,
{
    let callback = move |data: &[T], _: &cpal::InputCallbackInfo| {
        match raw_tx.try_send(downmixer.process(data)) {
            Ok(()) => {}
            Err(TrySendError::Full(_)) => {
                drops.fetch_add(1, Ordering::Relaxed);
            }
            Err(TrySendError::Disconnected(_)) => {}
        }
    };
    device
        .build_input_stream(config, callback, on_error, None)
        .map_err(|e| anyhow!("cannot open the audio stream: {e}"))
}

/// The input devices a user can pick as their microphone.
pub fn microphones() -> Result<Vec<MicInfo>> {
    let host = cpal::default_host();
    let default_id = host.default_input_device().and_then(|d| d.id().ok());
    let devices = host.input_devices().map_err(|e| anyhow!("cannot list microphones: {e}"))?;
    Ok(devices
        .filter_map(|device| {
            let id = device.id().ok()?;
            let name = device.description().map(|d| d.name().to_string()).unwrap_or_else(|_| device.to_string());
            Some(MicInfo { is_default: default_id.as_ref() == Some(&id), id: id.to_string(), name })
        })
        .collect())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sine(len: usize, rate: f32) -> Vec<f32> {
        (0..len).map(|i| (2.0 * std::f32::consts::PI * 440.0 * i as f32 / rate).sin()).collect()
    }

    #[test]
    fn downmix_averages_channels() {
        let mono = Downmixer::new(2).process(&[1.0, 0.0, 0.5, 0.5]);
        assert_eq!(mono, vec![0.5, 0.5]);
    }

    #[test]
    fn resampler_48k_to_16k_keeps_duration() {
        let input = sine(48_000, 48_000.0);
        let mut resampler = StreamResampler::new(48_000).unwrap();
        let mut out = Vec::new();
        out.extend(resampler.push(&input[..1000]).unwrap());
        out.extend(resampler.push(&input[1000..5096]).unwrap());
        out.extend(resampler.push(&input[5096..]).unwrap());
        out.extend(resampler.flush().unwrap());
        let len = out.len() as f64;
        assert!((len - 16_000.0).abs() <= 160.0, "got {len} samples");
    }

    fn audio() -> Frame {
        Frame::Audio { source: Stream::Call, samples: vec![0.0; 4] }
    }

    #[test]
    fn should_give_up_when_stopped_and_the_receiver_is_full_and_never_read() {
        let (tx, _rx) = std::sync::mpsc::sync_channel(1);
        tx.send(audio()).unwrap();
        let stop = Arc::new(AtomicBool::new(true));
        let (done_tx, done_rx) = std::sync::mpsc::channel();
        std::thread::spawn(move || {
            done_tx.send(send_until_stopped(&tx, audio(), &stop)).ok();
        });
        let delivered = done_rx.recv_timeout(std::time::Duration::from_secs(5)).expect("teardown hung");
        assert!(!delivered);
    }

    #[test]
    fn should_deliver_after_stop_when_the_consumer_is_still_reading() {
        let (tx, rx) = std::sync::mpsc::sync_channel(1);
        tx.send(audio()).unwrap();
        let stop = AtomicBool::new(true);
        let reader = std::thread::spawn(move || {
            std::thread::sleep(std::time::Duration::from_millis(30));
            rx.iter().take(2).count()
        });
        assert!(send_until_stopped(&tx, audio(), &stop));
        assert_eq!(reader.join().unwrap(), 2);
    }

    #[test]
    fn should_stop_when_the_receiver_is_gone() {
        let (tx, rx) = std::sync::mpsc::sync_channel(1);
        drop(rx);
        assert!(!send_until_stopped(&tx, audio(), &AtomicBool::new(false)));
    }

    #[test]
    fn resampler_passes_16k_through() {
        let input = sine(5000, 16_000.0);
        let mut resampler = StreamResampler::new(16_000).unwrap();
        let mut out = resampler.push(&input).unwrap();
        out.extend(resampler.flush().unwrap());
        assert_eq!(out, input);
    }

    /// Needs a real output device and permissions; run by hand with music
    /// playing and while speaking:
    /// `cargo test --lib manual_capture -- --ignored --nocapture`
    #[test]
    #[ignore]
    fn manual_capture_ten_seconds() {
        let mic = microphones().unwrap().into_iter().find(|m| m.is_default).map(|m| m.id);
        let (tx, rx) = std::sync::mpsc::sync_channel(1024);
        let capture = start_capture(mic.as_deref(), tx).unwrap();
        let (mut call_peak, mut mic_peak) = (0.0f32, 0.0f32);
        let end = std::time::Instant::now() + std::time::Duration::from_secs(10);
        while let Some(left) = end.checked_duration_since(std::time::Instant::now()) {
            match rx.recv_timeout(left) {
                Ok(Frame::Audio { source, samples }) => {
                    let peak = samples.iter().fold(0.0f32, |p, s| p.max(s.abs()));
                    match source {
                        Stream::Call => call_peak = call_peak.max(peak),
                        Stream::Mic => mic_peak = mic_peak.max(peak),
                    }
                }
                Ok(Frame::Error(e)) => println!("stream error: {e}"),
                Err(_) => break,
            }
        }
        drop(capture);
        println!("call peak {call_peak:.3}, mic peak {mic_peak:.3}");
        assert!(call_peak > 0.01 && mic_peak > 0.01);
    }
}
