//! The screen: the current visual with a line of help below it.

use std::time::Duration;

use ratatui::{
    Frame,
    layout::{Constraint, Layout, Rect},
    style::{Style, Stylize},
    text::{Line, Span},
};

use crate::visuals::{Scene, Visual};

/// The areas for the song, the visual and the help. In a low window, the visual gets the
/// place of the song.
pub fn areas(screen: Rect, song: bool) -> [Rect; 3] {
    let song = u16::from(song && screen.height >= 8);
    Layout::vertical([
        Constraint::Length(song),
        Constraint::Fill(1),
        Constraint::Length(1),
    ])
    .areas(screen)
}

/// `delay` is shown when it is given.
pub fn draw(frame: &mut Frame, visual: &mut dyn Visual, scene: &Scene, delay: Option<Duration>) {
    let tempo = scene.beat.tempo;
    let [song_area, visual_area, help_area] = areas(frame.area(), scene.song.is_some());
    if let Some(song) = scene.song {
        let style = Style::new().fg(scene.theme.color(1.0, 1.0)).bold();
        let line = song_line(&song.title, &song.artist, style, song_area.width.into());
        frame.render_widget(line.centered(), song_area);
    }
    visual.draw(scene, visual_area, frame.buffer_mut());
    let help = help(
        visual.name(),
        scene.theme.name,
        scene.source,
        tempo,
        scene.calm,
        delay,
        help_area.width,
    );
    frame.render_widget(Line::from(help).centered().dim(), help_area);
}

/// The title in this style and the artist, cut off if they are too long.
fn song_line(title: &str, artist: &str, style: Style, width: usize) -> Line<'static> {
    let title = Span::styled(cut(title, width), style);
    let left = width.saturating_sub(title.width() + 3);
    // A few letters of a name say nothing.
    if artist.is_empty() || left < 8 {
        return Line::from(title);
    }
    let artist = format!(" · {}", cut(artist, left));
    Line::from(vec![title, Span::raw(artist)])
}

/// Some letters are two columns wide.
fn cut(text: &str, width: usize) -> String {
    if Span::raw(text).width() <= width {
        return text.to_string();
    }
    let mut short = text.to_string();
    while !short.is_empty() && Span::raw(short.as_str()).width() >= width {
        short.pop();
    }
    short.truncate(short.trim_end().len());
    short + "…"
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
    fn a_long_song_is_cut_off() {
        let line = |title, artist, width| {
            let line = song_line(title, artist, Style::new(), width);
            assert!(line.width() <= width);
            line.to_string()
        };
        assert_eq!(line("Yor-yor", "Ona", 40), "Yor-yor · Ona");
        assert_eq!(line("Yor-yor", "", 40), "Yor-yor");
        assert_eq!(
            line("Yor-yor", "Yulduz Usmonova", 20),
            "Yor-yor · Yulduz Us…"
        );
        assert_eq!(line("Yor-yor", "Yulduz Usmonova", 15), "Yor-yor");
        assert_eq!(line("Yor-yor aytinglar", "Ona", 10), "Yor-yor a…");
        assert_eq!(line("残酷な天使のテーゼ", "", 10), "残酷な天…");
    }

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
