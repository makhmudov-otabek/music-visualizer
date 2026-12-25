//! Turns measured strengths into bars that are pleasant to watch.

use std::{f32::consts::TAU, time::Duration};

/// A bar as it is shown. Both values go from 0 to 1, the top of the screen.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Bar {
    pub height: f32,
    /// The highest point the bar reached lately.
    pub peak: f32,
    /// Seconds since the bar reached its peak.
    peak_age: f32,
}

/// Everything that moves, from one frame to the next.
#[derive(Default)]
pub struct Motion {
    /// Move less and more slowly.
    calm: bool,
    gain: Gain,
    idle: Idle,
    bars: Vec<Bar>,
}

impl Motion {
    /// `sensitivity` is 1 usually. With more, fainter sounds show too.
    pub fn new(sensitivity: f32) -> Self {
        let mut motion = Self::default();
        motion.gain.range = Gain::RANGE * sensitivity;
        motion
    }

    pub fn set_calm(&mut self, calm: bool) {
        self.calm = calm;
    }

    /// Takes the strengths of the left and the right channel in decibels, low notes
    /// first, and moves the bars toward them. Low notes meet in the middle.
    pub fn update(&mut self, [left, right]: [&[f32]; 2], silent: bool, passed: Duration) -> &Self {
        let passed = passed.as_secs_f32();
        let strengths = || left.iter().rev().chain(right).copied();
        self.gain
            .follow(strengths().fold(f32::MIN, f32::max), silent, passed);

        // The number of bars changes with the size of the window.
        self.bars.resize(left.len() + right.len(), Bar::default());
        for (bar, strength) in self.bars.iter_mut().zip(strengths()) {
            bar.follow(self.gain.height(strength), self.calm, passed);
        }
        self.idle.update(silent, passed);
        self.idle.lift(&mut self.bars);
        self
    }

    /// The bars from left to right on the screen.
    pub fn bars(&self) -> &[Bar] {
        &self.bars
    }

    /// The idle wave around zero, for visuals that don't show bars. The place goes from
    /// 0 to 1. It is zero while music plays.
    pub fn rest(&self, place: f32) -> f32 {
        self.idle.strength * (self.idle.wave(place) - Idle::MIDDLE)
    }
}

impl Bar {
    /// Seconds in which a bar covers most of the way up.
    const RISE: f32 = 0.01;
    /// How much of the screen a bar falls in a second.
    const FALL: f32 = 1.3;
    /// The same for calm bars.
    const CALM_RISE: f32 = 0.3;
    const CALM_FALL: f32 = 0.3;
    /// Seconds a peak stays where it is, and how quickly it speeds up after that.
    const PEAK_HANGS: f32 = 0.4;
    const PEAK_GRAVITY: f32 = 2.0;

    fn follow(&mut self, target: f32, calm: bool, passed: f32) {
        let (rise, fall) = if calm {
            (Self::CALM_RISE, Self::CALM_FALL)
        } else {
            (Self::RISE, Self::FALL)
        };
        if target > self.height {
            self.height += (target - self.height) * (1.0 - (-passed / rise).exp());
        } else {
            self.height = (self.height - fall * passed).max(target);
        }

        self.peak_age += passed;
        let falling_for = self.peak_age - Self::PEAK_HANGS;
        if falling_for > 0.0 {
            self.peak -= Self::PEAK_GRAVITY * falling_for * passed;
        }
        if self.peak <= self.height {
            self.peak = self.height;
            self.peak_age = 0.0;
        }
    }
}

/// Follows how loud the music is, so that quiet and loud songs both fill the screen.
struct Gain {
    /// The strength, in decibels, that reaches the top of the screen.
    top: f32,
    /// The distance from the bottom to the top of the screen, in decibels.
    range: f32,
}

impl Default for Gain {
    fn default() -> Self {
        Self {
            top: Self::LOWEST,
            range: Self::RANGE,
        }
    }
}

impl Gain {
    /// The usual range.
    const RANGE: f32 = 40.0;
    /// Never amplify more than this, or faint noise would fill the screen.
    const LOWEST: f32 = -55.0;
    /// Getting louder is followed quickly. Getting quieter is followed slowly, or the
    /// quiet parts of a song would look just like the loud ones.
    const LOUDER: f32 = 0.05;
    const QUIETER: f32 = 6.0;

