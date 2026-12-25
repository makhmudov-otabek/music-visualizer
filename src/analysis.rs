//! Finds out how strong each part of the sound is, from low to high notes.

use std::{f32::consts::PI, sync::Arc, time::Duration};

use realfft::{RealFftPlanner, RealToComplex, num_complex::Complex};

/// The lowest and highest frequency shown, in hertz.
const LOWEST: f32 = 40.0;
const HIGHEST: f32 = 16_000.0;
/// Where the short view of the sound takes over from the long one, in hertz.
const CROSSOVER: f32 = 500.0;
/// Music gets weaker toward high notes. This many decibels are added for every octave
/// above 1000 Hz, and taken away below it, so that all bars get to move.
const TILT: f32 = 3.0;

/// Measures the latest bit of one channel.
pub struct Analyzer {
    sample_rate: f32,
    /// The latest samples, oldest first, as many as the long spectrum needs.
    recent: Vec<f32>,
    /// About a twelfth of a second. It can tell low notes apart, but reacts slowly.
    long: Spectrum,
    /// A quarter of that. High notes are far enough apart for it.
    short: Spectrum,
}

impl Analyzer {
    pub fn new(sample_rate: u32) -> Self {
        let length = (sample_rate as usize / 12).next_power_of_two();
        Self {
            sample_rate: sample_rate as f32,
            recent: vec![0.0; length],
            long: Spectrum::new(length, length / 8),
            short: Spectrum::new(length / 4, length / 16),
        }
    }

    /// Adds new samples and forgets the oldest ones.
    pub fn hear(&mut self, samples: impl ExactSizeIterator<Item = f32>) {
        let length = self.recent.len();
        let skipped = samples.len().saturating_sub(length);
        let new = samples.len() - skipped;
        self.recent.copy_within(new.., 0);
        for (kept, sample) in self.recent[length - new..]
            .iter_mut()
            .zip(samples.skip(skipped))
        {
            *kept = sample;
        }
    }

    /// Some outputs send nothing at all while they are silent.
    pub fn hear_silence(&mut self, passed: Duration) {
        let samples = (passed.as_secs_f32() * self.sample_rate) as usize;
        self.hear(std::iter::repeat_n(0.0, samples));
    }

    /// The latest samples, oldest first.
    pub fn recent(&self) -> &[f32] {
        &self.recent
    }

    /// The strength of `count` groups of frequencies in decibels, low ones first.
    pub fn strengths(&mut self, count: usize) -> Vec<f32> {
        self.long.measure(&self.recent);
        self.short.measure(&self.recent);
        edges(count, self.sample_rate)
            .windows(2)
            .map(|edge| {
                let middle = (edge[0] * edge[1]).sqrt();
                let spectrum = if middle < CROSSOVER {
                    &self.long
                } else {
                    &self.short
                };
                let power = spectrum.power(edge[0] / self.sample_rate, edge[1] / self.sample_rate);
                // The tiny number keeps silence finite.
                10.0 * (power + 1e-12).log10() + TILT * (middle / 1000.0).log2()
            })
            .collect()
    }
}

/// Splits samples into frequencies.
pub struct Spectrum {
    fft: Arc<dyn RealToComplex<f32>>,
    /// Fades both ends of the samples to zero. Without it the abrupt ends would show
    /// up as frequencies that aren't in the music.
    window: Vec<f32>,
    faded: Vec<f32>,
    values: Vec<Complex<f32>>,
    scratch: Vec<Complex<f32>>,
}

impl Spectrum {
    /// `fall` says how quickly it reacts to new sound, in samples.
    pub fn new(length: usize, fall: usize) -> Self {
        let fft = RealFftPlanner::new().plan_fft_forward(length);
        Self {
            window: window(length, fall),
            faded: fft.make_input_vec(),
            values: fft.make_output_vec(),
            scratch: fft.make_scratch_vec(),
            fft,
        }
    }

    /// Looks at the newest samples.
    pub fn measure(&mut self, samples: &[f32]) {
        let newest = &samples[samples.len() - self.window.len()..];
        for ((faded, sample), window) in self.faded.iter_mut().zip(newest).zip(&self.window) {
            *faded = sample * window;
        }
        self.fft
            .process_with_scratch(&mut self.faded, &mut self.values, &mut self.scratch)
            .expect("the buffers were made by the FFT itself");
    }

    /// The strength of each frequency, low ones first. The loudest possible tone has 1.
    pub fn amplitudes(&self) -> impl Iterator<Item = f32> {
        let whole = self.window.len() as f32 / 4.0;
        self.values.iter().map(move |value| value.norm() / whole)
    }

    /// The power between two frequencies, given as parts of the sample rate. The
    /// loudest possible tone has a power of 1.
    fn power(&self, from: f32, to: f32) -> f32 {
        let length = self.window.len() as f32;
        // Each value stands for the frequencies half a step around it. Low bars can be
        // narrower than one step, so values are counted by how much of them is inside.
        let (from, to) = (from * length + 0.5, to * length + 0.5);
        let sum: f32 = (from as usize..=to as usize)
            .filter_map(|bin| {
                let inside = to.min(bin as f32 + 1.0) - from.max(bin as f32);
                Some(self.values.get(bin)?.norm_sqr() * inside)
            })
            .sum();
        // Makes up for the window and for the mirrored half a real FFT leaves out.
        sum * 32.0 / (3.0 * length * length)
    }
}

