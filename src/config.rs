//! The settings file.

use std::{
    fs, io,
    path::{Path, PathBuf},
};

use directories::ProjectDirs;
use serde::Deserialize;

const TEMPLATE: &str = "\
# Music Visualizer settings. Remove the # in front of a line to use it.

# What to show first.
# In the terminal: Bars, Wave, Circle, Particles or Waterfall
# In a window: Halo, Aurora or Tunnel
# style = 'Bars'

# Colors: Cover (of the song, only on Linux), Omarchy (of the desktop, only there),
# Neon, Fire or Ocean
# colors = 'Neon'

# The number of bars in the Bars style. Without it, there are as many as fit.
# bars = 32

# From 0.5, only the strongest sounds move, to 2, even faint ones do.
# sensitivity = 1.0

# Pictures in a second in the terminal, from 10 to 144. Try 30 if yours is slow.
# frame_rate = 60

# Move less and more slowly, without a beat.
# reduced_motion = true

# Don't ask the music players which song they play.
# song = false

# Open a window instead of using the terminal.
# window = true

# Always listen to this audio output: a part of its name in --list.
# Without it, the one that the system uses is followed.
# device = 'Headset'
";

#[derive(Clone, Debug, PartialEq, Deserialize)]
#[serde(deny_unknown_fields, default)]
pub struct Config {
    pub style: Option<String>,
    pub colors: Option<String>,
    pub bars: Option<usize>,
    pub sensitivity: f32,
    pub frame_rate: u32,
    pub reduced_motion: bool,
    pub song: bool,
    pub window: bool,
    pub device: Option<String>,
}

impl Default for Config {
    fn default() -> Self {
        Self {
            style: None,
            colors: None,
            bars: None,
            sensitivity: 1.0,
            frame_rate: 60,
            reduced_motion: false,
            song: true,
            window: false,
            device: None,
        }
    }
}

impl Config {
    /// `styles` and `colors` are all names that exist.
    fn check(&self, styles: &[&str], colors: &[&str]) -> Result<(), String> {
        for (setting, value, names) in [
            ("style", &self.style, styles),
            ("colors", &self.colors, colors),
        ] {
            if let Some(value) = value
                && find(names, value).is_none()
            {
                let names = names.join(", ");
                return Err(format!("{setting} = '{value}' is not one of {names}"));
            }
        }
        if self.bars.is_some_and(|bars| !(2..=1000).contains(&bars)) {
            return Err("bars must be from 2 to 1000".into());
        }
        if !(0.5..=2.0).contains(&self.sensitivity) {
            return Err("sensitivity must be from 0.5 to 2".into());
        }
        if !(10..=144).contains(&self.frame_rate) {
            return Err("frame_rate must be from 10 to 144".into());
        }
        Ok(())
    }
}

/// The place of a name in a list. Capital letters don't matter.
pub fn find(names: &[&str], wanted: &str) -> Option<usize> {
    names
        .iter()
        .position(|name| name.eq_ignore_ascii_case(wanted))
}

pub fn default_path() -> Option<PathBuf> {
    let dirs = ProjectDirs::from("", "", "music-visualizer")?;
    Some(dirs.config_dir().join("config.toml"))
}

/// Reads the settings. If there are none yet, creates a file that explains them.
pub fn load_or_create(path: &Path, styles: &[&str], colors: &[&str]) -> Result<Config, String> {
    let text = match fs::read_to_string(path) {
        Err(error) if error.kind() == io::ErrorKind::NotFound => {
            // It works without the file too, so a folder that can't be written to is no
            // reason to stop.
            if let Some(folder) = path.parent()
                && fs::create_dir_all(folder).is_ok()
            {
                let _ = fs::write(path, TEMPLATE);
            }
            return Ok(Config::default());
        }
        text => text.map_err(|error| error.to_string()),
    };
    text.and_then(|text| toml::from_str(&text).map_err(|error| error.to_string()))
        .and_then(|config: Config| config.check(styles, colors).map(|()| config))
        .map_err(|error| format!("Problem with {}: {error}", path.display()))
}

#[cfg(test)]
mod tests {
    use super::*;

    const STYLES: [&str; 2] = ["Bars", "Halo"];
    const COLORS: [&str; 2] = ["Neon", "Fire"];

    fn parse(text: &str) -> Result<Config, String> {
        let config: Config = toml::from_str(text).map_err(|error| error.to_string())?;
        config.check(&STYLES, &COLORS).map(|()| config)
    }

    #[test]
    fn creates_a_template_once_and_never_overwrites_it() {
        let name = format!("music-visualizer-test-{}", std::process::id());
        let folder = std::env::temp_dir().join(name);
        let path = folder.join("nested").join("config.toml");
        let load = || load_or_create(&path, &STYLES, &COLORS);
        assert_eq!(load(), Ok(Config::default()));
        assert_eq!(fs::read_to_string(&path).unwrap(), TEMPLATE);
        assert_eq!(load(), Ok(Config::default()));

        fs::write(&path, "style = 'halo'").unwrap();
        assert_eq!(load().unwrap().style.as_deref(), Some("halo"));
        fs::write(&path, "bars = 1").unwrap();
        let error = load().unwrap_err();
        assert!(error.contains("config.toml: bars must be"), "{error}");
        fs::remove_dir_all(folder).unwrap();
    }

    /// Every line of the template must work once its # is removed.
    #[test]
    fn the_template_is_right() {
        let lines = TEMPLATE.lines().filter_map(|line| line.strip_prefix("# "));
        let settings: Vec<&str> = lines.filter(|line| line.contains(" = ")).collect();
        assert_eq!(settings.len(), 9);
        let config = parse(&settings.join("\n")).unwrap();
        assert_eq!(config.bars, Some(32));
        assert!(config.window && config.reduced_motion && !config.song);
        assert_eq!(parse(TEMPLATE), Ok(Config::default()));
    }

    #[test]
    fn mistakes_are_explained() {
        for (text, reason) in [
            ("style = 'Bras'", "Bars, Halo"),
            ("colors = 'pink'", "Neon, Fire"),
            ("sensitivity = 9", "from 0.5"),
            ("sensitivity = nan", "from 0.5"),
            ("frame_rate = 0", "from 10"),
            ("bars = -5", "bars"),
            ("stile = 'Bars'", "stile"),
        ] {
            let error = parse(text).unwrap_err();
            assert!(error.contains(reason), "{text}: {error}");
        }
    }
}
