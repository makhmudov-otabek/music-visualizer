//! Writes the title and the artist of a song into a small picture.

use std::sync::{
    Arc,
    mpsc::{Receiver, Sender},
};

/// What to write.
#[derive(Clone, Debug, PartialEq)]
pub struct Order {
    pub title: String,
    pub artist: String,
    /// The most pixels it may be wide, and the height of its letters.
    pub width: u32,
    pub height: u32,
}

#[cfg_attr(not(target_os = "linux"), allow(dead_code))]
pub struct Caption {
    pub size: [u32; 2],
    /// Red, green, blue and opaque values.
    pub pixels: Vec<u8>,
}

/// Works on a thread of its own, because finding all fonts takes a while.
#[cfg_attr(not(target_os = "linux"), allow(dead_code))]
pub struct Writer {
    pub orders: Sender<Order>,
    pub done: Receiver<(Order, Arc<Caption>)>,
}

impl Writer {
    /// Only Linux knows the song so far, so there is nothing to write elsewhere.
    #[cfg(not(target_os = "linux"))]
    pub fn start() -> Option<Self> {
        None
    }

    #[cfg(target_os = "linux")]
    pub fn start() -> Option<Self> {
        let (orders, waiting) = std::sync::mpsc::channel::<Order>();
        let (sender, done) = std::sync::mpsc::channel();
        std::thread::spawn(move || {
            let mut pen = None;
            while let Ok(mut order) = waiting.recv() {
                // Only the last one counts, for example while a window is resized.
                while let Ok(newer) = waiting.try_recv() {
                    order = newer;
                }
                let pen = pen.get_or_insert_with(pen::Pen::new);
                let caption = Arc::new(pen.write(&order));
                if sender.send((order, caption)).is_err() {
                    return;
                }
            }
        });
        Some(Self { orders, done })
    }
}

#[cfg(target_os = "linux")]
mod pen {
    use cosmic_text::{
        Attrs, Buffer, Color, Ellipsize, EllipsizeHeightLimit, Family, FontSystem, Metrics,
        Shaping, SwashCache, Weight, Wrap,
    };

    use super::{Caption, Order};

    pub struct Pen {
        fonts: FontSystem,
        letters: SwashCache,
    }

    impl Pen {
        pub fn new() -> Self {
            Self {
                fonts: FontSystem::new(),
                letters: SwashCache::new(),
            }
        }

        /// The title, with the smaller artist below it.
        pub fn write(&mut self, order: &Order) -> Caption {
            let height = order.height.max(1) as f32;
            let title = self.line(&order.title, height, Weight::BOLD, order.width);
            let artist = self.line(&order.artist, height * 0.75, Weight::NORMAL, order.width);
            let width = title.size[0].max(artist.size[0]);
            let mut pixels = Vec::new();
            for line in [&title, &artist] {
                let left = (width - line.size[0]) as usize / 2;
                for row in line.pixels.chunks(4 * line.size[0] as usize) {
                    let start = pixels.len();
                    pixels.resize(start + 4 * width as usize, 0);
                    pixels[start + 4 * left..][..row.len()].copy_from_slice(row);
                }
            }
            Caption {
                size: [width, title.size[1] + artist.size[1]],
                pixels,
            }
        }

        fn line(&mut self, text: &str, height: f32, weight: Weight, most: u32) -> Caption {
            let line_height = (height * 1.35).ceil();
            let mut buffer = Buffer::new(&mut self.fonts, Metrics::new(height, line_height));
            buffer.set_size(Some(most as f32), Some(line_height));
            buffer.set_wrap(Wrap::None);
            buffer.set_ellipsize(Ellipsize::End(EllipsizeHeightLimit::Lines(1)));
            let look = Attrs::new().family(Family::SansSerif).weight(weight);
            buffer.set_text(text, &look, Shaping::Advanced, None);
            buffer.shape_until_scroll(&mut self.fonts, false);
            let width = buffer
                .layout_runs()
                .map(|run| run.line_w)
                .fold(0.0, f32::max);
            // Some letters reach a little over their place.
            let width = (width.ceil() as u32 + 2).min(most.max(1));
            let size = [width, line_height as u32];

            let mut pixels = vec![0; 4 * (size[0] * size[1]) as usize];
            let white = Color::rgb(255, 255, 255);
            buffer.draw(
                &mut self.fonts,
                &mut self.letters,
                white,
                |x, y, w, h, color| {
                    for (x, y) in
                        (0..h as i32).flat_map(|j| (0..w as i32).map(move |i| (x + i, y + j)))
                    {
                        if x < 0 || y < 0 || x >= size[0] as i32 || y >= size[1] as i32 {
                            continue;
                        }
                        let at = 4 * (y as usize * size[0] as usize + x as usize);
                        // Where letters touch, the stronger one stays.
                        if color.a() > pixels[at + 3] {
                            pixels[at..at + 4].copy_from_slice(&color.as_rgba());
                        }
                    }
                },
            );
            Caption { size, pixels }
        }
    }

    #[cfg(test)]
    mod tests {
        use super::*;

        #[test]
        fn writes_songs_of_any_length() {
            let mut pen = Pen::new();
            // Some computers for tests have no fonts.
            let has_fonts = !pen.fonts.db().is_empty();
            for (title, artist, width, height) in [
                ("Yor-yor", "Yulduz", 400, 20),
                ("Oʻzbek 残酷な天使 🎵", "", 400, 20),
                (&"long ".repeat(40), "Ona", 300, 20),
                ("a", "b", 1, 1),
                ("", "", 0, 0),
            ] {
                let order = Order {
                    title: title.into(),
                    artist: artist.into(),
                    width,
                    height,
                };
                let caption = pen.write(&order);
                let [wide, high] = caption.size;
                assert!(wide >= 1 && high >= 1 && wide <= width.max(1), "{order:?}");
                assert_eq!(caption.pixels.len() as u32, 4 * wide * high);
                let ink = caption.pixels.chunks(4).filter(|p| p[3] > 100).count();
                assert!(!has_fonts || height < 20 || ink > 50, "{order:?}: {ink}");
            }
        }
    }
}
