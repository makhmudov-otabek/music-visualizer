//! Reads a cover picture and finds its colors.

use std::{
    collections::BTreeMap, ffi::OsString, fs::File, io::BufReader, os::unix::ffi::OsStringExt,
    path::PathBuf, sync::Arc,
};

use image::{DynamicImage, ImageReader, Limits, RgbaImage, codecs::jpeg::JpegEncoder};

use crate::{
    color::{Lab, Rgb},
    song::Cover,
};

/// Bigger files are no covers.
const MOST_BYTES: u64 = 30_000_000;
const MOST_PIXELS: u32 = 8_000;

/// The cover at this address. Only files on this computer are read, nothing is loaded
/// from the internet.
pub fn read(address: &str) -> Option<Arc<Cover>> {
    let file = File::open(path(address)?).ok()?;
    let about = file.metadata().ok()?;
    if !about.is_file() || about.len() > MOST_BYTES {
        return None;
    }
    let mut reader = ImageReader::new(BufReader::new(file))
        .with_guessed_format()
        .ok()?;
    let mut limits = Limits::default();
    limits.max_image_width = Some(MOST_PIXELS);
    limits.max_image_height = Some(MOST_PIXELS);
    limits.max_alloc = Some(300_000_000);
    reader.limits(limits);
    let whole = reader.decode().ok()?;
    let small = whole.thumbnail(64, 64).to_rgba8();
    let seen = small.pixels().filter(|pixel| pixel.0[3] > 127);
    let colors = pick(seen.map(|pixel| [pixel.0[0], pixel.0[1], pixel.0[2]]))?;
    let square = square(&whole);
    let mut file = Vec::new();
    let rgb = DynamicImage::from(square.clone()).into_rgb8();
    JpegEncoder::new_with_quality(&mut file, 85)
        .encode_image(&rgb)
        .ok()?;
    Some(Arc::new(Cover {
        colors,
        #[cfg(feature = "window")]
        picture: square.into_raw(),
        file: file.into(),
    }))
}

/// The middle of the picture. Where it can be seen through, it gets black.
fn square(whole: &DynamicImage) -> RgbaImage {
    let filter = image::imageops::FilterType::Triangle;
    let mut square = whole
        .resize_to_fill(Cover::SIDE, Cover::SIDE, filter)
        .to_rgba8();
    for pixel in square.pixels_mut() {
        let [r, g, b, opaque] = pixel.0;
        let on_black = |part: u8| (u16::from(part) * u16::from(opaque) / 255) as u8;
        pixel.0 = [on_black(r), on_black(g), on_black(b), 255];
    }
    square
}

/// The path in an address such as `file:///home/me/My%20Music/cover.png`.
fn path(address: &str) -> Option<PathBuf> {
    let rest = address.strip_prefix("file://")?;
    // The name of the computer may stand before the path.
    let mut bytes = rest[rest.find('/')?..].bytes();
    let mut path = Vec::new();
    while let Some(byte) = bytes.next() {
        path.push(if byte == b'%' {
            let digits = [bytes.next()?, bytes.next()?];
            u8::from_str_radix(str::from_utf8(&digits).ok()?, 16).ok()?
        } else {
            byte
        });
    }
    Some(OsString::from_vec(path).into())
}

/// Picks colors that cover much of the picture, are strong and differ from each other.
fn pick(pixels: impl Iterator<Item = Rgb>) -> Option<[Rgb; 3]> {
    // Similar pixels are put together.
    let mut groups: BTreeMap<[i32; 3], Vec<Lab>> = BTreeMap::new();
    for pixel in pixels {
        let color = Lab::from_rgb(pixel);
        let steps = [color.light / 0.15, color.hue[0] / 0.05, color.hue[1] / 0.05];
        let group = steps.map(|step| step.round() as i32);
        groups.entry(group).or_default().push(color);
    }
    let groups: Vec<(Lab, f32)> = groups
        .into_values()
        .map(|group| {
            let average =
                |part: fn(&Lab) -> f32| group.iter().map(part).sum::<f32>() / group.len() as f32;
            let color = Lab {
                light: average(|color| color.light),
                hue: [average(|color| color.hue[0]), average(|color| color.hue[1])],
            };
            // Black edges and white paper are rarely what a cover is remembered for.
            let worth = (group.len() as f32).sqrt() * (0.01 + color.strength());
            (color, worth)
        })
        .collect();

    let mut picked: Vec<Lab> = Vec::new();
    while picked.len() < 3 {
        let worth = |(color, worth): &(Lab, f32)| {
            let nearest = picked.iter().map(|other| difference(*color, *other));
            worth * (nearest.fold(f32::MAX, f32::min) / 0.2).min(1.0)
        };
        let best = groups.iter().max_by(|a, b| worth(a).total_cmp(&worth(b)))?;
        picked.push(best.0);
    }
    picked.sort_by(|a, b| a.light.total_cmp(&b.light));
    Some([0, 1, 2].map(|i| picked[i].to_rgb()))
}

