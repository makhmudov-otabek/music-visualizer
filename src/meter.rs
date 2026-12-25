//! Measures how loud the sound is.

use std::{
    sync::atomic::{AtomicU32, Ordering},
    time::Duration,
};

/// Anything quieter than this counts as silence.
const FLOOR_DB: f32 = -60.0;
/// How fast the meter falls when the sound gets quieter, in decibels per second.
const FALL_DB: f32 = 40.0;

/// The loudest moment since the last look. The audio thread writes it and the
/// drawing thread reads it, without either ever waiting for the other.
#[derive(Default)]
pub struct Level(AtomicU32);

impl Level {
    pub fn add(&self, samples: &[f32]) {
        // For numbers from 0 up, a larger `f32` also has the larger bit pattern, so
        // the loudest one can be kept with a whole-number instruction.
        let peak = samples.iter().fold(0.0_f32, |peak, s| peak.max(s.abs()));
        self.0.fetch_max(peak.to_bits(), Ordering::Relaxed);
    }

    /// Returns the level, from 0 to 1, and starts over.
    pub fn take(&self) -> f32 {
        f32::from_bits(self.0.swap(0, Ordering::Relaxed)).min(1.0)
    }
}

/// The meter on the screen: it jumps up at once and falls gradually.
pub struct Meter {
    db: f32,
}

impl Meter {
    pub fn new() -> Self {
        Self { db: FLOOR_DB }
    }

    pub fn update(&mut self, level: f32, passed: Duration) {
        let fallen = self.db - FALL_DB * passed.as_secs_f32();
        self.db = decibels(level).max(fallen).max(FLOOR_DB);
    }

    pub fn draw(&self, width: usize) -> String {
        let filled = ((1.0 - self.db / FLOOR_DB) * width as f32).round() as usize;
        let bar = "█".repeat(filled) + &"░".repeat(width - filled.min(width));
        if self.db <= FLOOR_DB {
            format!("{bar}  silence ")
        } else {
            format!("{bar} {:5.1} dB ", self.db)
        }
    }
}

/// Hearing works in ratios, so loudness is shown in decibels: 0 is the loudest
/// possible, and every 6 less is half the strength.
fn decibels(level: f32) -> f32 {
    20.0 * level.log10()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn level_keeps_the_loudest_sample_until_taken() {
        let level = Level::default();
        level.add(&[0.1, -0.7, 0.3]);
        level.add(&[0.2, f32::NAN]);
        assert_eq!(level.take(), 0.7);
        assert_eq!(level.take(), 0.0);
        level.add(&[-3.0]);
        assert_eq!(level.take(), 1.0);
    }

    #[test]
    fn meter_jumps_up_and_falls_to_silence() {
        let mut meter = Meter::new();
        let frame = Duration::from_millis(100);
        meter.update(1.0, frame);
        assert_eq!(meter.db, 0.0);
        meter.update(0.0, frame);
        assert_eq!(meter.db, -4.0);
        for _ in 0..20 {
            meter.update(0.0, frame);
        }
        assert_eq!(meter.db, FLOOR_DB);
        assert!(meter.draw(10).contains("silence"));
    }

    #[test]
    fn the_bar_fills_from_empty_to_full() {
        let filled = |db| Meter { db }.draw(20).matches('█').count();
        assert_eq!([filled(-60.0), filled(-30.0), filled(0.0)], [0, 10, 20]);
        assert!((decibels(0.5) + 6.02).abs() < 0.01);
    }
}
