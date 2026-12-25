//! Finds the beat of the music and its tempo.

use std::{collections::VecDeque, f32::consts::TAU, time::Duration};

use crate::analysis::Spectrum;

/// Steps in a second. In each one the detector measures how suddenly it got louder.
const STEPS: u32 = 100;
/// How many steps are remembered: 8 seconds.
const HISTORY: usize = 8 * STEPS as usize;
/// The slowest and fastest tempo it looks for, in beats a minute.
const SLOWEST: f32 = 60.0;
const FASTEST: f32 = 200.0;
/// Below this loudness, in decibels, nothing counts as a beat.
const QUIET: f32 = -55.0;

/// What the visuals know about the beat.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Beat {
    /// 1 on the beat, then falls to 0 before the next one.
    pub pulse: f32,
    /// How many beats there were so far.
    pub count: u32,
    /// Beats a minute, once it is clear.
    pub tempo: Option<f32>,
}

/// Listens to the sound and says when there is a beat.
pub struct BeatDetector {
    /// Samples in one step, and how many of them were heard so far.
    step: usize,
    heard: usize,
    /// The sound split into bass, middle and treble.
    split: [Smooth; 2],
    bands: [Envelope; 3],
    changes: Changes,
    /// How suddenly the drums got louder in each step, newest last.
    hits: VecDeque<f32>,
    /// How much was new in the whole sound in each step.
    news: VecDeque<f32>,
    steps_since_beat: f32,
    steps_since_tempo: usize,
    /// Steps from beat to beat, and until the next one. Only while the tempo is clear.
    rhythm: Option<Rhythm>,
    /// How well each time between beats has fit lately. One moment can be misleading.
    evidence: Vec<f32>,
    beat_due: bool,
    limit: Limit,
}

#[derive(Clone, Copy)]
struct Rhythm {
    period: f32,
    next: f32,
}

impl BeatDetector {
    /// Where bass becomes middle and middle becomes treble, in hertz.
    const SPLIT: [f32; 2] = [150.0, 2_500.0];
    /// How much a hit in each of them counts. Drums are in the bass, but claps and
    /// cymbals tell something too.
    const WEIGHTS: [f32; 3] = [1.0, 0.4, 0.4];
    /// Beats that are expected can be shown a little early, in steps. This makes up for
    /// the time it takes to capture and draw.
    const EARLY: f32 = 2.0;
    /// The tempo is worked out again after this many steps.
    const TEMPO_EVERY: usize = 25;

    pub fn new(sample_rate: u32) -> Self {
        Self {
            step: (sample_rate / STEPS) as usize,
            heard: 0,
            split: Self::SPLIT.map(|hertz| Smooth::new(hertz, sample_rate)),
            bands: [(); 3].map(|()| Envelope::new(sample_rate)),
            changes: Changes::new((sample_rate / STEPS) as usize),
            hits: VecDeque::from(vec![0.0; HISTORY]),
            news: VecDeque::from(vec![0.0; HISTORY]),
            steps_since_beat: 0.0,
            steps_since_tempo: 0,
            rhythm: None,
            evidence: Vec::new(),
            beat_due: false,
            limit: Limit::default(),
        }
    }

    pub fn hear(&mut self, samples: impl Iterator<Item = f32>) {
        for sample in samples {
            let [bass, no_treble] = self.split.each_mut().map(|smooth| smooth.hear(sample));
            let parts = [bass, no_treble - bass, sample - no_treble];
            for (band, part) in self.bands.iter_mut().zip(parts) {
                band.hear(part);
            }
            self.changes.hear(sample);
            self.heard += 1;
            if self.heard == self.step {
                self.heard = 0;
                self.finish_step();
            }
        }
    }

    /// Some outputs send nothing at all while they are silent.
    pub fn hear_silence(&mut self, passed: Duration) {
        let samples = passed.as_secs_f32() * (self.step as u32 * STEPS) as f32;
        self.hear(std::iter::repeat_n(0.0, samples as usize));
    }