/// Lightness counts less than hue.
fn difference(a: Lab, b: Lab) -> f32 {
    let light = (a.light - b.light) * 0.4;
    let hue = (a.hue[0] - b.hue[0]).hypot(a.hue[1] - b.hue[1]);
    light.hypot(hue)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reads_the_path_in_an_address() {
        let is = |address, wanted: &str| assert_eq!(path(address), Some(wanted.into()));
        is("file:///tmp/a.png", "/tmp/a.png");
        is(
            "file:///My%20Music/O%E2%80%98zbek.jpg",
            "/My Music/O‘zbek.jpg",
        );
        is("file://localhost/tmp/a.png", "/tmp/a.png");
        for wrong in ["https://a.b/c.png", "file://", "file:///a%2", "file:///%zz"] {
            assert_eq!(path(wrong), None);
        }
    }

    #[test]
    fn picks_the_strong_colors_and_not_the_black_edges() {
        let (blue, red, yellow) = ([40, 80, 220], [210, 40, 40], [240, 200, 60]);
        let picture = [([0, 0, 0], 3000), (blue, 500), (red, 300), (yellow, 200)];
        let pixels = picture
            .iter()
            .flat_map(|(color, count)| std::iter::repeat_n(*color, *count));
        let colors = pick(pixels).unwrap();
        for (color, wanted) in colors.into_iter().zip([blue, red, yellow]) {
            let off = difference(Lab::from_rgb(color), Lab::from_rgb(wanted));
            assert!(off < 0.02, "{colors:?}");
        }
    }

    #[test]
    fn every_picture_has_colors_but_no_picture_has_none() {
        assert_eq!(pick([[9, 9, 9]; 5].into_iter()).map(|c| c.len()), Some(3));
        assert_eq!(pick(std::iter::empty()), None);
    }

    #[test]
    fn reads_picture_files_and_nothing_else() {
        let folder = std::env::temp_dir().join(format!("mv cover {}", std::process::id()));
        std::fs::create_dir_all(&folder).unwrap();
        let address = |name: &str| {
            let path = folder.join(name).display().to_string();
            format!("file://{}", path.replace(' ', "%20"))
        };
        let picture = image::RgbImage::from_fn(300, 300, |x, _| match x / 100 {
            0 => image::Rgb([200, 30, 30]),
            1 => image::Rgb([30, 160, 60]),
            _ => image::Rgb([40, 60, 210]),
        });
        picture.save(folder.join("a.png")).unwrap();
        // The name may say something else than what is in it.
        picture
            .save_with_format(folder.join("b.png"), image::ImageFormat::Jpeg)
            .unwrap();
        std::fs::write(folder.join("c.png"), "not a picture").unwrap();
        for name in ["a.png", "b.png"] {
            let cover = read(&address(name)).unwrap();
            let colors = cover.colors;
            #[cfg(feature = "window")]
            assert_eq!(cover.picture.len() as u32, 4 * Cover::SIDE * Cover::SIDE);
            let file = image::load_from_memory(&cover.file).unwrap();
            assert_eq!(file.width(), Cover::SIDE);
            assert!(cover.file.len() < 100_000);
            for wanted in 0..3 {
                let strongest = |color: &Rgb| (0..3).max_by_key(|i| color[*i]) == Some(wanted);
                assert!(colors.iter().any(strongest), "{name}: {colors:?}");
            }
        }
        for name in ["c.png", "d.png", ""] {
            assert_eq!(read(&address(name)), None);
        }
        std::fs::remove_dir_all(folder).unwrap();
    }
}
