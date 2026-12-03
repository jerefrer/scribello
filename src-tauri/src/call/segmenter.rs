//! Cuts the call's sound into utterances for the live captions.
//!
//! Pure: the caller says, for each block of samples, whether the voice
//! activity detector hears speech in it. While an utterance goes on it is
//! offered for recognition about once a second (a partial); at a pause, or
//! once it gets too long, it is offered one last time (a final).

use std::collections::VecDeque;

use crate::engine::audio::SAMPLE_RATE;

#[derive(Clone, Debug)]
pub struct SegmenterConfig {
    /// Seconds of speech between two partials of the same utterance.
    pub partial_every: f64,
    /// An utterance this long is made final even without a pause, so a
    /// monologue still gets final captions.
    pub max_utterance: f64,
    /// Speech shorter than this (a cough, a click) is dropped.
    pub min_utterance: f64,
    /// Seconds of sound kept before the detector hears speech: it reacts a
    /// little late and would otherwise cut the first syllable.
    pub pre_roll: f64,
}

impl Default for SegmenterConfig {
    fn default() -> Self {
        Self { partial_every: 1.0, max_utterance: 18.0, min_utterance: 0.4, pre_roll: 0.3 }
    }
}

/// Audio to recognise. `start` is in seconds from the start of the recording.
#[derive(Clone, Debug, PartialEq)]
pub enum Job {
    Partial { utterance: u64, start: f64, samples: Vec<f32> },
    Final { utterance: u64, start: f64, samples: Vec<f32> },
}

struct Utterance {
    /// First sample, counted from the start of the recording.
    first: u64,
    samples: Vec<f32>,
    /// Samples heard as speech, the pre-roll excluded.
    speech: usize,
    next_partial: usize,
}

pub struct Segmenter {
    partial_every: usize,
    max_utterance: usize,
    min_utterance: usize,
    pre_roll_len: usize,
    /// Samples pushed so far.
    clock: u64,
    next_id: u64,
    current: Option<Utterance>,
    pre_roll: VecDeque<f32>,
}

fn to_samples(seconds: f64) -> usize {
    (seconds * f64::from(SAMPLE_RATE)).round().max(0.0) as usize
}

impl Segmenter {
    pub fn new(cfg: SegmenterConfig) -> Self {
        Self {
            partial_every: to_samples(cfg.partial_every).max(1),
            max_utterance: to_samples(cfg.max_utterance).max(1),
            min_utterance: to_samples(cfg.min_utterance),
            pre_roll_len: to_samples(cfg.pre_roll),
            clock: 0,
            next_id: 0,
            current: None,
            pre_roll: VecDeque::new(),
        }
    }

    pub fn push(&mut self, samples: &[f32], speech: bool) -> Vec<Job> {
        let mut jobs = Vec::new();
        if speech {
            let partial_every = self.partial_every;
            let clock = self.clock;
            let pre_roll = &mut self.pre_roll;
            let u = self.current.get_or_insert_with(|| Utterance {
                first: clock - pre_roll.len() as u64,
                samples: pre_roll.drain(..).collect(),
                speech: 0,
                next_partial: partial_every,
            });
            u.samples.extend_from_slice(samples);
            u.speech += samples.len();
            if u.speech >= self.max_utterance {
                jobs.extend(self.end_utterance());
            } else if u.speech >= u.next_partial {
                u.next_partial += self.partial_every;
                jobs.push(Job::Partial {
                    utterance: self.next_id,
                    start: seconds(u.first),
                    // The utterance keeps growing; the job needs its own copy.
                    samples: u.samples.clone(),
                });
            }
        } else {
            jobs.extend(self.end_utterance());
            self.pre_roll.extend(samples.iter().copied());
            let excess = self.pre_roll.len().saturating_sub(self.pre_roll_len);
            self.pre_roll.drain(..excess);
        }
        self.clock += samples.len() as u64;
        jobs
    }

    /// Ends the recording: the utterance in progress, if long enough, becomes final.
    pub fn finish(&mut self) -> Vec<Job> {
        self.end_utterance().into_iter().collect()
    }

    fn end_utterance(&mut self) -> Option<Job> {
        let u = self.current.take()?;
        let id = self.next_id;
        self.next_id += 1;
        (u.speech >= self.min_utterance.max(1)).then(|| Job::Final {
            utterance: id,
            start: seconds(u.first),
            samples: u.samples,
        })
    }
}

