use ratatui::{buffer::Buffer, layout::Rect};

use super::{Scene, Visual, braille::Dots};

/// The shape of the sound itself, like on an oscilloscope.
#[derive(Default)]
pub struct Wave {
    /// How loud a sample must be to reach the edge.
    top: f32,
    /// The height of the line at each dot in the last frame.
    line: Vec<f32>,
}

impl Wave {
    /// Never amplify beyond this, or faint noise would fill the screen.
    const LOWEST_TOP: f32 = 0.01;
    /// Seconds in which it gets used to quieter music.
    const QUIETER: f32 = 4.0;

    fn follow(&mut self, samples: &[f32], passed: f32) {
        let loudest = samples.iter().fold(0.0_f32, |top, s| top.max(s.abs()));
        self.top += (loudest - self.top) * (1.0 - (-passed / Self::QUIETER).exp());
        self.top = self.top.max(loudest).max(Self::LOWEST_TOP);
    }
}

impl Wave {
    /// The height of the line, from -1 to 1, at this many places from left to right.
    pub fn line(&mut self, scene: &Scene, places: usize) -> &[f32] {
        let [left, right] = scene.sound;
        let sound: Vec<f32> = left.iter().zip(right).map(|(l, r)| (l + r) / 2.0).collect();
        let shown = steady_part(&sound);
        self.follow(shown, scene.passed.as_secs_f32());

        // A calm line follows the sound slowly instead of trembling with it.
        let part = if scene.calm {
            1.0 - (-scene.passed.as_secs_f32() / 0.4).exp()
        } else {
            1.0
        };
        self.line.resize(places, 0.0);
        for (i, line) in self.line.iter_mut().enumerate() {
            let place = i as f32 / places as f32;
            let sample = shown[(place * shown.len() as f32) as usize] / self.top;
            // The wave grows on the beat.
            let size = 0.75 + 0.2 * scene.beat.pulse;
            let value = sample * size + scene.motion.rest(place) * 3.0;
            *line += (value - *line) * part;
        }
        &self.line
    }
}

impl Visual for Wave {
    fn name(&self) -> &'static str {
        "Wave"
    }

    fn bars_per_side(&self, _: Rect) -> usize {
        // Only used to notice how loud the music is.
        8
    }

    fn draw(&mut self, scene: &Scene, area: Rect, buffer: &mut Buffer) {
        let (width, height) = Dots::size(area);
        // The middle of a dot. On the edge between two, faint noise would flicker.
        let middle = (height - 1.0) / 2.0;
        let mut dots = Dots::new(area);
        let mut last = None;
        for (x, value) in self.line(scene, width as usize).iter().enumerate() {
            let point = (x as f32, middle - value * middle);
            // Louder parts look like higher notes.
            let color = scene.color(value.abs(), 0.7 + 0.3 * value.abs());
            dots.line(last.unwrap_or(point), point, color);
            last = Some(point);
        }
        dots.paint(buffer);
    }
}

/// A quarter of the sound, beginning where the wave goes up through zero. Without that
/// the picture would jump sideways in every frame.
fn steady_part(sound: &[f32]) -> &[f32] {
    let length = sound.len() / 4;
    let latest = sound.len() - length;
    // Of all places to begin, the one before the biggest hill is the easiest to find
    // again in the next frame.
    let mut best = (0.0, latest);
    let (mut start, mut hill) = (None, 0.0);
    for i in (latest - length).max(1)..sound.len() {
        if sound[i] > 0.0 {
            if sound[i - 1] <= 0.0 && i <= latest {
                (start, hill) = (Some(i), 0.0);
            }
            hill += sound[i];
        } else {
            if let Some(start) = start.take()
                && hill > best.0
            {
                best = (hill, start);
            }
            if i > latest {
                break;
            }
        }
    }
    &sound[best.1..best.1 + length]
}

#[cfg(test)]
mod tests {
    use super::{super::testing::*, *};

    #[test]
    fn the_picture_of_a_steady_tone_stands_still() {
        let tone = |shift: usize| -> Vec<f32> {
            (0..4096)
                .map(|i| ((i + shift) as f32 * std::f32::consts::TAU / 200.0).sin())
                .collect()
        };
        let mut wave = Wave::default();
        let mut stage = Stage::new(40, 10);
        stage.sound = tone(0);
        let first = stage.frame(&mut wave, |_| -10.0);
        for shift in [37, 90, 151] {
            stage.sound = tone(shift);
            assert_eq!(stage.frame(&mut wave, |_| -10.0), first);
        }
    }

    #[test]
    fn quiet_and_loud_waves_have_the_same_height() {
        let picture = |volume: f32| {
            let mut stage = Stage::new(40, 10);
            stage.sound = (0..4096)
                .map(|i| volume * (i as f32 * 0.03).sin())
                .collect();
            stage.frame(&mut Wave::default(), |_| -10.0)
        };
        assert_eq!(filled(&picture(0.02)), filled(&picture(0.9)));
        // Something this faint stays a flat line.
        assert_eq!(filled(&picture(0.00001)), 40);
    }
}
