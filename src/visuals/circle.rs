use std::f32::consts::{FRAC_PI_2, TAU};

use ratatui::{buffer::Buffer, layout::Rect};

use super::{Scene, Visual, braille::Dots, note_at};

/// Bars around a ring. Low notes are at the bottom, and high ones meet at the top.
#[derive(Default)]
pub struct Circle {
    /// The last beat it knows, and the seconds since then.
    beat: u32,
    since: f32,
}

/// How much of the room the ring takes while nothing plays.
const RING: f32 = 0.42;
/// How much the ring grows on a beat.
const PULSE: f32 = 0.08;
/// Seconds a ripple needs to get from the ring to the edge.
const RIPPLE: f32 = 0.7;

impl Visual for Circle {
    fn name(&self) -> &'static str {
        "Circle"
    }

    fn bars_per_side(&self, area: Rect) -> usize {
        // About four dots of the ring for each bar.
        ((TAU * RING * radius(area) / 4.0 / 2.0) as usize).max(4)
    }

    fn draw(&mut self, scene: &Scene, area: Rect, buffer: &mut Buffer) {
        self.since += scene.passed.as_secs_f32();
        if self.beat != scene.beat.count {
            self.beat = scene.beat.count;
            self.since = 0.0;
        }
        let bars = scene.motion.bars();
        let radius = radius(area);
        let (width, height) = Dots::size(area);
        let at = |angle: f32, distance: f32| {
            (
                width / 2.0 + angle.cos() * distance,
                height / 2.0 + angle.sin() * distance,
            )
        };
        let ring = radius * (RING + PULSE * scene.beat.pulse);
        let room = radius - ring;

        let mut dots = Dots::new(area);
        // Every beat sends out a ripple that fades on its way.
        let way = self.since / RIPPLE;
        if self.beat > 0 && way < 1.0 && !scene.calm {
            let ripple = ring + room * way;
            let steps = (TAU * ripple / 2.0) as usize;
            for step in 0..steps {
                let place = step as f32 / steps as f32;
                let (x, y) = at(-FRAC_PI_2 - TAU * place, ripple);
                let light = 0.8 * (1.0 - way);
                dots.set(x, y, scene.theme.color(note_at(place), light));
            }
        }
        let around = (TAU * ring) as usize;
        for step in 0..around {
            let place = step as f32 / around as f32;
            let (x, y) = at(-FRAC_PI_2 - TAU * place, ring);
            dots.set(x, y, scene.theme.color(note_at(place), 0.5));
        }
        for (i, bar) in bars.iter().enumerate() {
            let place = (i as f32 + 0.5) / bars.len() as f32;
            let note = note_at(place);
            // From the top down the left side, and up again on the right.
            let angle = -FRAC_PI_2 - TAU * place;
            let color = scene.color(note, 0.55 + 0.45 * bar.height);
            // Two lines side by side, one dot apart where they leave the ring.
            for angle in [angle, angle + 1.0 / ring.max(1.0)] {
                dots.line(at(angle, ring), at(angle, ring + bar.height * room), color);
            }
            if bar.peak > bar.height + 0.03 {
                let (x, y) = at(angle, ring + bar.peak * room);
                dots.set(x, y, scene.theme.color(note, 1.0));
            }
        }
        dots.paint(buffer);
    }
}

/// The biggest circle that fits, in dots.
fn radius(area: Rect) -> f32 {
    let (width, height) = Dots::size(area);
    width.min(height) / 2.0
}

#[cfg(test)]
mod tests {
    use super::{super::testing::*, *};

    #[test]
    fn low_notes_reach_down() {
        let mut stage = Stage::new(60, 20);
        let mut buffer = Buffer::default();
        for _ in 0..60 {
            buffer = stage.frame(&mut Circle::default(), |note| {
                if note < 0.3 { -10.0 } else { -80.0 }
            });
        }
        let row = |y| (0..60).filter(|x| buffer[(*x, y)].symbol() != " ").count();
        assert!(row(18) > 0);
        assert_eq!(row(1), 0);
        // The inside of the ring stays empty.
        assert_eq!(buffer[(30, 10)].symbol(), " ");
    }
}