fn seconds(sample: u64) -> f64 {
    sample as f64 / f64::from(SAMPLE_RATE)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::engine::audio::SAMPLE_RATE;

    const STEP: usize = SAMPLE_RATE as usize / 10;

    /// Feeds `seconds` of audio in 0.1 s pushes, all speech or all silence.
    fn feed(seg: &mut Segmenter, seconds: f64, speech: bool) -> Vec<Job> {
        let pushes = (seconds * 10.0).round() as usize;
        (0..pushes).flat_map(|_| seg.push(&vec![0.0; STEP], speech)).collect()
    }

    fn seconds(samples: &[f32]) -> f64 {
        samples.len() as f64 / f64::from(SAMPLE_RATE)
    }

    fn finals(jobs: &[Job]) -> Vec<&Job> {
        jobs.iter().filter(|j| matches!(j, Job::Final { .. })).collect()
    }

    #[test]
    fn emits_partial_every_second_while_speaking() {
        // Arrange
        let mut seg = Segmenter::new(SegmenterConfig::default());

        // Act
        let jobs = feed(&mut seg, 2.5, true);

        // Assert
        let sizes: Vec<usize> = jobs
            .iter()
            .map(|j| match j {
                Job::Partial { samples, .. } => samples.len(),
                Job::Final { .. } => panic!("no pause, no final: {j:?}"),
            })
            .collect();
        assert_eq!(sizes.len(), 2);
        assert!(sizes[1] > sizes[0], "partials should grow: {sizes:?}");
    }

    #[test]
    fn emits_final_on_pause() {
        // Arrange
        let mut seg = Segmenter::new(SegmenterConfig::default());

        // Act
        let mut jobs = feed(&mut seg, 1.5, true);
        jobs.extend(feed(&mut seg, 0.5, false));
        jobs.extend(feed(&mut seg, 1.5, true));

        // Assert
        let finals = finals(&jobs);
        assert_eq!(finals.len(), 1);
        let Job::Final { utterance, samples, .. } = finals[0] else { unreachable!() };
        assert!((seconds(samples) - 1.5).abs() <= 0.31, "final lasts {} s", seconds(samples));
        let next = jobs.iter().rev().find_map(|j| match j {
            Job::Partial { utterance, .. } => Some(*utterance),
            Job::Final { .. } => None,
        });
        assert!(next.is_some_and(|n| n != *utterance), "next utterance id {next:?} vs {utterance}");
    }

    #[test]
    fn ignores_blips_shorter_than_min() {
        // Arrange
        let mut seg = Segmenter::new(SegmenterConfig::default());

        // Act
        let mut jobs = feed(&mut seg, 0.2, true);
        jobs.extend(feed(&mut seg, 1.0, false));
        jobs.extend(seg.finish());

        // Assert
        assert!(jobs.is_empty(), "got {jobs:?}");
    }

    #[test]
    fn forces_final_at_max_utterance() {
        // Arrange
        let mut seg = Segmenter::new(SegmenterConfig::default());

        // Act
        let jobs = feed(&mut seg, 40.0, true);

        // Assert
        let finals: Vec<(u64, f64, f64)> = finals(&jobs)
            .into_iter()
            .map(|j| match j {
                Job::Final { utterance, start, samples } => (*utterance, *start, seconds(samples)),
                Job::Partial { .. } => unreachable!(),
            })
            .collect();
        assert_eq!(finals.len(), 2, "finals: {finals:?}");
        assert!((finals[0].1 - 0.0).abs() < 1e-6 && (finals[0].2 - 18.0).abs() < 0.11, "{finals:?}");
        assert!((finals[1].1 - 18.0).abs() < 0.11 && (finals[1].2 - 18.0).abs() < 0.11, "{finals:?}");
        let after: Vec<&Job> = jobs.iter().skip_while(|j| !matches!(j, Job::Final { .. })).skip(1).collect();
        let last = after.last().map(|j| match j {
            Job::Partial { utterance, .. } | Job::Final { utterance, .. } => *utterance,
        });
        assert!(last.is_some_and(|u| u > finals[1].0), "speech should continue in a new utterance");
    }

    #[test]
    fn start_times_are_relative_to_recording() {
        // Arrange
        let mut seg = Segmenter::new(SegmenterConfig::default());

        // Act
        let mut jobs = feed(&mut seg, 3.0, false);
        jobs.extend(feed(&mut seg, 1.5, true));

        // Assert
        let start = match jobs.first() {
            Some(Job::Partial { start, .. } | Job::Final { start, .. }) => *start,
            None => panic!("no job"),
        };
        assert!((start - 3.0).abs() <= 0.31, "start {start}");
    }

    #[test]
    fn should_finalize_the_utterance_in_progress_when_finished() {
        // Arrange
        let mut seg = Segmenter::new(SegmenterConfig::default());
        feed(&mut seg, 1.2, true);

        // Act
        let jobs = seg.finish();

        // Assert
        assert_eq!(finals(&jobs).len(), 1, "got {jobs:?}");
    }
}
