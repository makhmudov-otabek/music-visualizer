//! A drawing area with eight small dots in every character, two across and four down.

use ratatui::{buffer::Buffer, layout::Rect, style::Color};

pub struct Dots {
    area: Rect,
    /// For each character: which dots are on, and their color.
    cells: Vec<(u8, Color)>,
}

impl Dots {
    pub fn new(area: Rect) -> Self {
        Self {
            area,
            cells: vec![(0, Color::Reset); usize::from(area.width) * usize::from(area.height)],
        }
    }

    /// The size in dots. Dots are about as wide as they are tall.
    pub fn size(area: Rect) -> (f32, f32) {
        (f32::from(area.width) * 2.0, f32::from(area.height) * 4.0)
    }

    /// Turns a dot on. Dots outside the area are left out. A character has only one
    /// color, so the last dot decides.
    pub fn set(&mut self, x: f32, y: f32, color: Color) {
        /// The bits of Unicode's braille characters, by row and column.
        const BITS: [[u8; 2]; 4] = [[0x01, 0x08], [0x02, 0x10], [0x04, 0x20], [0x40, 0x80]];
        let (width, height) = Self::size(self.area);
        if !(0.0..width).contains(&x) || !(0.0..height).contains(&y) {
            return;
        }
        let (x, y) = (x as usize, y as usize);
        let cell = &mut self.cells[y / 4 * usize::from(self.area.width) + x / 2];
        cell.0 |= BITS[y % 4][x % 2];
        cell.1 = color;
    }

    pub fn line(&mut self, from: (f32, f32), to: (f32, f32), color: Color) {
        let (dx, dy) = (to.0 - from.0, to.1 - from.1);
        let steps = dx.abs().max(dy.abs()).ceil().max(1.0);
        for step in 0..=steps as usize {
            let part = step as f32 / steps;
            self.set(from.0 + dx * part, from.1 + dy * part, color);
        }
    }

    pub fn paint(&self, buffer: &mut Buffer) {
        for (position, (bits, color)) in self.area.positions().zip(&self.cells) {
            if *bits != 0 {
                let symbol = char::from_u32(0x2800 + u32::from(*bits)).unwrap_or(' ');
                buffer[position].set_char(symbol).set_fg(*color);
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn dots_become_braille_characters() {
        let area = Rect::new(3, 1, 2, 1);
        let mut dots = Dots::new(area);
        dots.line((0.0, 0.0), (0.0, 3.0), Color::Red);
        dots.set(3.0, 3.0, Color::Blue);
        for outside in [(-0.5, 0.0), (4.0, 0.0), (0.0, 4.0), (f32::NAN, 0.0)] {
            dots.set(outside.0, outside.1, Color::Red);
        }
        let mut buffer = Buffer::empty(Rect::new(0, 0, 6, 3));
        dots.paint(&mut buffer);
        assert_eq!(buffer[(3, 1)].symbol(), "⡇");
        assert_eq!(buffer[(4, 1)].symbol(), "⢀");
        assert_eq!(buffer[(4, 1)].fg, Color::Blue);
        assert_eq!(super::super::testing::filled(&buffer), 2);
    }
}
