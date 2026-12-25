use ratatui::{
    Frame,
    buffer::Buffer,
    layout::{Constraint, Layout, Rect},
    style::{Color, Stylize},
    text::Line,
};

const BAR_WIDTH: u16 = 2;
const GAP: u16 = 1;
/// Colors of the lowest and the highest frequencies.
const LOW: (u8, u8, u8) = (70, 130, 255);
const HIGH: (u8, u8, u8) = (255, 90, 170);

pub fn bar_count(width: u16) -> usize {
    usize::from((width + GAP) / (BAR_WIDTH + GAP))
}

pub fn draw(frame: &mut Frame, heights: &[f32], source: &str) {
    let [bars_area, help_area] =
        Layout::vertical([Constraint::Fill(1), Constraint::Length(1)]).areas(frame.area());
    draw_bars(frame.buffer_mut(), bars_area, heights);
    frame.render_widget(
        Line::from(format!("{source} · q quit")).centered().dim(),
        help_area,
    );
}

fn draw_bars(buffer: &mut Buffer, area: Rect, heights: &[f32]) {
    let used = (heights.len() as u16 * (BAR_WIDTH + GAP)).saturating_sub(GAP);
    let left = area.x + area.width.saturating_sub(used) / 2;
    for (i, height) in heights.iter().enumerate() {
        let position = i as f32 / (heights.len() - 1).max(1) as f32;
        let x = left + i as u16 * (BAR_WIDTH + GAP);
        for row in 0..area.height {
            let Some(block) = block(*height, row, area.height) else {
                break;
            };
            // Brighter toward the top.
            let light = 0.45 + 0.55 * f32::from(row + 1) / f32::from(area.height);
            let y = area.bottom() - 1 - row;
            for x in (x..x + BAR_WIDTH).filter(|x| *x < area.right()) {
                buffer[(x, y)]
                    .set_char(block)
                    .set_fg(color(position, light));
            }
        }
    }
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

    fn screen(width: u16, height: u16, heights: &[f32]) -> String {
        let mut terminal = Terminal::new(TestBackend::new(width, height)).unwrap();
        terminal.draw(|frame| draw(frame, heights, "Test")).unwrap();
        terminal.backend().to_string()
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
        let screen = screen(20, 5, &[1.0; 7]);
        assert_eq!(screen.matches('█').count(), 7 * 2 * 4);
        assert!(screen.contains("Test · q quit"));
    }

    #[test]
    fn any_size_is_safe() {
        for width in 1..40 {
            for height in 1..6 {
                screen(width, height, &vec![0.7; bar_count(width)]);
                screen(width, height, &[1.0; 30]);
            }
        }
    }
}
