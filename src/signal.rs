//! Sound made up by the program, to run and test it without any audio device.

use std::f32::consts::TAU;

pub const SAMPLE_RATE: u32 = 48_000;

/// A 440 Hz tone that swells and fades every two seconds.
#[derive(Default)]
pub struct TestTone {
    sample: u64,
}

impl Iterator for TestTone {
    type Item = f32;

    fn next(&mut self) -> Option<f32> {
        // The pattern repeats every two seconds. Starting over then keeps the numbers
        // small and exact.
        let time = (self.sample % (2 * u64::from(SAMPLE_RATE))) as f32 / SAMPLE_RATE as f32;
        self.sample += 1;
        let volume = 0.5 - 0.5 * (time * TAU / 2.0).cos();
        Some(0.8 * volume * (time * TAU * 440.0).sin())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_tone_swells_and_has_the_right_pitch() {
        let samples: Vec<f32> = TestTone::default().take(2 * SAMPLE_RATE as usize).collect();
        let loudest = |part: &[f32]| part.iter().fold(0.0_f32, |a, b| a.max(b.abs()));
        assert!(loudest(&samples[..480]) < 0.01);
        assert!(loudest(&samples[47_520..48_480]) > 0.79);
        // A wave crosses zero upward once per cycle.
        let cycles = samples.windows(2).filter(|w| w[0] < 0.0 && w[1] >= 0.0);
        assert!(cycles.count().abs_diff(880) <= 1);
    }
}
