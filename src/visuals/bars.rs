use ratatui::{buffer::Buffer, layout::Rect};

use super::{Scene, Visual, note_at};

const BAR_WIDTH: u16 = 2;
const GAP: u16 = 1;

/// Bars that stand on the ground, the left channel on the left.
pub struct Bars;

impl Visual for Bars {
    fn name(&self) -> &'static str {
        "Bars"
    }

    fn bars_per_side(&self, area: Rect) -> usize {
        usize::from((area.width + GAP) / (BAR_WIDTH + GAP) / 2)
    }

    fn draw(&mut self, scene: &Scene, area: Rect, buffer: &mut Buffer) {
        let bars = scene.motion.bars();
        let used = (bars.len() as u16 * (BAR_WIDTH + GAP)).saturating_sub(GAP);
        let left = area.x + area.width.saturating_sub(used) / 2;
        for (i, bar) in bars.iter().enumerate() {
            let note = note_at((i as f32 + 0.5) / bars.len() as f32);
            // The bars hop on the beat.
            let height = bar.height * (0.92 + 0.08 * scene.beat.pulse);
            let peak_row = peak_row(bar.peak, area.height);
            let x = left + i as u16 * (BAR_WIDTH + GAP);
            for row in 0..area.height {
                // Brighter toward the top.
                let light = 0.45 + 0.55 * f32::from(row + 1) / f32::from(area.height);
                let (symbol, light) = match block(height, row, area.height) {
                    Some(block) => (block, light),
                    None if peak_row == Some(row) => ('▁', 1.0),
                    None => continue,
                };
                let y = area.bottom() - 1 - row;
                for x in (x..x + BAR_WIDTH).filter(|x| *x < area.right()) {
                    buffer[(x, y)]
                        .set_char(symbol)
                        .set_fg(scene.color(note, light));
                }
            }
        }
    }
}

/// The row, counted from the bottom, in which a peak is marked.
fn peak_row(peak: f32, rows: u16) -> Option<u16> {
    let row = (peak * f32::from(rows)) as u16;
    // A marker on the ground would only be a leftover.
    (row > 0).then(|| row.min(rows.saturating_sub(1)))
}

/// What to draw in a row, counted from the bottom, of a bar with a height from 0 to 1.
fn block(height: f32, row: u16, rows: u16) -> Option<char> {
    const PARTS: [char; 8] = ['▁', '▂', '▃', '▄', '▅', '▆', '▇', '█'];
    let eighths = (height * f32::from(rows) * 8.0).round() as usize;
    let here = eighths.saturating_sub(usize::from(row) * 8);
    PARTS.get(here.min(8).checked_sub(1)?).copied()
}

#[cfg(test)]
mod tests {
    use super::{super::testing::*, *};

    #[test]
    fn bars_grow_in_eighths_from_the_bottom() {
        let column = |height| (0..3).map(|row| block(height, row, 3)).collect::<Vec<_>>();
        assert_eq!(column(0.0), [None, None, None]);
        assert_eq!(column(1.0 / 24.0), [Some('▁'), None, None]);
        assert_eq!(column(0.5), [Some('█'), Some('▄'), None]);
        assert_eq!(column(1.0), [Some('█'); 3]);
    }

    #[test]
    fn peaks_are_marked_above_the_bar() {
        assert_eq!(peak_row(0.05, 10), None);
        assert_eq!(peak_row(0.55, 10), Some(5));
        assert_eq!(peak_row(1.0, 10), Some(9));
    }

    #[test]
    fn full_bars_fill_the_screen_and_leave_a_peak_behind() {
        let mut stage = Stage::new(20, 5);
        for _ in 0..60 {
            stage.frame(&mut Bars, |_| -10.0);
        }
        // Three bars on each side, two wide.
        assert_eq!(filled(&stage.frame(&mut Bars, |_| -10.0)), 6 * 2 * 5);
        for _ in 0..20 {
            stage.frame(&mut Bars, |_| -120.0);
        }
        let later = stage.frame(&mut Bars, |_| -120.0);
        assert_eq!(later[(10, 0)].symbol(), "▁");
        assert_eq!(later[(10, 1)].symbol(), " ");
    }
}
