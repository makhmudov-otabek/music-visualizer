//! The colors that everything is drawn with.

use std::path::PathBuf;

use ratatui::style::Color;

use crate::color::{Lab, Rgb};

#[derive(Clone, Debug, PartialEq)]
pub struct Theme {
    pub name: &'static str,
    /// Colors of low, middle and high notes.
    notes: [Rgb; 3],
    /// What faint things fade into.
    background: Rgb,
}

impl Theme {
    /// The colors of a cover, changed as much as needed to stand out from this theme's
    /// background. Without a cover, the theme keeps its own colors.
    pub fn with_cover(&self, cover: Option<[Rgb; 3]>) -> Self {
        let theme = Self {
            name: COVER,
            ..self.clone()
        };
        let Some(cover) = cover else {
            return theme;
        };
        let mut colors = cover.map(Lab::from_rgb);
        // High notes stand out the most.
        let light = if Lab::from_rgb(self.background).light < 0.6 {
            colors.sort_by(|a, b| a.light.total_cmp(&b.light));
            [(0.58, 0.72), (0.66, 0.82), (0.74, 0.9)]
        } else {
            colors.sort_by(|a, b| b.light.total_cmp(&a.light));
            [(0.45, 0.6), (0.38, 0.52), (0.3, 0.45)]
        };
        for (color, (least, most)) in colors.iter_mut().zip(light) {
            *color = color.with_light(color.light.clamp(least, most));
        }
        Self {
            notes: colors.map(Lab::to_rgb),
            ..theme
        }
    }

    /// Something between this theme and another one. `part` goes from 0 to 1.
    pub fn toward(&self, other: &Self, part: f32) -> Self {
        Self {
            name: other.name,
            notes: std::array::from_fn(|i| mix(self.notes[i], other.notes[i], part)),
            background: mix(self.background, other.background, part),
        }
    }

    /// The color of a note from 0, the lowest, to 1. `light` goes from 0, invisible,
    /// to 1.
    pub fn color(&self, note: f32, light: f32) -> Color {
        let note = note.clamp(0.0, 1.0) * 2.0;
        let [low, middle, high] = self.notes;
        let color = if note < 1.0 {
            mix(low, middle, note)
        } else {
            mix(middle, high, note - 1.0)
        };
        let [r, g, b] = mix(self.background, color, light.clamp(0.0, 1.0));
        Color::Rgb(r, g, b)
    }

    /// The colors of low, middle and high notes and of the background.
    pub fn colors(&self) -> [Rgb; 4] {
        let [low, middle, high] = self.notes;
        [low, middle, high, self.background]
    }

    /// The colors of low, middle and high notes and of the background, as light. A
    /// graphics card adds light up, which doesn't work with ordinary color values.
    #[cfg(feature = "window")]
    pub fn as_light(&self) -> [[f32; 4]; 4] {
        self.colors().map(|color| {
            let [r, g, b] = color.map(|part| (f32::from(part) / 255.0).powf(2.2));
            [r, g, b, 1.0]
        })
    }
}

fn mix(from: Rgb, to: Rgb, part: f32) -> Rgb {
    std::array::from_fn(|i| {
        let (from, to) = (f32::from(from[i]), f32::from(to[i]));
        (from + (to - from) * part).round() as u8
    })
}

/// The theme with the colors of the current cover. The player makes it.
pub const COVER: &str = "Cover";

/// The names of all themes. `all` leaves out the first one, and maybe the second.
pub const NAMES: [&str; 5] = [COVER, "Omarchy", "Neon", "Fire", "Ocean"];

/// The themes to choose from. On Omarchy, the colors of the desktop come first.
pub fn all() -> Vec<Theme> {
    let built_in = |name, notes| Theme {
        name,
        notes,
        background: [0; 3],
    };
    let mut themes = vec![
        built_in("Neon", [[70, 130, 255], [163, 110, 213], [255, 90, 170]]),
        built_in("Fire", [[215, 40, 25], [255, 125, 20], [255, 220, 110]]),
        built_in("Ocean", [[35, 95, 215], [0, 180, 205], [150, 255, 210]]),
    ];
    if let Some(theme) = omarchy() {
        themes.insert(0, theme);
    }
    themes
}