    fn follow(&mut self, loudest: f32, silent: bool, passed: f32) {
        // A pause says nothing about how loud the next song will be.
        if silent {
            return;
        }
        let target = loudest.max(Self::LOWEST);
        let seconds = if target > self.top {
            Self::LOUDER
        } else {
            Self::QUIETER
        };
        self.top += (target - self.top) * (1.0 - (-passed / seconds).exp());
    }

    fn height(&self, strength: f32) -> f32 {
        ((strength - self.top) / self.range + 1.0).clamp(0.0, 1.0)
    }
}

/// A low, slow wave to look at while nothing plays.
#[derive(Default)]
struct Idle {
    silent_for: f32,
    /// How visible the wave is, from 0 to 1.
    strength: f32,
    time: f32,
}

impl Idle {
    /// Seconds of silence before the wave appears. Songs have short pauses too.
    const PATIENCE: f32 = 1.5;
    const FADE_IN: f32 = 2.5;
    const FADE_OUT: f32 = 0.3;
    /// The average height of the wave.
    const MIDDLE: f32 = 0.13;
    /// Seconds after which the whole pattern repeats.
    const REPEATS: f32 = 60.0;

    fn update(&mut self, silent: bool, passed: f32) {
        self.time = (self.time + passed) % Self::REPEATS;
        self.silent_for = if silent {
            self.silent_for + passed
        } else {
            0.0
        };
        let change = if self.silent_for > Self::PATIENCE {
            passed / Self::FADE_IN
        } else {
            -passed / Self::FADE_OUT
        };
        self.strength = (self.strength + change).clamp(0.0, 1.0);
    }

    fn lift(&self, bars: &mut [Bar]) {
        if self.strength == 0.0 {
            return;
        }
        let count = bars.len() as f32;
        for (i, bar) in bars.iter_mut().enumerate() {
            let height = self.strength * self.wave(i as f32 / count);
            // The peak stays below, so it is hidden.
            bar.height = bar.height.max(height);
        }
    }

