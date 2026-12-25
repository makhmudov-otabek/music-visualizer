use std::collections::VecDeque;

use ratatui::{buffer::Buffer, layout::Rect, style::Color};

use super::{Scene, Visual, note_at};

/// Every line is one moment. New ones appear at the top and move down.
#[derive(Default)]
pub struct Waterfall {
    /// How strong each bar was, newest moment first.
    lines: VecDeque<Vec<f32>>,
    /// Seconds since the newest line was finished.
    waited: f32,
}

/// Seconds for each line. A character holds two lines.
const LINE: f32 = 1.0 / 15.0;
/// Fewer different colors mean less for the terminal to change.
const SHADES: f32 = 24.0;

impl Visual for Waterfall {
    fn name(&self) -> &'static str {
        "Waterfall"
    }

    fn bars_per_side(&self, area: Rect) -> usize {
        usize::from(area.width).div_ceil(2)
    }

    fn draw(&mut self, scene: &Scene, area: Rect, buffer: &mut Buffer) {
        let bars = scene.motion.bars();
        self.waited += scene.passed.as_secs_f32();
        let same_size = self.lines.front().is_some_and(|l| l.len() == bars.len());
        let line = if scene.calm { 2.0 * LINE } else { LINE };
        if self.waited >= line || !same_size {
            // Forgets what it is behind, for example after the window was hidden.
            self.waited %= line;
            self.lines.push_front(vec![0.0; bars.len()]);
            self.lines.truncate(usize::from(area.height) * 2);
        }
        // The newest line keeps the strongest value until it is finished.
        for (value, bar) in self.lines.iter_mut().flatten().zip(bars) {
            // A beat leaves a brighter line.
            let beat = 0.2 * scene.beat.pulse;
            *value = value.max((bar.height * 0.9 + beat * bar.height.sqrt()).min(1.0));
        }

        for (i, position) in area.positions().enumerate() {
            let column = i % usize::from(area.width);
            let place = (column as f32 + 0.5) / f32::from(area.width);
            let color = |line: usize| {
                let line = self.lines.get(line)?;
                // Older lines may be from a window with another width.
                let strength = *line.get((place * line.len() as f32) as usize)?;
                let shade = (strength.powf(1.6) * SHADES).round();
                (shade > 0.0).then(|| scene.theme.color(note_at(place), shade / SHADES))
            };
            let line = usize::from(position.y - area.y) * 2;
            let cell = &mut buffer[position];
            match (color(line), color(line + 1)) {
                (None, None) => {}
                (Some(upper), lower) => {
                    cell.set_char('▀').set_fg(upper);
                    cell.set_bg(lower.unwrap_or(Color::Reset));
                }
                (None, Some(lower)) => {
                    cell.set_char('▄').set_fg(lower);
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::{super::testing::*, *};

    #[test]
    fn a_sound_moves_down() {
        let mut waterfall = Waterfall::default();
        let mut stage = Stage::new(20, 10);
        let row_of_sound = |buffer: &Buffer| {
            (0..10)
                .filter(|y| buffer[(10, *y)].symbol() != " ")
                .collect::<Vec<u16>>()
        };
        for _ in 0..10 {
            stage.frame(&mut waterfall, |_| -10.0);
        }
        assert_eq!(row_of_sound(&stage.frame(&mut waterfall, |_| -10.0))[0], 0);
        let mut buffer = Buffer::default();
        for _ in 0..70 {
            buffer = stage.frame(&mut waterfall, |_| -120.0);
        }
        let rows = row_of_sound(&buffer);
        assert!(rows[0] > 1 && *rows.last().unwrap() == 9, "{rows:?}");
    }
}