    /// The beat to show in this frame.
    pub fn update(&mut self, passed: Duration) -> Beat {
        let due = std::mem::take(&mut self.beat_due);
        self.limit.update(due, passed.as_secs_f32());
        Beat {
            pulse: self.limit.pulse,
            count: self.limit.count,
            tempo: self
                .rhythm
                .map(|rhythm| 60.0 * STEPS as f32 / rhythm.period),
        }
    }

    fn finish_step(&mut self) {
        let rises = self.bands.iter_mut().map(Envelope::rise);
        let hit = rises.zip(Self::WEIGHTS).map(|(rise, w)| rise * w).sum();
        let stands_out = self.stands_out(hit);
        self.hits.pop_front();
        self.hits.push_back(hit);
        self.news.pop_front();
        self.news.push_back(self.changes.measure());
        self.steps_since_beat += 1.0;

        self.steps_since_tempo += 1;
        if self.steps_since_tempo == Self::TEMPO_EVERY {
            self.steps_since_tempo = 0;
            self.find_rhythm();
        }

        let quiet = self.bands.iter().all(|band| band.loudness() < QUIET);
        let beat = match &mut self.rhythm {
            Some(rhythm) => {
                rhythm.next -= 1.0;
                let now = rhythm.next <= Self::EARLY;
                if now {
                    rhythm.next += rhythm.period;
                }
                // A small correction must not count the same beat twice.
                now && self.steps_since_beat > rhythm.period / 2.0
            }
            None => stands_out && self.steps_since_beat > 60.0 * STEPS as f32 / FASTEST,
        };
        if beat && !quiet {
            self.steps_since_beat = 0.0;
            self.beat_due = true;
        }
    }

    /// Whether a hit is much stronger than usual in the last two seconds.
    fn stands_out(&self, hit: f32) -> bool {
        let recent = || self.hits.iter().rev().take(2 * STEPS as usize);
        let count = recent().count() as f32;
        let mean = recent().sum::<f32>() / count;
        let spread = (recent().map(|h| (h - mean).powi(2)).sum::<f32>() / count).sqrt();
        hit > 4.0 && hit > mean + 2.0 * spread
    }

    fn find_rhythm(&mut self) {
        // Every instrument helps to find the tempo, but the beat is where the drums are.
        let hits = self.hits.make_contiguous();
        let news = self.news.make_contiguous();
        let before = self.rhythm;
        self.rhythm = find_period(news, &mut self.evidence, before.map(|rhythm| rhythm.period))
            .map(|period| {
                // Where the beat should be if the last guess was right.
                let expected = before.map(|rhythm| period - rhythm.next);
                let since = steps_since_beat(hits, period, expected);
                Rhythm {
                    period,
                    next: period - since,
                }
            });
    }
}

