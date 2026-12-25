use ratatui::{buffer::Buffer, layout::Rect};

use super::{Scene, Visual, braille::Dots, note_at};

/// Sparks that are thrown up from the ground by the music.
pub struct Particles {
    sparks: Vec<Spark>,
    /// The bars in the last frame.
    heights: Vec<f32>,
    /// The last beat it knows.
    beat: u32,
    random: Random,
}

/// Places go from 0 to 1, across and up. Speeds are per second.
struct Spark {
    x: f32,
    y: f32,
    speed_x: f32,
    speed_y: f32,
    note: f32,
}

const GRAVITY: f32 = 1.6;
/// More than this can't be told apart anyway.
const MOST: usize = 1500;
/// Sparks in the fountain that every beat sets off.
const FOUNTAIN: usize = 90;

impl Default for Particles {
    fn default() -> Self {
        Self {
            sparks: Vec::new(),
            heights: Vec::new(),
            beat: 0,
            random: Random(1),
        }
    }
}

impl Particles {
    /// Throws a spark that will get about as high as `height`.
    fn throw(&mut self, place: f32, height: f32) {
        if self.sparks.len() >= MOST {
            return;
        }
        let height = height * (0.5 + 0.5 * self.random.next());
        self.sparks.push(Spark {
            x: place,
            y: 0.0,
            speed_x: (self.random.next() - 0.5) * 0.12,
            speed_y: (2.0 * GRAVITY * height).sqrt(),
            note: note_at(place),
        });
    }

    /// Whether something that happens `times` a second on average happens now.
    fn happens(&mut self, times: f32, passed: f32) -> bool {
        self.random.next() < times * passed
    }
}

impl Visual for Particles {
    fn name(&self) -> &'static str {
        "Particles"
    }

    fn bars_per_side(&self, area: Rect) -> usize {
        usize::from(area.width / 4).clamp(4, 40)
    }

    fn draw(&mut self, scene: &Scene, area: Rect, buffer: &mut Buffer) {
        // After a long break, such as a suspended computer, don't leap.
        let mut passed = scene.passed.as_secs_f32().min(0.1);
        if scene.calm {
            passed *= 0.4;
        }
        for spark in &mut self.sparks {
            spark.x += spark.speed_x * passed;
            spark.y += spark.speed_y * passed;
            spark.speed_y -= GRAVITY * passed;
        }
        self.sparks.retain(|spark| spark.y >= 0.0);

        let bars = scene.motion.bars();
        self.heights.resize(bars.len(), 1.0);
        for (i, bar) in bars.iter().enumerate() {
            let jump = bar.height - std::mem::replace(&mut self.heights[i], bar.height);
            let sparks = (jump * 12.0 + self.random.next()).max(0.0) as usize;
            for _ in 0..if jump > 0.02 { sparks } else { 0 } {
                let place = (i as f32 + self.random.next()) / bars.len() as f32;
                self.throw(place, bar.height);
            }
            // Long notes keep glowing.
            if bar.height > 0.1 && self.happens(4.0 * bar.height, passed) {
                let place = (i as f32 + self.random.next()) / bars.len() as f32;
                self.throw(place, bar.height * 0.6);
            }
        }

        if self.beat != scene.beat.count {
            self.beat = scene.beat.count;
            for _ in 0..if scene.calm { 0 } else { FOUNTAIN } {
                let away = self.random.next() - 0.5;
                self.throw(0.5 + 0.06 * away, 0.95);
                if let Some(spark) = self.sparks.last_mut() {
                    spark.speed_x = 0.5 * away;
                    spark.note = 2.0 * away.abs();
                }
            }
        }

        let (width, height) = Dots::size(area);
        let mut dots = Dots::new(area);
        for spark in &self.sparks {
            let to_dots = |x: f32, y: f32| (x * width, (1.0 - y) * height - 1.0);
            // A short tail shows where the spark came from.
            let tail = to_dots(
                spark.x - spark.speed_x * 0.03,
                spark.y - spark.speed_y * 0.03,
            );
            // Sparks cool down as they fall.
            let light = (0.75 + 0.35 * spark.speed_y).clamp(0.25, 1.0);
            let color = scene.color(spark.note, light);
            dots.line(tail, to_dots(spark.x, spark.y), color);
        }
        dots.paint(buffer);
    }
}

/// Good enough randomness for sparks (a "linear congruential generator").
struct Random(u32);

impl Random {
    /// A number from 0 up to 1.
    fn next(&mut self) -> f32 {
        self.0 = self.0.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
        // The upper bits are the most random ones.
        (self.0 >> 8) as f32 / (1 << 24) as f32
    }
}

#[cfg(test)]
mod tests {
    use super::{super::testing::*, *};

    #[test]
    fn a_hit_throws_sparks_that_fall_back() {
        let mut particles = Particles::default();
        let mut stage = Stage::new(60, 20);
        for _ in 0..200 {
            stage.frame(&mut particles, |_| -120.0);
        }
        stage.frame(&mut particles, |_| -10.0);
        stage.frame(&mut particles, |_| -10.0);
        let thrown = particles.sparks.len();
        assert!(thrown > 50, "{thrown}");
        assert!(particles.sparks.iter().all(|spark| spark.speed_y > 0.0));
        for _ in 0..180 {
            stage.frame(&mut particles, |_| -120.0);
        }
        assert!(particles.sparks.len() < thrown / 5);
    }

    #[test]
    fn sparks_stay_on_the_screen_and_have_a_limit() {
        let mut particles = Particles::default();
        for i in 0..5_000 {
            particles.throw(0.5, 1.0);
            assert!(particles.sparks.len() <= MOST);
            if i < MOST {
                // This is how high it will get.
                let speed = particles.sparks[i].speed_y;
                assert!(speed * speed / 2.0 / GRAVITY <= 1.001);
            }
        }
    }

    #[test]
    fn random_numbers_are_spread_out() {
        let mut random = Random(1);
        let numbers: Vec<f32> = (0..10_000).map(|_| random.next()).collect();
        assert!(numbers.iter().all(|n| (0.0..1.0).contains(n)));
        let average = numbers.iter().sum::<f32>() / 10_000.0;
        assert!((average - 0.5).abs() < 0.02);
    }
}
