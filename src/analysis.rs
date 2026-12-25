//! Turns sound into the heights of bars.

use std::{f32::consts::TAU, sync::Arc, time::Duration};

use realfft::{RealFftPlanner, RealToComplex, num_complex::Complex};

/// The lowest and highest frequency shown, in hertz.
const LOWEST: f32 = 40.0;
const HIGHEST: f32 = 16_000.0;
/// How strong a frequency must be, in decibels, to show at all and to fill the screen.
const EMPTY_DB: f32 = -70.0;
const FULL_DB: f32 = -15.0;

/// Finds out which frequencies are in the latest bit of sound.
pub struct Analyzer {
    sample_rate: f32,
    /// The latest samples, oldest first. Its length is the length of the FFT.
    recent: Vec<f32>,
    /// Fades both ends of the samples to zero. Without it the abrupt ends would show
    /// up as frequencies that aren't in the music.
    window: Vec<f32>,
    fft: Arc<dyn RealToComplex<f32>>,
    faded: Vec<f32>,
    spectrum: Vec<Complex<f32>>,
    scratch: Vec<Complex<f32>>,
}

impl Analyzer {
    pub fn new(sample_rate: u32) -> Self {
        // About a twelfth of a second. Longer tells low notes apart better, but
        // follows the music more slowly.
        let length = (sample_rate as usize / 12).next_power_of_two();
        let fft = RealFftPlanner::new().plan_fft_forward(length);
        let window = (0..length)
            .map(|i| 0.5 - 0.5 * (TAU * i as f32 / length as f32).cos())
            .collect();
        Self {
            sample_rate: sample_rate as f32,
            recent: vec![0.0; length],
            window,
            faded: fft.make_input_vec(),
            spectrum: fft.make_output_vec(),
            scratch: fft.make_scratch_vec(),
            fft,
        }
    }

    /// Adds new samples and forgets the oldest ones.
    pub fn hear(&mut self, samples: &[f32]) {
        let length = self.recent.len();
        let new = &samples[samples.len().saturating_sub(length)..];
        self.recent.copy_within(new.len().., 0);
        self.recent[length - new.len()..].copy_from_slice(new);
    }

    /// Some outputs send nothing at all while they are silent.
    pub fn hear_silence(&mut self, passed: Duration) {
        let samples = (passed.as_secs_f32() * self.sample_rate) as usize;
        let samples = samples.min(self.recent.len());
        self.recent.copy_within(samples.., 0);
        let kept = self.recent.len() - samples;
        self.recent[kept..].fill(0.0);
    }

    /// The strength of `count` groups of frequencies, from 0 to 1, low ones first.
    pub fn bars(&mut self, count: usize) -> Vec<f32> {
        for ((faded, sample), window) in self.faded.iter_mut().zip(&self.recent).zip(&self.window) {
            *faded = sample * window;
        }
        self.fft
            .process_with_scratch(&mut self.faded, &mut self.spectrum, &mut self.scratch)
            .expect("the buffers were made by the FFT itself");

        let edges = edges(count, self.sample_rate);
        edges
            .windows(2)
            .map(|edge| {
                let db = 20.0 * self.strongest(edge[0], edge[1]).log10();
                ((db - EMPTY_DB) / (FULL_DB - EMPTY_DB)).clamp(0.0, 1.0)
            })
            .collect()
    }

    /// The strongest frequency in a range. A pure tone gives its own amplitude.
    fn strongest(&self, from: f32, to: f32) -> f32 {
        let bins_per_hertz = self.recent.len() as f32 / self.sample_rate;
        let (from, to) = (from * bins_per_hertz, to * bins_per_hertz);
        // Low bars are narrower than what the FFT can tell apart, so look between
        // its results too.
        let middle = (from + to) / 2.0;
        let below = middle as usize;
        let part = middle.fract();
        let between = self.amplitude(below) * (1.0 - part) + self.amplitude(below + 1) * part;
        (from.ceil() as usize..to.ceil() as usize)
            .map(|bin| self.amplitude(bin))
            .fold(between, f32::max)
    }

    fn amplitude(&self, bin: usize) -> f32 {
        let value = self.spectrum.get(bin).map_or(0.0, |value| value.norm());
        // Half of a wave's strength is in the mirrored part that a real FFT leaves
        // out, and the window takes away another half.
        value * 4.0 / self.recent.len() as f32
    }
}

/// The frequencies between bars. Each bar covers the same musical distance, the way
/// we hear pitch: every octave gets the same width.
fn edges(count: usize, sample_rate: f32) -> Vec<f32> {
    let highest = HIGHEST.min(sample_rate / 2.0);
    (0..=count)
        .map(|i| LOWEST * (highest / LOWEST).powf(i as f32 / count.max(1) as f32))
        .collect()
}