/// Finds the time after which the hits repeat, in steps. `before` is the last answer.
fn find_period(hits: &[f32], evidence: &mut Vec<f32>, before: Option<f32>) -> Option<f32> {
    /// How similar the music must be to itself one beat later, from 0 to 1.
    const CLEAR: f32 = 0.15;
    /// How much the newest look changes the evidence. With four looks a second, most of
    /// it is from the last few seconds.
    const NEWEST: f32 = 0.06;
    /// How much better another answer must be.
    const STAYS: f32 = 1.3;
    let mean = hits.iter().sum::<f32>() / hits.len() as f32;
    // Beats rarely fall exactly on a step, so each hit counts for the steps around it too.
    let hits: Vec<f32> = hits
        .windows(3)
        .map(|hit| (hit[0] + 2.0 * hit[1] + hit[2]) / 4.0 - mean)
        .collect();
    // How well the hits match themselves when moved by some steps.
    let match_at = |steps: usize| {
        let pairs = hits.iter().zip(&hits[steps..]);
        pairs.map(|(a, b)| a * b).sum::<f32>() / (hits.len() - steps) as f32
    };
    let steps_a_minute = 60.0 * STEPS as f32;
    let shortest = (steps_a_minute / FASTEST) as usize;
    let longest = (steps_a_minute / SLOWEST) as usize;
    let matches: Vec<f32> = (0..=longest * 4 + 4).map(match_at).collect();
    if matches[0] < 1e-6 {
        evidence.clear();
        return None;
    }
    // One step may be off, more so after several beats.
    let near = |steps: usize, slack: usize| {
        let range = steps - slack..=steps + slack;
        range.map(|i| matches[i]).fold(f32::MIN, f32::max)
    };

    let score = |period: usize| {
        // The next four beats all have to match. Rhythms such as "one and a half beats"
        // fit some of the time, but not every time.
        let four = [1, 2, 3, 4].map(|beats| near(period * beats, beats.div_ceil(2)));
        let worst = four.iter().fold(f32::MAX, |a, b| a.min(*b));
        let repeats = four.iter().sum::<f32>() / 4.0 + worst;
        // If two of these fit much better than one, every second hit is something else,
        // such as a cymbal between two drums.
        let even = (near(period, 1) / near(period * 2, 1).max(1e-6)).clamp(0.0, 1.0);
        // A rhythm also repeats after two beats or half a beat. People mostly tap at a
        // middle speed.
        let octaves = (steps_a_minute / period as f32 / 120.0).log2();
        let usual = (-0.5 * (octaves / 0.7).powi(2)).exp();
        // Loud music must not count more than quiet music.
        repeats * even * usual / matches[0]
    };
    let scores = (shortest..=longest).map(score);
    if evidence.is_empty() {
        *evidence = scores.collect();
    } else {
        for (old, new) in evidence.iter_mut().zip(scores) {
            *old += (new - *old) * NEWEST;
        }
    }
    // Half or double the tempo often fits as well. A song rarely changes its tempo, so
    // the last answer stays until another one is clearly better.
    let value = |period: usize| {
        let same = before.is_some_and(|before| (before / period as f32 - 1.0).abs() < 0.04);
        evidence[period - shortest] * if same { STAYS } else { 1.0 }
    };
    let best = (shortest..=longest).max_by(|a, b| value(*a).total_cmp(&value(*b)))?;
    if near(best, 1) < CLEAR * matches[0] {
        return None;
    }

    // Looking several beats ahead gives a more exact answer.
    let mut period = best as f32;
    for beats in [1, 2, 4] {
        let middle = (period * beats as f32).round() as usize;
        let slack = if beats == 1 { 1 } else { 2 };
        let top =
            (middle - slack..=middle + slack).max_by(|a, b| matches[*a].total_cmp(&matches[*b]))?;
        period = top_between(&matches, top) / beats as f32;
    }
    Some(period)
}

/// The exact place of a top, judged by the values next to it.
fn top_between(values: &[f32], top: usize) -> f32 {
    let (left, middle, right) = (values[top - 1], values[top], values[top + 1]);
    let bend = left - 2.0 * middle + right;
    if bend >= 0.0 {
        return top as f32;
    }
    top as f32 + (0.5 * (left - right) / bend).clamp(-0.5, 0.5)
}

/// How many steps ago the last beat was, if they are `period` apart.
fn steps_since_beat(hits: &[f32], period: f32, expected: Option<f32>) -> f32 {
    let score = |since: usize| {
        let mut sum = 0.0;
        let mut weight = 1.0;
        let mut ago = since as f32;
        while (ago as usize) + 2 < hits.len() {
            let at = hits.len() - 1 - ago.round() as usize;
            let after = hits.get(at + 1).copied().unwrap_or_default();
            sum += weight * (hits[at] + 0.5 * (hits[at - 1] + after));
            // Older beats count less.
            weight *= 0.9;
            ago += period;
        }
        let same = expected.is_some_and(|expected| {
            let away = (since as f32 - expected).rem_euclid(period);
            away.min(period - away) < 3.0
        });
        sum * if same { 1.5 } else { 1.0 }
    };
    (0..period as usize)
        .max_by(|a, b| score(*a).total_cmp(&score(*b)))
        .unwrap_or_default() as f32
}

/// Measures how much of the sound was not there two steps earlier. A new note counts
/// even when the music as a whole doesn't get louder.
struct Changes {
    spectrum: Spectrum,
    recent: VecDeque<f32>,
    /// The strength of each frequency in the last two steps, older one first.
    before: [Vec<f32>; 2],
}

