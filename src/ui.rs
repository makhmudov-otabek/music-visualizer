use std::time::Duration;

use ratatui::{
    Frame,
    buffer::Buffer,
    layout::{Constraint, Layout, Rect},
    style::{Color, Stylize},
    text::Line,
};

use crate::motion::Bar;

const BAR_WIDTH: u16 = 2;
const GAP: u16 = 1;
/// Colors of the lowest and the highest frequencies, in the middle and at the sides.
const LOW: (u8, u8, u8) = (70, 130, 255);
const HIGH: (u8, u8, u8) = (255, 90, 170);

/// How many bars fit for each of the two channels.
pub fn bars_per_side(width: u16) -> usize {
    usize::from((width + GAP) / (BAR_WIDTH + GAP) / 2)
}

/// `delay` is shown when it is given.
pub fn draw(frame: &mut Frame, bars: &[Bar], source: &str, delay: Option<Duration>) {
    let [bars_area, help_area] =
        Layout::vertical([Constraint::Fill(1), Constraint::Length(1)]).areas(frame.area());
    draw_bars(frame.buffer_mut(), bars_area, bars);
    let delay = delay.map_or(String::new(), |delay| {
        format!(" ({} ms)", delay.as_millis())
    });
    frame.render_widget(
        Line::from(format!("{source} · d delay{delay} · q quit"))
            .centered()
            .dim(),
        help_area,
    );
}

fn draw_bars(buffer: &mut Buffer, area: Rect, bars: &[Bar]) {
    let used = (bars.len() as u16 * (BAR_WIDTH + GAP)).saturating_sub(GAP);
    let left = area.x + area.width.saturating_sub(used) / 2;
    for (i, bar) in bars.iter().enumerate() {
        // From 0 in the middle to 1 at both sides.
        let side = bars.len() as f32 / 2.0;
        let position = ((i as f32 + 0.5 - side).abs() / side).min(1.0);
        let peak_row = peak_row(bar.peak, area.height);
        let x = left + i as u16 * (BAR_WIDTH + GAP);
        for row in 0..area.height {
            // Brighter toward the top.
            let light = 0.45 + 0.55 * f32::from(row + 1) / f32::from(area.height);
            let (symbol, light) = match block(bar.height, row, area.height) {
                Some(block) => (block, light),
                None if peak_row == Some(row) => ('▁', 1.0),
                None => continue,
            };
            let y = area.bottom() - 1 - row;
            for x in (x..x + BAR_WIDTH).filter(|x| *x < area.right()) {
                buffer[(x, y)]
                    .set_char(symbol)
                    .set_fg(color(position, light));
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

fn color(position: f32, light: f32) -> Color {
    let part = |low: u8, high: u8| {
        ((f32::from(low) + (f32::from(high) - f32::from(low)) * position) * light) as u8
    };
    Color::Rgb(
        part(LOW.0, HIGH.0),
        part(LOW.1, HIGH.1),
        part(LOW.2, HIGH.2),
    )
}

#[cfg(test)]
mod tests {
    use super::*;
    use ratatui::{Terminal, backend::TestBackend};

    fn screen(width: u16, height: u16, bars: &[Bar]) -> String {
        let mut terminal = Terminal::new(TestBackend::new(width, height)).unwrap();
        terminal
            .draw(|frame| draw(frame, bars, "Test", Some(Duration::from_millis(31))))
            .unwrap();
        terminal.backend().to_string()
    }

    fn bar(height: f32, peak: f32) -> Bar {
        let mut bar = Bar::default();
        (bar.height, bar.peak) = (height, peak);
        bar
    }

    #[test]
    fn bars_grow_in_eighths_from_the_bottom() {
        let column = |height| (0..3).map(|row| block(height, row, 3)).collect::<Vec<_>>();
        assert_eq!(column(0.0), [None, None, None]);
        assert_eq!(column(1.0 / 24.0), [Some('▁'), None, None]);
        assert_eq!(column(0.5), [Some('█'), Some('▄'), None]);
        assert_eq!(column(1.0), [Some('█'); 3]);
    }

    #[test]
    fn the_screen_shows_bars_and_help() {
        let screen = screen(40, 5, &[bar(1.0, 1.0); 7]);
        assert_eq!(screen.matches('█').count(), 7 * 2 * 4);
        assert!(screen.contains("Test · d delay (31 ms) · q quit"));
    }

    #[test]
    fn peaks_are_marked_above_the_bar() {
        assert_eq!(peak_row(0.05, 10), None);
        assert_eq!(peak_row(0.55, 10), Some(5));
        assert_eq!(peak_row(1.0, 10), Some(9));
        let apart = screen(20, 5, &[bar(0.25, 0.9)]);
        assert_eq!(apart.matches('▁').count(), 2);
        let together = screen(20, 5, &[bar(0.6, 0.6)]);
        assert_eq!(together.matches('▁').count(), 0);
    }

    #[test]
    fn any_size_is_safe() {
        for width in 1..40 {
            for height in 1..6 {
                screen(
                    width,
                    height,
                    &vec![bar(0.4, 0.7); bars_per_side(width) * 2],
                );
                screen(width, height, &[bar(1.0, 1.0); 30]);
            }
        }
    }
}