/// Bars as they are shown: they rise fast and fall slowly.
#[derive(Default)]
pub struct Motion {
    heights: Vec<f32>,
}

impl Motion {
    /// Seconds in which a bar covers most of the way up.
    const RISE: f32 = 0.02;
    /// How much of the screen a bar falls in a second.
    const FALL: f32 = 1.3;

    pub fn update(&mut self, targets: &[f32], passed: Duration) -> &[f32] {
        // The number of bars changes with the size of the window.
        self.heights.resize(targets.len(), 0.0);
        let passed = passed.as_secs_f32();
        let rise = 1.0 - (-passed / Self::RISE).exp();
        for (height, &target) in self.heights.iter_mut().zip(targets) {
            if target > *height {
                *height += (target - *height) * rise;
            } else {
                *height = (*height - Self::FALL * passed).max(target);
            }
        }
        &self.heights
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const RATES: [u32; 4] = [22_050, 44_100, 48_000, 96_000];

    fn tone(frequency: f32, amplitude: f32, rate: u32) -> Vec<f32> {
        (0..rate)
            .map(|i| amplitude * (TAU * frequency * i as f32 / rate as f32).sin())
            .collect()
    }

    fn tallest(bars: &[f32]) -> usize {
        (0..bars.len())
            .max_by(|a, b| bars[*a].total_cmp(&bars[*b]))
            .unwrap()
    }

    #[test]
    fn a_tone_lights_up_its_own_bar() {
        for rate in RATES {
            for frequency in [60.0, 440.0, 1_000.0, 5_000.0, 10_000.0] {
                for count in [10, 40] {
                    let mut analyzer = Analyzer::new(rate);
                    analyzer.hear(&tone(frequency, 0.1, rate));
                    let bars = analyzer.bars(count);
                    let edges = edges(count, rate as f32);
                    let expected = edges.iter().rposition(|edge| *edge <= frequency).unwrap();
                    let found = tallest(&bars);
                    // At the low end a tone can lean into the bar next to it.
                    let slack = usize::from(frequency < 100.0);
                    assert!(
                        found.abs_diff(expected) <= slack,
                        "{frequency} Hz at {rate}: bar {found} instead of {expected}"
                    );
                }
            }
        }
    }

    #[test]
    fn a_tone_leaves_far_away_bars_dark() {
        let mut analyzer = Analyzer::new(48_000);
        analyzer.hear(&tone(440.0, 0.1, 48_000));
        let bars = analyzer.bars(30);
        let own = tallest(&bars);
        for (i, bar) in bars.iter().enumerate() {
            assert!(i.abs_diff(own) < 5 || *bar < 0.05, "bar {i}: {bar}");
        }
    }

    #[test]
    fn silence_lights_up_nothing() {
        let mut analyzer = Analyzer::new(48_000);
        assert!(analyzer.bars(30).iter().all(|bar| *bar == 0.0));
        // Also when the output stops sending instead of sending zeros.
        analyzer.hear(&tone(440.0, 0.5, 48_000));
        assert!(analyzer.bars(30).iter().any(|bar| *bar > 0.5));
        for _ in 0..20 {
            analyzer.hear_silence(Duration::from_millis(16));
        }
        assert!(analyzer.bars(30).iter().all(|bar| *bar == 0.0));
    }

    #[test]
    fn strength_is_measured_correctly_and_small_pieces_add_up() {
        let samples = tone(1_000.0, 0.5, 48_000);
        let mut at_once = Analyzer::new(48_000);
        at_once.hear(&samples);
        let mut in_pieces = Analyzer::new(48_000);
        samples.chunks(77).for_each(|piece| in_pieces.hear(piece));
        assert_eq!(at_once.bars(20), in_pieces.bars(20));
        let strength = at_once.strongest(900.0, 1_100.0);
        assert!((strength - 0.5).abs() < 0.08, "{strength}");
    }

    #[test]
    fn bars_rise_faster_than_they_fall() {
        let frame = Duration::from_millis(16);
        let mut motion = Motion::default();
        let up = motion.update(&[1.0], frame)[0];
        assert!(up > 0.5);
        let down = up - motion.update(&[0.0], frame)[0];
        assert!(down > 0.0 && down < up / 5.0);
        for _ in 0..60 {
            motion.update(&[0.0], frame);
        }
        assert_eq!(motion.update(&[0.0, 0.0, 0.0], frame), [0.0; 3]);
    }
}