impl Changes {
    fn new(step: usize) -> Self {
        let length = (2 * step).next_power_of_two();
        let spectrum = Spectrum::new(length, length / 4);
        let nothing = vec![0.0; spectrum.amplitudes().count()];
        Self {
            spectrum,
            recent: VecDeque::from(vec![0.0; length]),
            before: [nothing.clone(), nothing],
        }
    }

    fn hear(&mut self, sample: f32) {
        self.recent.pop_front();
        self.recent.push_back(sample);
    }

    fn measure(&mut self) -> f32 {
        self.spectrum.measure(self.recent.make_contiguous());
        let [older, newer] = &mut self.before;
        // Our ears compare strengths in steps, much like a logarithm.
        let strengths = self
            .spectrum
            .amplitudes()
            .map(|a| (1.0 + 10_000.0 * a).ln());
        let mut change = 0.0;
        for ((older, newer), now) in older.iter_mut().zip(newer.iter_mut()).zip(strengths) {
            change += (now - *older).max(0.0);
            *older = std::mem::replace(newer, now);
        }
        change / older.len() as f32
    }
}

/// Lets only low notes through, by smoothing the sound twice.
struct Smooth {
    values: [f32; 2],
    part: f32,
}

impl Smooth {
    fn new(hertz: f32, sample_rate: u32) -> Self {
        Self {
            values: [0.0; 2],
            part: 1.0 - (-TAU * hertz / sample_rate as f32).exp(),
        }
    }

    fn hear(&mut self, sample: f32) -> f32 {
        let [first, second] = &mut self.values;
        *first += (sample - *first) * self.part;
        *second += (*first - *second) * self.part;
        *second
    }
}

/// Follows how loud a part of the sound is.
struct Envelope {
    value: f32,
    fall: f32,
    /// The loudness in the last three steps, in decibels.
    steps: [f32; 3],
}

impl Envelope {
    /// Seconds in which it gets quieter. Much shorter, and it would follow every single
    /// wave of a low note.
    const FALL: f32 = 0.08;

    fn new(sample_rate: u32) -> Self {
        Self {
            value: 0.0,
            fall: (-1.0 / (Self::FALL * sample_rate as f32)).exp(),
            steps: [-60.0; 3],
        }
    }

    fn hear(&mut self, sample: f32) {
        self.value = (self.value * self.fall).max(sample.abs());
    }

    fn loudness(&self) -> f32 {
        20.0 * (self.value + 0.001).log10()
    }

    /// Finishes a step. Returns how many decibels it got louder.
    fn rise(&mut self) -> f32 {
        let now = self.loudness();
        let rise = now - self.steps[0].max(self.steps[1]);
        self.steps = [self.steps[1], self.steps[2], now];
        rise.clamp(0.0, 20.0)
    }
}

/// Turns beats into pulses. Fast flashing can cause seizures in some people, so there
/// are never more than three pulses in a second.
struct Limit {
    pulse: f32,
    count: u32,
    since: f32,
}

impl Default for Limit {
    fn default() -> Self {
        Self {
            pulse: 0.0,
            count: 0,
            since: f32::MAX,
        }
    }
}

impl Limit {
    /// The shortest time between two pulses in seconds. In faster music every second
    /// beat is left out.
    const SHORTEST: f32 = 0.34;
    /// Seconds in which a pulse mostly fades.
    const FADE: f32 = 0.12;

