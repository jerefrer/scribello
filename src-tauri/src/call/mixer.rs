//! Aligns the call and microphone streams and sums them into one signal.

use std::collections::VecDeque;

use super::capture::{Frame, Stream};
use crate::engine::audio::SAMPLE_RATE;

/// How far one stream may lag the other before its missing samples count as
/// silence: 0.5 s.
const MAX_LAG: usize = SAMPLE_RATE as usize / 2;

/// Above this magnitude the sum is bent with `tanh` instead of clipping.
const LIMIT_THRESHOLD: f32 = 0.9;

pub struct Mixer {
    with_mic: bool,
    call: VecDeque<f32>,
    mic: VecDeque<f32>,
}

impl Mixer {
    pub fn new(with_mic: bool) -> Self {
        Self { with_mic, call: VecDeque::new(), mic: VecDeque::new() }
    }

    /// Queue the samples of an audio frame; error frames carry no audio.
    pub fn push(&mut self, frame: &Frame) {
        let Frame::Audio { source, samples } = frame else { return };
        match source {
            Stream::Call => self.call.extend(samples),
            Stream::Mic if self.with_mic => self.mic.extend(samples),
            Stream::Mic => {}
        }
    }

    /// Mixed samples that are ready: both sides delivered them, or one side
    /// lags by more than [`MAX_LAG`] and counts as silence.
    pub fn take_ready(&mut self) -> Vec<f32> {
        if !self.with_mic {
            return self.call.drain(..).collect();
        }
        let (short, long) = if self.call.len() <= self.mic.len() {
            (self.call.len(), self.mic.len())
        } else {
            (self.mic.len(), self.call.len())
        };
        let n = if long - short > MAX_LAG { long - MAX_LAG } else { short };
        let mut out = Vec::with_capacity(n);
        for _ in 0..n {
            let sum = self.call.pop_front().unwrap_or(0.0) + self.mic.pop_front().unwrap_or(0.0);
            out.push(soft_limit(sum));
        }
        out
    }

    /// Everything still queued, at the end of a recording: the shorter side
    /// counts as silence, so the tail of the longer one is kept.
    pub fn drain(&mut self) -> Vec<f32> {
        let n = self.call.len().max(self.mic.len());
        (0..n)
            .map(|_| soft_limit(self.call.pop_front().unwrap_or(0.0) + self.mic.pop_front().unwrap_or(0.0)))
            .collect()
    }
}

fn soft_limit(x: f32) -> f32 {
    let magnitude = x.abs();
    if magnitude <= LIMIT_THRESHOLD {
        return x;
    }
    // Continuous at the threshold, and approaches 1.0 without reaching it.
    let headroom = 1.0 - LIMIT_THRESHOLD;
    x.signum() * (LIMIT_THRESHOLD + headroom * ((magnitude - LIMIT_THRESHOLD) / headroom).tanh())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn audio(source: Stream, value: f32, len: usize) -> Frame {
        Frame::Audio { source, samples: vec![value; len] }
    }

    #[test]
    fn mixer_passes_call_through_without_mic() {
        let mut mixer = Mixer::new(false);
        mixer.push(&audio(Stream::Call, 0.1, 160));
        assert_eq!(mixer.take_ready(), vec![0.1; 160]);
    }

    #[test]
    fn mixer_sums_aligned_streams() {
        let mut mixer = Mixer::new(true);
        mixer.push(&audio(Stream::Call, 0.2, 160));
        mixer.push(&audio(Stream::Mic, 0.1, 160));
        let out = mixer.take_ready();
        assert_eq!(out.len(), 160);
        assert!(out.iter().all(|s| (s - 0.3).abs() < 1e-6));
    }

    #[test]
    fn mixer_fills_silence_when_mic_lags() {
        let mut mixer = Mixer::new(true);
        mixer.push(&audio(Stream::Call, 0.25, 9_600));
        let out = mixer.take_ready();
        assert!(out.len() >= 1_600);
        assert!(out.iter().all(|s| (s - 0.25).abs() < 1e-6));
    }

    #[test]
    fn mixer_waits_for_the_mic_within_the_lag_budget() {
        let mut mixer = Mixer::new(true);
        mixer.push(&audio(Stream::Call, 0.25, 4_000));
        assert!(mixer.take_ready().is_empty());
    }

    #[test]
    fn mixer_limits_peaks() {
        let mut mixer = Mixer::new(true);
        mixer.push(&audio(Stream::Call, 0.8, 160));
        mixer.push(&audio(Stream::Mic, 0.8, 160));
        let out = mixer.take_ready();
        assert_eq!(out.len(), 160);
        assert!(out.iter().all(|s| s.abs() <= 1.0));
    }

    #[test]
    fn mixer_leaves_sums_below_the_threshold_unchanged() {
        let mut mixer = Mixer::new(true);
        mixer.push(&audio(Stream::Call, 0.5, 160));
        mixer.push(&audio(Stream::Mic, 0.35, 160));
        let out = mixer.take_ready();
        assert_eq!(out.len(), 160);
        assert!(out.iter().all(|s| *s == 0.5 + 0.35));
    }

    #[test]
    fn drain_zero_fills_the_shorter_side_so_the_tail_is_kept() {
        let mut mixer = Mixer::new(true);
        mixer.push(&audio(Stream::Call, 0.2, 4_000));
        mixer.push(&audio(Stream::Mic, 0.1, 1_000));
        assert_eq!(mixer.take_ready().len(), 1_000);
        let out = mixer.drain();
        assert_eq!(out.len(), 3_000);
        assert!(out.iter().all(|s| (s - 0.2).abs() < 1e-6));
        assert!(mixer.drain().is_empty());
    }

    #[test]
    fn drain_returns_the_call_rest_without_mic() {
        let mut mixer = Mixer::new(false);
        mixer.push(&audio(Stream::Call, 0.1, 160));
        assert_eq!(mixer.drain(), vec![0.1; 160]);
    }

    #[test]
    fn mixer_ignores_error_frames() {
        let mut mixer = Mixer::new(false);
        mixer.push(&Frame::Error("boom".into()));
        assert!(mixer.take_ready().is_empty());
    }
}