/// A Hann window with its top moved toward the newest samples. The usual one, with the
/// top in the middle, would hardly notice a new sound until it is half a window old.
/// `fall` is the distance from the top to the end.
fn window(length: usize, fall: usize) -> Vec<f32> {
    let rise = length - fall;
    let slope = |i: usize, length: usize| 0.5 - 0.5 * (PI * i as f32 / length as f32).cos();
    (0..rise)
        .map(|i| slope(i, rise))
        .chain((0..fall).map(|i| slope(fall - i, fall)))
        .collect()
}

/// The frequencies between bars. Each bar covers the same musical distance, the way
/// we hear pitch: every octave gets the same width.
fn edges(count: usize, sample_rate: f32) -> Vec<f32> {
    let highest = HIGHEST.min(sample_rate / 2.0);
    (0..=count)
        .map(|i| LOWEST * (highest / LOWEST).powf(i as f32 / count.max(1) as f32))
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::f32::consts::TAU;

    const RATES: [u32; 4] = [22_050, 44_100, 48_000, 96_000];
    /// As good as nothing.
    const NOTHING: f32 = -90.0;

    fn tone(frequency: f32, amplitude: f32, rate: u32) -> Vec<f32> {
        (0..rate)
            .map(|i| amplitude * (TAU * frequency * i as f32 / rate as f32).sin())
            .collect()
    }

    fn strengths(samples: &[f32], rate: u32, count: usize) -> Vec<f32> {
        let mut analyzer = Analyzer::new(rate);
        analyzer.hear(samples.iter().copied());
        analyzer.strengths(count)
    }

    fn strongest(bars: &[f32]) -> usize {
        (0..bars.len())
            .max_by(|a, b| bars[*a].total_cmp(&bars[*b]))
            .unwrap()
    }

    #[test]
    fn a_tone_lights_up_its_own_bar() {
        for rate in RATES {
            for frequency in [60.0, 440.0, 1_000.0, 5_000.0, 10_000.0] {
                for count in [10, 40] {
                    let bars = strengths(&tone(frequency, 0.1, rate), rate, count);
                    let edges = edges(count, rate as f32);
                    let expected = edges.iter().rposition(|edge| *edge <= frequency).unwrap();
                    let found = strongest(&bars);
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
        for frequency in [100.0, 440.0, 3_000.0] {
            let bars = strengths(&tone(frequency, 0.5, 48_000), 48_000, 30);
            let own = strongest(&bars);
            for (i, bar) in bars.iter().enumerate() {
                assert!(
                    i.abs_diff(own) < 5 || *bar < bars[own] - 40.0,
                    "{frequency} Hz, bar {i}: {bar}"
                );
            }
        }
    }

    #[test]
    fn silence_lights_up_nothing() {
        let mut analyzer = Analyzer::new(48_000);
        assert!(analyzer.strengths(30).iter().all(|bar| *bar < NOTHING));
        // Also when the output stops sending instead of sending zeros.
        analyzer.hear(tone(440.0, 0.5, 48_000).into_iter());
        assert!(analyzer.strengths(30).iter().any(|bar| *bar > -20.0));
        for _ in 0..20 {
            analyzer.hear_silence(Duration::from_millis(16));
        }
        assert!(analyzer.strengths(30).iter().all(|bar| *bar < NOTHING));
    }

    #[test]
    fn power_is_measured_correctly_by_both_spectrums() {
        for frequency in [200.0, 1_000.0] {
            let mut analyzer = Analyzer::new(48_000);
            analyzer.hear(tone(frequency, 0.5, 48_000).into_iter());
            analyzer.strengths(1);
            for spectrum in [&analyzer.long, &analyzer.short] {
                let power = spectrum.power(0.0, 0.5);
                assert!((power - 0.25).abs() < 0.01, "{frequency} Hz: {power}");
            }
        }
    }

    #[test]
    fn small_pieces_add_up() {
        let samples = tone(1_000.0, 0.5, 48_000);
        let mut in_pieces = Analyzer::new(48_000);
        for piece in samples.chunks(77) {
            in_pieces.hear(piece.iter().copied());
        }
        assert_eq!(in_pieces.strengths(20), strengths(&samples, 48_000, 20));
    }

    /// Bars get wider toward high notes, so equally strong noise everywhere rises by
    /// 3 decibels an octave. The tilt adds its own on top.
    #[test]
    fn high_notes_are_lifted_evenly() {
        let mut state = 1_u32;
        let mut noise = || {
            state = state.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
            state as f32 / u32::MAX as f32 - 0.5
        };
        let mut analyzer = Analyzer::new(48_000);
        let mut average = [0.0; 4];
        for _ in 0..200 {
            analyzer.hear((0..4_096).map(|_| noise()).collect::<Vec<_>>().into_iter());
            for (sum, bar) in average.iter_mut().zip(analyzer.strengths(4)) {
                *sum += bar / 200.0;
            }
        }
        let octaves = (HIGHEST / LOWEST).log2() / 4.0;
        for pair in average.windows(2) {
            let rise = (pair[1] - pair[0]) / octaves;
            assert!((rise - 3.0 - TILT).abs() < 0.6, "{average:?}");
        }
    }
}