/// All built-in themes and a bright one, the same on every computer.
#[cfg(test)]
pub fn for_tests() -> Vec<Theme> {
    let mut themes: Vec<Theme> = all().into_iter().filter(|t| t.name != "Omarchy").collect();
    themes.push(Theme {
        name: "Bright",
        notes: [[30, 90, 230], [130, 50, 180], [200, 30, 40]],
        background: [255; 3],
    });
    // The biggest differences that a cover can have.
    for (name, background) in [("Gray cover", 0), ("Gray cover on white", 3)] {
        let gray = themes[background].with_cover(Some([[0; 3], [128; 3], [255; 3]]));
        themes.push(Theme { name, ..gray });
    }
    themes
}

/// The colors of the current Omarchy theme.
fn omarchy() -> Option<Theme> {
    let file = PathBuf::from(std::env::var_os("HOME")?)
        .join(".local/state/omarchy/current/theme/colors.toml");
    parse_omarchy(&std::fs::read_to_string(file).ok()?)
}

fn parse_omarchy(text: &str) -> Option<Theme> {
    let color = |wanted: &str| {
        text.lines().find_map(|line| {
            let (name, value) = line.split_once('=')?;
            (name.trim() == wanted).then(|| parse_color(value))?
        })
    };
    Some(Theme {
        name: "Omarchy",
        notes: [color("blue")?, color("magenta")?, color("red")?],
        background: color("background")?,
    })
}

/// Reads a color such as `"#7daea3"`.
fn parse_color(text: &str) -> Option<Rgb> {
    let digits = text.trim().trim_matches('"').strip_prefix('#')?;
    if digits.len() != 6 {
        return None;
    }
    let [_, r, g, b] = u32::from_str_radix(digits, 16).ok()?.to_be_bytes();
    Some([r, g, b])
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn colors_go_from_low_to_high_notes_and_fade_into_the_background() {
        let theme = Theme {
            name: "Test",
            notes: [[200, 0, 0], [0, 200, 0], [0, 0, 200]],
            background: [100; 3],
        };
        assert_eq!(theme.color(0.0, 1.0), Color::Rgb(200, 0, 0));
        assert_eq!(theme.color(0.25, 1.0), Color::Rgb(100, 100, 0));
        assert_eq!(theme.color(0.5, 1.0), Color::Rgb(0, 200, 0));
        assert_eq!(theme.color(7.0, 7.0), Color::Rgb(0, 0, 200));
        assert_eq!(theme.color(1.0, 0.0), Color::Rgb(100, 100, 100));
    }

    #[test]
    fn the_names_are_right() {
        let names: Vec<&str> = all().iter().map(|theme| theme.name).collect();
        assert!(NAMES.ends_with(&names) && names.len() >= 3);
    }

    #[test]
    fn cover_colors_stand_out_from_the_background() {
        for background in [[0; 3], [40; 3], [255; 3]] {
            let theme = Theme {
                name: "Test",
                notes: [[1, 2, 3]; 3],
                background,
            };
            assert_eq!(theme.with_cover(None).notes, theme.notes);
            let behind = Lab::from_rgb(background).light;
            for cover in [
                [[0; 3]; 3],
                [[255; 3]; 3],
                [[9, 0, 0], [90, 60, 0], [255, 250, 0]],
            ] {
                let notes = theme.with_cover(Some(cover)).notes;
                let contrast = notes.map(|note| (Lab::from_rgb(note).light - behind).abs());
                assert!(contrast[0] > 0.3 && contrast.is_sorted(), "{notes:?}");
            }
        }
    }

    #[test]
    fn reads_an_omarchy_theme() {
        let text = "mode = \"dark\"\n\nbackground = \"#282828\"\ndark_background = \"#1e1e1e\"\n\
            red = \"#ea6962\"\nblue = \"#7daea3\"\nbright_blue = \"#ffffff\"\nmagenta = \"#d3869b\"\n";
        let theme = parse_omarchy(text).unwrap();
        assert_eq!(theme.background, [0x28; 3]);
        assert_eq!(theme.notes[0], [0x7d, 0xae, 0xa3]);
        assert_eq!(theme.notes[2], [0xea, 0x69, 0x62]);
    }

    #[test]
    fn a_broken_omarchy_theme_is_left_out() {
        assert_eq!(parse_omarchy(""), None);
        for wrong in ["7daea3", "\"#7da\"", "\"#7daeaz\"", "\"#ääb\"", "red"] {
            assert_eq!(parse_color(wrong), None);
        }
    }
}
