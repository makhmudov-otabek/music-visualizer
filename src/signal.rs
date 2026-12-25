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
