//! The screen: the current visual with a line of help below it.

use std::time::Duration;

use ratatui::{
    Frame,
    layout::{Constraint, Layout, Rect},
    style::Stylize,
    text::Line,
};

use crate::visuals::{Scene, Visual};

/// The area for the visual and the one for the help.
pub fn areas(screen: Rect) -> [Rect; 2] {
    Layout::vertical([Constraint::Fill(1), Constraint::Length(1)]).areas(screen)
}

/// `delay` is shown when it is given.
pub fn draw(
    frame: &mut Frame,
    visual: &mut dyn Visual,
    scene: &Scene,
    source: &str,
    delay: Option<Duration>,
) {
    let tempo = scene.beat.tempo;
    let [visual_area, help_area] = areas(frame.area());
    visual.draw(scene, visual_area, frame.buffer_mut());
    let help = help(
        visual.name(),
        scene.theme.name,
        source,
        tempo,
        scene.calm,
        delay,
        help_area.width,
    );
    frame.render_widget(Line::from(help).centered().dim(), help_area);
}

/// As much help as fits into the width.
fn help(
    visual: &str,
    theme: &str,
    source: &str,
    tempo: Option<f32>,
    calm: bool,
    delay: Option<Duration>,
    width: u16,
) -> String {
    let source = tempo.map_or(source.to_string(), |tempo| {
        format!("{source} · {tempo:.0} BPM")
    });
    let calm = if calm { "calm on" } else { "calm" };
    let delay = delay.map_or(String::new(), |delay| {
        format!(" ({} ms)", delay.as_millis())
    });
    let keys = format!("←→ {visual} · ↑↓ {theme} · c {calm} · d delay{delay} · q quit");
    [format!("{source} · {keys}"), keys]
        .into_iter()
        .find(|help| help.chars().count() <= usize::from(width))
        .unwrap_or_else(|| format!("←→ {visual} · q quit"))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn help_gets_shorter_in_a_narrow_window() {
        let help = |width| {
            let delay = Some(Duration::from_millis(31));
            help("Bars", "Neon", "Headset", Some(127.8), false, delay, width)
        };
        assert_eq!(
            help(90),
            "Headset · 128 BPM · ←→ Bars · ↑↓ Neon · c calm · d delay (31 ms) · q quit"
        );
        assert_eq!(
            help(60),
            "←→ Bars · ↑↓ Neon · c calm · d delay (31 ms) · q quit"
        );
        assert_eq!(help(20), "←→ Bars · q quit");
    }
}