    fn update(&mut self, beat: bool, passed: f32) {
        self.since += passed;
        self.pulse *= (-passed / Self::FADE).exp();
        if beat && self.since >= Self::SHORTEST {
            self.since = 0.0;
            self.pulse = 1.0;
            self.count = self.count.wrapping_add(1);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::signal::{Drums, SAMPLE_RATE};

    /// Hears music in pieces of 10 ms and returns when the beats were shown, in
    /// seconds, and the last tempo.
    fn listen(sound: impl Iterator<Item = f32>, seconds: usize) -> (Vec<f32>, Option<f32>) {
        let sound: Vec<f32> = sound.take(seconds * SAMPLE_RATE as usize).collect();
        let mut detector = BeatDetector::new(SAMPLE_RATE);
        let (mut beats, mut last) = (Vec::new(), Beat::default());
        for (i, piece) in sound.chunks(480).enumerate() {
            detector.hear(piece.iter().copied());
            let beat = detector.update(Duration::from_millis(10));
            if beat.count != last.count {
                beats.push((i + 1) as f32 / 100.0);
            }
            last = beat;
        }
        (beats, last.tempo)
    }

    fn drums(tempo: f32) -> impl Iterator<Item = f32> {
        Drums::new(tempo).map(|frame| frame[0])
    }

    fn noise() -> impl Iterator<Item = f32> {
        let mut state = 1_u32;
        std::iter::repeat_with(move || {
            state = state.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
            (state >> 8) as f32 / (1 << 24) as f32 - 0.5
        })
    }

    #[test]
    fn finds_the_tempo_of_drums() {
        for tempo in [75.0, 90.0, 100.0, 117.3, 120.0, 128.0, 140.0, 160.0] {
            let (_, found) = listen(drums(tempo), 12);
            let found = found.unwrap_or_default();
            assert!((found / tempo - 1.0).abs() < 0.01, "{tempo}: {found}");
        }
    }

    #[test]
    fn beats_are_shown_on_the_drum() {
        for tempo in [90.0, 120.0, 150.0] {
            let (beats, _) = listen(drums(tempo), 20);
            let gap = 60.0 / tempo;
            // Once it knows the rhythm.
            let beats: Vec<f32> = beats.into_iter().filter(|beat| *beat > 8.0).collect();
            assert!(beats.len().abs_diff((12.0 / gap) as usize) <= 1);
            for beat in beats {
                let away = (beat + gap / 2.0).rem_euclid(gap) - gap / 2.0;
                assert!(away.abs() < 0.035, "{tempo}: {beat} is {away} off");
            }
        }
    }

    #[test]
    fn the_first_beats_are_shown_before_the_tempo_is_known() {
        let (beats, _) = listen(drums(120.0), 2);
        assert!(beats.len() >= 3, "{beats:?}");
    }

    #[test]
    fn drums_are_found_in_other_music() {
        // A long chord and noise, together about as loud as the drums.
        let chord = (0..).map(|i| {
            let time = i as f32 / SAMPLE_RATE as f32;
            let wave = |hertz: f32| 0.1 * (TAU * hertz * time).sin();
            wave(110.0) + wave(277.2) + wave(329.6)
        });
        let music = drums(112.0).zip(chord).zip(noise());
        let music = music.map(|((drums, chord), noise)| 0.5 * drums + chord + 0.2 * noise);
        let tempo = listen(music, 12).1.unwrap_or_default();
        assert!((tempo - 112.0).abs() < 1.5, "{tempo}");
    }

    #[test]
    fn follows_a_new_tempo() {
        let songs = drums(100.0).take(15 * SAMPLE_RATE as usize);
        let tempo = listen(songs.chain(drums(135.0)), 28).1.unwrap_or_default();
        assert!((tempo - 135.0).abs() < 1.5, "{tempo}");
    }

    #[test]
    fn noise_and_silence_have_no_tempo() {
        assert_eq!(listen(noise(), 12).1, None);
        assert_eq!(listen(std::iter::repeat(0.0), 12), (vec![], None));
        let stopped = drums(120.0).take(12 * SAMPLE_RATE as usize);
        let (beats, tempo) = listen(stopped.chain(std::iter::repeat(0.0)), 24);
        assert_eq!(tempo, None);
        assert!(beats.iter().all(|beat| *beat < 12.7));
    }

    #[test]
    fn there_are_never_more_than_three_pulses_a_second() {
        let mut limit = Limit::default();
        let mut pulses = Vec::new();
        for frame in 0..600 {
            let before = limit.count;
            limit.update(true, 0.016);
            if limit.count != before {
                pulses.push(frame as f32 * 0.016);
            }
        }
        assert!(pulses.windows(4).all(|four| four[3] - four[0] > 1.0));
        // Fast music gets a steady pulse on every second beat.
        let (beats, _) = listen(drums(190.0), 14);
        let late: Vec<f32> = beats.into_iter().filter(|beat| *beat > 9.0).collect();
        assert!(
            late.windows(2)
                .all(|two| (two[1] - two[0] - 0.63).abs() < 0.05),
            "{late:?}"
        );
    }
}
