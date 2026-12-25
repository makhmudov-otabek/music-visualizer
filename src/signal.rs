//! Sound made up by the program, to run and test it without any audio device.

use std::f32::consts::TAU;

use crate::capture::Frame;

pub const SAMPLE_RATE: u32 = 48_000;

/// A 440 Hz tone that wanders between the left and the right side every two seconds.
#[derive(Default)]
pub struct TestTone {
    sample: u64,
}

impl Iterator for TestTone {
    type Item = Frame;

    fn next(&mut self) -> Option<Frame> {
        // The pattern repeats every two seconds. Starting over then keeps the numbers
        // small and exact.
        let time = (self.sample % (2 * u64::from(SAMPLE_RATE))) as f32 / SAMPLE_RATE as f32;
        self.sample += 1;
        let right = 0.5 - 0.5 * (time * TAU / 2.0).cos();
        let wave = 0.8 * (time * TAU * 440.0).sin();
        Some([(1.0 - right) * wave, right * wave])
    }
}

/// A drum on every beat and a cymbal between them.
pub struct Drums {
    /// Samples from beat to beat.
    beat: f32,
    sample: u64,
    noise: u32,
}

impl Drums {
    pub fn new(tempo: f32) -> Self {
        Self {
            beat: 60.0 * SAMPLE_RATE as f32 / tempo,
            sample: 0,
            noise: 1,
        }
    }
}

impl Iterator for Drums {
    type Item = Frame;

    fn next(&mut self) -> Option<Frame> {
        let beats = self.sample as f64 / f64::from(self.beat);
        self.sample += 1;
        let seconds_since = |beats: f64| beats.fract() as f32 * self.beat / SAMPLE_RATE as f32;

        // The pitch of a drum falls quickly while it fades.
        let drum = seconds_since(beats);
        let turns = 50.0 * drum + 2.0 * (1.0 - (-drum / 0.03).exp());
        let drum = 0.8 * (-drum / 0.12).exp() * (TAU * turns).sin();

        self.noise = self
            .noise
            .wrapping_mul(1_664_525)
            .wrapping_add(1_013_904_223);
        let noise = (self.noise >> 8) as f32 / (1 << 24) as f32 - 0.5;
        // Silent until the first half beat.
        let cymbal = if beats < 0.5 {
            0.0
        } else {
            0.2 * (-seconds_since(beats + 0.5) / 0.03).exp() * noise
        };
        Some([drum + cymbal; 2])
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_tone_wanders_and_has_the_right_pitch() {
        let frames: Vec<Frame> = TestTone::default().take(2 * SAMPLE_RATE as usize).collect();
        let loudest = |part: &[Frame], channel: usize| {
            part.iter().fold(0.0_f32, |a, b| a.max(b[channel].abs()))
        };
        let (start, middle) = (&frames[..480], &frames[47_520..48_480]);
        assert!(loudest(start, 0) > 0.79 && loudest(start, 1) < 0.01);
        assert!(loudest(middle, 0) < 0.01 && loudest(middle, 1) > 0.79);
        // A wave crosses zero upward once per cycle.
        let both = |frame: Frame| frame[0] + frame[1];
        let cycles = frames
            .windows(2)
            .filter(|w| both(w[0]) < 0.0 && both(w[1]) >= 0.0);
        assert!(cycles.count().abs_diff(880) <= 1);
    }
}
