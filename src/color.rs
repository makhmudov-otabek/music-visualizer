//! Colors the way eyes see them, as Oklab: how light a color is, and two numbers for
//! its hue. Equal steps in these numbers look like equal steps.

pub type Rgb = [u8; 3];

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Lab {
    /// From 0, black, to 1, white.
    pub light: f32,
    /// From green to red, and from blue to yellow. Both are 0 for gray.
    pub hue: [f32; 2],
}

impl Lab {
    /// 0 for gray, about 0.3 for the strongest colors.
    #[cfg_attr(not(target_os = "linux"), allow(dead_code))]
    pub fn strength(self) -> f32 {
        self.hue[0].hypot(self.hue[1])
    }

    /// The same color in more or less light. A dark green doesn't become gray in the light.
    pub fn with_light(self, light: f32) -> Self {
        // Nearly black has a hue only by accident.
        let more = (light / self.light.max(0.01)).min(2.5);
        Self {
            light,
            hue: self.hue.map(|part| part * more),
        }
    }

    // The numbers here and below are from https://bottosson.github.io/posts/oklab.
    pub fn from_rgb(color: Rgb) -> Self {
        let [r, g, b] = color.map(|part| {
            let part = f32::from(part) / 255.0;
            if part <= 0.04045 {
                part / 12.92
            } else {
                ((part + 0.055) / 1.055).powf(2.4)
            }
        });
        let l = (0.41222146 * r + 0.53633255 * g + 0.051445995 * b).cbrt();
        let m = (0.2119035 * r + 0.6806995 * g + 0.10739696 * b).cbrt();
        let s = (0.08830246 * r + 0.28171885 * g + 0.6299787 * b).cbrt();
        Self {
            light: 0.21045426 * l + 0.7936178 * m - 0.004072047 * s,
            hue: [
                1.9779985 * l - 2.4285922 * m + 0.4505937 * s,
                0.025904037 * l + 0.78277177 * m - 0.80867577 * s,
            ],
        }
    }

    /// Screens can't show every color. Then it is made paler, not lighter or darker.
    pub fn to_rgb(mut self) -> Rgb {
        for _ in 0..40 {
            if self
                .parts()
                .iter()
                .all(|part| (-0.001..=1.001).contains(part))
            {
                break;
            }
            self.hue = self.hue.map(|part| part * 0.92);
        }
        self.parts().map(|part| {
            let part = part.clamp(0.0, 1.0);
            let part = if part <= 0.0031308 {
                part * 12.92
            } else {
                1.055 * part.powf(1.0 / 2.4) - 0.055
            };
            (part * 255.0).round() as u8
        })
    }

    /// Red, green and blue as amounts of light. Colors no screen can show are outside
    /// of 0 to 1.
    fn parts(self) -> [f32; 3] {
        let (light, [a, b]) = (self.light, self.hue);
        let l = (light + 0.39633778 * a + 0.21580376 * b).powi(3);
        let m = (light - 0.105561346 * a - 0.06385417 * b).powi(3);
        let s = (light - 0.08948418 * a - 1.2914855 * b).powi(3);
        [
            4.0767417 * l - 3.3077116 * m + 0.23096994 * s,
            -1.268438 * l + 2.6097574 * m - 0.34131938 * s,
            -0.0041960863 * l - 0.7034186 * m + 1.7076147 * s,
        ]
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn colors_survive_the_way_there_and_back() {
        for color in [
            [0; 3],
            [255; 3],
            [255, 0, 0],
            [0, 0, 255],
            [12, 200, 99],
            [70, 130, 255],
        ] {
            let back = Lab::from_rgb(color).to_rgb();
            let off = (0..3).map(|i| back[i].abs_diff(color[i])).max();
            assert!(off <= Some(2), "{color:?} became {back:?}");
        }
        assert!((Lab::from_rgb([255; 3]).light - 1.0).abs() < 0.001);
        assert!(Lab::from_rgb([128; 3]).strength() < 0.001);
    }

    #[test]
    fn a_dark_color_stays_colorful_in_the_light() {
        let [r, g, b] = Lab::from_rgb([15, 60, 35]).with_light(0.6).to_rgb();
        assert!(g > r + 60 && g > b + 30, "{r} {g} {b}");
        let gray = Lab::from_rgb([30; 3]).with_light(0.6).to_rgb();
        assert!(gray[0].abs_diff(gray[1]) < 3 && gray[1].abs_diff(gray[2]) < 3);
    }

    #[test]
    fn a_color_that_is_too_strong_gets_paler() {
        let red = Lab::from_rgb([255, 0, 0]);
        let light = Lab { light: 0.9, ..red };
        let shown = Lab::from_rgb(light.to_rgb());
        assert!((shown.light - 0.9).abs() < 0.02, "{shown:?}");
        assert!(shown.strength() < red.strength() && shown.hue[0] > 0.03);
    }
}