    /// The height at a place from 0, the left side, to 1.
    fn wave(&self, place: f32) -> f32 {
        // Whole numbers of turns, so nothing jumps when the time starts over.
        let turn = TAU * self.time / Self::REPEATS;
        let slow = (TAU * place * 1.5 - turn * 9.0).sin();
        let fast = (TAU * place * 2.5 + turn * 6.0).sin();
        Self::MIDDLE + 0.06 * slow + 0.04 * fast
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const FRAME: Duration = Duration::from_micros(16_667);

    /// Shows the same strengths for some seconds and returns the last bars.
    fn hold(motion: &mut Motion, left: &[f32], right: &[f32], seconds: f32) -> Vec<Bar> {
        let mut bars = Vec::new();
        for _ in 0..(seconds * 60.0) as usize {
            bars = motion.update([left, right], false, FRAME).bars().to_vec();
        }
        bars
    }

    fn silence(motion: &mut Motion, seconds: f32) -> Vec<Bar> {
        let mut bars = Vec::new();
        for _ in 0..(seconds * 60.0) as usize {
            bars = motion
                .update([&[-120.0; 8], &[-120.0; 8]], true, FRAME)
                .bars()
                .to_vec();
        }
        bars
    }

    #[test]
    fn quiet_and_loud_songs_look_the_same() {
        let song = |volume: f32| {
            let strengths = [volume, volume - 10.0, volume - 20.0];
            let mut motion = Motion::default();
            hold(&mut motion, &[0.0; 3], &[0.0; 3], 1.0);
            hold(&mut motion, &strengths, &strengths, 40.0)
        };
        let (quiet, loud) = (song(-45.0), song(-5.0));
        for (quiet, loud) in quiet.iter().zip(&loud) {
            assert!((quiet.height - loud.height).abs() < 0.05);
        }
        assert!(quiet[2].height > 0.95 && quiet[0].height < 0.6);
    }

    #[test]
    fn sensitivity_changes_only_faint_sounds() {
        let heights = [0.5, 1.0, 2.0].map(|sensitivity| {
            let mut motion = Motion::new(sensitivity);
            let bars = hold(&mut motion, &[-10.0, -25.0], &[-10.0, -25.0], 2.0);
            [bars[1].height, bars[0].height]
        });
        assert!(heights.iter().all(|[strong, _]| *strong > 0.95));
        assert!(heights.is_sorted_by(|[_, a], [_, b]| a + 0.1 < *b));
    }

    #[test]
    fn a_song_that_gets_louder_does_not_stay_cut_off() {
        let mut motion = Motion::default();
        hold(&mut motion, &[-45.0, -55.0], &[-45.0, -55.0], 5.0);
        let bars = hold(&mut motion, &[-5.0, -25.0], &[-5.0, -25.0], 1.0);
        assert!(bars[1].height > 0.95 && bars[0].height < 0.6);
    }

    #[test]
    fn faint_noise_does_not_fill_the_screen() {
        let bars = hold(&mut Motion::default(), &[-90.0; 4], &[-90.0; 4], 60.0);
        assert!(bars.iter().all(|bar| bar.height < 0.15));
    }

    #[test]
    fn low_notes_meet_in_the_middle_and_channels_keep_their_side() {
        let left = [-10.0, -20.0, -30.0];
        let right = [-30.0, -40.0, -50.0];
        let bars = hold(&mut Motion::default(), &left, &right, 5.0);
        let heights: Vec<_> = bars.iter().map(|bar| bar.height).collect();
        assert!(heights[..3].is_sorted());
        assert!(heights[3..].is_sorted_by(|a, b| a >= b));
        assert!(heights[2] > heights[3]);
    }

    #[test]
    fn bars_rise_faster_than_they_fall() {
        let mut bar = Bar::default();
        bar.follow(1.0, false, 0.016);
        let up = bar.height;
        assert!(up > 0.5);
        bar.follow(0.0, false, 0.016);
        let down = up - bar.height;
        assert!(down > 0.0 && down < up / 5.0);
    }

    #[test]
    fn calm_bars_move_slowly() {
        let mut bar = Bar::default();
        for target in [1.0, 0.0, 1.0, 0.0] {
            let before = bar.height;
            (0..6).for_each(|_| bar.follow(target, true, 0.016));
            assert!((bar.height - before).abs() < 0.3);
        }
    }

    #[test]
    fn peaks_hang_and_then_fall_onto_the_bar() {
        let mut bar = Bar::default();
        (0..30).for_each(|_| bar.follow(0.9, false, 0.016));
        let top = bar.peak;
        (0..20).for_each(|_| bar.follow(0.2, false, 0.016));
        assert_eq!(bar.peak, top);
        assert!(bar.height < top - 0.3);

        let mut steps = Vec::new();
        for _ in 0..120 {
            let before = bar.peak;
            bar.follow(0.2, false, 0.016);
            assert!(bar.peak >= bar.height);
            steps.push(before - bar.peak);
        }
        // It speeds up, and it ends up lying on the bar.
        assert!(steps[20] > steps[10]);
        assert_eq!(bar.peak, bar.height);
    }

    #[test]
    fn silence_becomes_a_low_wave_and_sound_ends_it() {
        let mut motion = Motion::default();
        hold(&mut motion, &[-20.0; 8], &[-20.0; 8], 2.0);
        // A short pause stays empty.
        let pause = silence(&mut motion, 1.4);
        assert!(pause.iter().all(|bar| bar.height == 0.0));
        let idle = silence(&mut motion, 5.0);
        assert!(idle.iter().all(|bar| (0.02..0.24).contains(&bar.height)));
        assert_ne!(idle, silence(&mut motion, 0.5));

        let mut quiet = [-120.0; 8];
        quiet[0] = -20.0;
        let back = hold(&mut motion, &quiet, &quiet, 0.4);
        assert!(back[7].height > 0.8 && back[0].height == 0.0);
    }

    #[test]
    fn the_idle_wave_repeats_without_a_jump() {
        let at = |time| Idle {
            time,
            ..Idle::default()
        };
        for place in [0.0, 0.3, 0.9] {
            let jump = at(0.0).wave(place) - at(Idle::REPEATS).wave(place);
            assert!(jump.abs() < 0.001);
        }
    }

    #[test]
    fn the_window_can_change_size() {
        let mut motion = Motion::default();
        for count in [5, 0, 1, 30] {
            let strengths = vec![-20.0; count];
            let bars = motion.update([&strengths, &strengths], count == 0, FRAME);
            assert_eq!(bars.bars().len(), count * 2);
        }
    }
}
