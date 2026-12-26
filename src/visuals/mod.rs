//! The different ways to show the music.

mod bars;
mod braille;
mod circle;
mod particles;
mod waterfall;
mod wave;

use std::time::Duration;

use ratatui::{buffer::Buffer, layout::Rect, style::Color};

use crate::{beat::Beat, motion::Motion, song::Song, theme::Theme};

#[cfg(feature = "window")]
pub use wave::Wave;

/// Everything a visual can show in one frame.
pub struct Scene<'a> {
    /// The name of the audio output.
    pub source: &'a str,
    /// The song that is playing, if it is known.
    pub song: Option<&'a Song>,
    pub motion: &'a Motion,
    /// The latest samples of the left and the right channel, oldest first.
    pub sound: [&'a [f32]; 2],
    pub beat: Beat,
    pub theme: &'a Theme,
    /// Move less and more slowly.
    pub calm: bool,
    /// The time since the last frame.
    pub passed: Duration,
}

impl Scene<'_> {
    /// The color of a note. On a beat, everything shifts a little toward the color of
    /// high notes and gets a little brighter. It is kept small, so that nothing flashes.
    fn color(&self, note: f32, light: f32) -> Color {
        let pulse = self.beat.pulse;
        self.theme.color(note + 0.15 * pulse, light + 0.1 * pulse)
    }
}

/// One way to show the music. A visual may remember things from frame to frame.
pub trait Visual {
    fn name(&self) -> &'static str;

    /// How many bars it wants for each of the two channels.
    fn bars_per_side(&self, area: Rect) -> usize;

    fn draw(&mut self, scene: &Scene, area: Rect, buffer: &mut Buffer);
}

/// `bars` is the number of bars in the first one, if it should always be the same.
pub fn all(bars: Option<usize>) -> Vec<Box<dyn Visual>> {
    vec![
        Box::new(bars::Bars::new(bars)),
        Box::new(wave::Wave::default()),
        Box::new(circle::Circle::default()),
        Box::new(particles::Particles::default()),
        Box::new(waterfall::Waterfall::default()),
    ]
}

/// The note, from 0 to 1, of a place on the screen from 0, the left side, to 1. Low
/// notes are in the middle.
fn note_at(place: f32) -> f32 {
    ((place - 0.5).abs() * 2.0).min(1.0)
}

#[cfg(test)]
mod testing {
    use super::*;

    pub const FRAME: Duration = Duration::from_millis(16);

    /// A visual with made-up music and a screen to draw on.
    pub struct Stage {
        pub motion: Motion,
        pub sound: Vec<f32>,
        pub area: Rect,
        pub beat: Beat,
        pub calm: bool,
        pub theme: Theme,
    }

    impl Stage {
        pub fn new(width: u16, height: u16) -> Self {
            Self {
                motion: Motion::default(),
                sound: vec![0.0; 4096],
                area: Rect::new(0, 0, width, height),
                beat: Beat::default(),
                calm: false,
                // Built in, so the result doesn't depend on the desktop.
                theme: crate::theme::for_tests().swap_remove(0),
            }
        }

        /// Shows one frame. `strength` gives the decibels of a note from 0 to 1.
        pub fn frame(&mut self, visual: &mut dyn Visual, strength: impl Fn(f32) -> f32) -> Buffer {
            let count = visual.bars_per_side(self.area);
            let strengths: Vec<f32> = (0..count)
                .map(|i| strength(i as f32 / count as f32))
                .collect();
            let silent = strengths.iter().all(|strength| *strength < -100.0);
            let mut buffer = Buffer::empty(self.area);
            self.motion.set_calm(self.calm);
            let scene = Scene {
                source: "Test",
                song: None,
                motion: self.motion.update([&strengths, &strengths], silent, FRAME),
                sound: [&self.sound; 2],
                beat: self.beat,
                theme: &self.theme,
                calm: self.calm,
                passed: FRAME,
            };
            visual.draw(&scene, self.area, &mut buffer);
            buffer
        }
    }

    /// The number of cells with something in them.
    pub fn filled(buffer: &Buffer) -> usize {
        buffer
            .content()
            .iter()
            .filter(|c| c.symbol() != " ")
            .count()
    }
}

