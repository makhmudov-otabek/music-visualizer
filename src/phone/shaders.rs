//! The shaders of the window in the language of browsers.
//!
//! They are translated by a test, not by hand. After a change in `src/window/*.wgsl`,
//! `TRANSLATE=1 cargo test shaders` writes them again.

/// The names of the pictures on the phone. All but the last one are shaders.
pub const PICTURES: [&str; 4] = ["Halo", "Aurora", "Tunnel", "Bars"];

/// The last one brings the light onto the screen.
const TRANSLATED: [(&str, &str); 4] = [
    ("halo", include_str!("glsl/halo.frag")),
    ("aurora", include_str!("glsl/aurora.frag")),
    ("tunnel", include_str!("glsl/tunnel.frag")),
    ("final", include_str!("glsl/final.frag")),
];

/// Thirty seconds of black and silence, which keep the screen of the phone on. From
/// `ffmpeg -f lavfi -i color=black:s=32x32:r=1 -f lavfi -i anullsrc=r=8000:cl=mono -t 30
/// -c:v libx264 -profile:v baseline -pix_fmt yuv420p -c:a aac -b:a 8k -movflags +faststart
/// -map_metadata -1 awake.mp4`, then `base64 -w0`.
const AWAKE: &str = include_str!("awake.txt");

/// The page with the shaders and the video in it.
pub fn page() -> String {
    let shaders = TRANSLATED
        .map(|(name, text)| format!("<script type=\"x-shader\" id=\"{name}\">{text}</script>\n"));
    include_str!("page.html")
        .replace("<!-- shaders -->", &shaders.concat())
        .replace("<!-- awake -->", AWAKE.trim())
}

#[cfg(test)]
mod tests {
    use naga::{
        ShaderStage,
        back::glsl::{Options, PipelineOptions, Version, Writer, WriterFlags},
        proc::BoundsCheckPolicies,
        valid::{Capabilities, ValidationFlags, Validator},
    };

    use super::*;

    const SOURCES: [&str; 4] = [
        include_str!("../window/halo.wgsl"),
        include_str!("../window/aurora.wgsl"),
        include_str!("../window/tunnel.wgsl"),
        include_str!("../window/final.wgsl"),
    ];
    const COMMON: &str = include_str!("../window/common.wgsl");

    /// Browsers count the rows of the screen from the bottom, and take colors for the
    /// screen instead of light.
    const FOR_THE_SCREEN: &str = "
@fragment
fn picture(@builtin(position) pixel: vec4f) -> @location(0) vec4f {
    let light = on_screen(vec4f(pixel.x, music.size.y - pixel.y, pixel.zw)).rgb;
    let bright = 1.055 * pow(light, vec3f(1.0 / 2.4)) - 0.055;
    return vec4f(select(bright, light * 12.92, light <= vec3f(0.0031308)), 1.0);
}
";

    fn translate(name: &str, source: &str) -> String {
        let mut source = source.replace('\r', "");
        if name == "final" {
            let start =
                "@fragment\nfn picture(@builtin(position) pixel: vec4f) -> @location(0) vec4f";
            assert!(source.contains(start));
            source = source.replace(start, "fn on_screen(pixel: vec4f) -> vec4f") + FOR_THE_SCREEN;
        }
        source += &COMMON.replace('\r', "");
        let module = naga::front::wgsl::parse_str(&source).unwrap();
        let info = Validator::new(ValidationFlags::all(), Capabilities::empty())
            .validate(&module)
            .unwrap();
        let options = Options {
            version: Version::new_gles(300),
            writer_flags: WriterFlags::empty(),
            ..Options::default()
        };
        let pipeline = PipelineOptions {
            shader_stage: ShaderStage::Fragment,
            entry_point: "picture".into(),
            multiview: None,
        };
        let policies = BoundsCheckPolicies::default();
        let mut text = String::new();
        Writer::new(&mut text, &module, &info, &options, &pipeline, policies)
            .unwrap()
            .write()
            .unwrap();
        text
    }

    #[test]
    fn the_shaders_are_the_same_as_in_the_window() {
        for ((name, text), source) in TRANSLATED.into_iter().zip(SOURCES) {
            let new = translate(name, source);
            if std::env::var_os("TRANSLATE").is_some() {
                let folder = concat!(env!("CARGO_MANIFEST_DIR"), "/src/phone/glsl");
                std::fs::write(format!("{folder}/{name}.frag"), new).unwrap();
            } else {
                let same = new == text.replace('\r', "");
                assert!(same, "{name} changed. Run: TRANSLATE=1 cargo test shaders");
            }
        }
    }

    #[test]
    fn the_page_is_complete() {
        // Git on Windows may end the lines with two characters.
        let page = page().replace('\r', "");
        assert!(!page.contains("<!-- shaders") && !page.contains("<!-- awake"));
        for (name, _) in TRANSLATED {
            // The version has to be the very first thing in a shader.
            assert!(page.contains(&format!("id=\"{name}\">#version 300 es\n")));
        }
    }
}