#[cfg(test)]
mod tests {
    use super::{testing::*, *};

    #[test]
    fn every_visual_is_safe_at_any_size() {
        for mut visual in all(None) {
            for (width, height) in (0..30).flat_map(|w| (0..8).map(move |h| (w, h))) {
                // The same visual keeps running while the window changes.
                let mut stage = Stage::new(width, height);
                stage.sound = (0..4096).map(|i| (i as f32 * 0.1).sin()).collect();
                for _ in 0..3 {
                    stage.frame(visual.as_mut(), |_| -10.0);
                }
            }
        }
    }

    #[test]
    fn every_visual_shows_music_and_rests_in_silence() {
        for mut visual in all(None) {
            let name = visual.name();
            let mut stage = Stage::new(60, 20);
            stage.sound = (0..4096).map(|i| (i as f32 * 0.05).sin()).collect();
            let mut loud = 0;
            for _ in 0..200 {
                loud = filled(&stage.frame(visual.as_mut(), |note| -10.0 - 20.0 * note));
            }
            assert!(loud > 50, "{name}: {loud}");

            stage.sound.fill(0.0);
            for _ in 0..600 {
                stage.frame(visual.as_mut(), |_| -120.0);
            }
            // Something calm is left, and it moves.
            let before = stage.frame(visual.as_mut(), |_| -120.0);
            assert!(filled(&before) > 0 && filled(&before) <= loud, "{name}");
            let mut moved = false;
            for _ in 0..60 {
                moved |= stage.frame(visual.as_mut(), |_| -120.0) != before;
            }
            assert!(moved, "{name}");
        }
    }

    #[test]
    fn every_visual_shows_the_beat() {
        for mut visual in all(None) {
            let picture = |visual: &mut dyn Visual, pulse| {
                let mut stage = Stage::new(60, 20);
                stage.sound = (0..4096).map(|i| (i as f32 * 0.05).sin()).collect();
                (0..60).for_each(|_| _ = stage.frame(visual, |_| -10.0));
                stage.beat.pulse = pulse;
                stage.beat.count = pulse as u32;
                stage.frame(visual, |_| -10.0)
            };
            let (off, on) = (picture(visual.as_mut(), 0.0), picture(visual.as_mut(), 1.0));
            assert_ne!(off, on, "{}", visual.name());
        }
    }

    /// The average brightness of a picture, from 0 to 1.
    fn brightness(buffer: &Buffer) -> f32 {
        let light = |color| match color {
            Color::Rgb(r, g, b) => (f32::from(r) + f32::from(g) + f32::from(b)) / 765.0,
            _ => 0.0,
        };
        let cells = buffer.content().iter().map(|cell| {
            // How much of the cell the character covers.
            let ink = match cell.symbol().chars().next() {
                Some('█') => 1.0,
                Some('▀' | '▄') => 0.5,
                Some(dots @ '\u{2800}'..='\u{28ff}') => {
                    (dots as u32 & 255).count_ones() as f32 / 16.0
                }
                _ => 0.0,
            };
            ink * light(cell.fg) + (1.0 - ink) * light(cell.bg)
        });
        cells.sum::<f32>() / buffer.content().len() as f32
    }

    /// A tenth is what the web accessibility guidelines count as a flash.
    #[test]
    fn a_beat_is_not_a_flash() {
        for theme in crate::theme::for_tests() {
            for mut visual in all(None) {
                let mut stage = Stage::new(60, 20);
                stage.theme = theme.clone();
                stage.sound = (0..4096).map(|i| (i as f32 * 0.05).sin()).collect();
                let mut before = 0.0;
                for _ in 0..200 {
                    before = brightness(&stage.frame(visual.as_mut(), |_| -10.0));
                }
                stage.beat = Beat {
                    pulse: 1.0,
                    count: 1,
                    tempo: None,
                };
                let change = brightness(&stage.frame(visual.as_mut(), |_| -10.0)) - before;
                let name = visual.name();
                assert!(change.abs() < 0.1, "{name}, {}: {change}", theme.name);
            }
        }
    }

    #[test]
    fn low_notes_are_in_the_middle() {
        assert_eq!([0.0, 0.25, 0.5, 1.0].map(note_at), [1.0, 0.5, 0.0, 1.0]);
    }
}
