mod analysis;
mod beat;
mod capture;
mod color;
mod config;
#[cfg(target_os = "linux")]
mod cover;
mod follow;
mod motion;
#[cfg(target_os = "linux")]
mod mpris;
mod phone;
mod player;
mod signal;
mod song;
mod theme;
mod ui;
mod visuals;
#[cfg(feature = "window")]
mod window;

use std::{
    io::{self, Write},
    path::PathBuf,
    process::ExitCode,
    sync::mpsc::{self, Receiver},
    thread,
    time::{Duration, Instant},
};

use ratatui::{
    DefaultTerminal,
    crossterm::event::{self, Event, KeyCode, KeyEventKind, KeyModifiers},
};

use capture::Frame;
use config::Config;
use player::{News, Player, REST, REST_CHECK, sound_queue, turn};
use signal::{Drums, TestTone};

const USAGE: &str = "\
Shows the sound of your computer as moving pictures: the left channel on the left,
the right one on the right, low notes in the middle.

Keys:
  left, right     Change the picture
  up, down        Change the colors
  c               Calm: move less and more slowly, without a beat
  d               Show the delay between sound and picture
  w               Go to a window of its own, and back to the terminal
  q               Quit
  f               Full screen (only in a window)
  n               A new address, so that old ones stop working (only with --phone)

Usage: music-visualizer [options]

  --list          List the audio outputs
  --device NAME   Listen to this output: its number in the list or part of its name
  --reduced-motion
                  Start calm
  --config FILE   Use this settings file
  --window        Use a window of its own, drawn by the graphics card
  --shaders DIR   The same, with the shaders in this folder. A change to them is shown
                  right away
  --phone         Show the music on a phone in the same network. Scan the code with it
  --terminal      Use the terminal, even if the settings say otherwise
  --test-tone     Use a made-up sound (silent) instead of an audio output
  --test-beat BPM Use made-up drums (silent) with this tempo
  --help          Show this help";

/// The names of the visuals in a window. They are known in every version, so that the
/// same settings file works everywhere.
const WINDOW_VISUALS: [&str; 3] = ["Halo", "Aurora", "Tunnel"];

/// Why the pictures in the terminal or in the window ended.
#[derive(Clone, Copy, Debug, PartialEq)]
enum End {
    Quit,
    /// Go on in the other one.
    Switch,
}

/// The visual that is shown in each place.
struct Chosen {
    terminal: usize,
    window: usize,
}

#[derive(Debug, PartialEq)]
enum Command {
    Show(Options),
    List,
    Help,
}

/// What the command line says. It counts more than the settings file.
#[derive(Debug, Default, PartialEq)]
struct Options {
    config: Option<PathBuf>,
    source: Source,
    window: Option<bool>,
    /// A folder to use instead of the built-in shaders.
    shaders: Option<PathBuf>,
    calm: bool,
    /// Show it on a phone and nowhere else.
    phone: bool,
}

/// Where the sound comes from.
#[derive(Debug, Default, PartialEq)]
enum Source {
    #[default]
    Output,
    Device(String),
    TestTone,
    TestBeat(f32),
}

fn main() -> ExitCode {
    let result = match parse_args(std::env::args().skip(1)) {
        Ok(Command::Show(options)) => start(options),
        Ok(Command::List) => list(),
        Ok(Command::Help) => {
            let settings = config::default_path().map_or(String::new(), |path| {
                format!("\n\nSettings: {}", path.display())
            });
            say(&format!("{USAGE}{settings}"))
        }
        Err(message) => Err(format!("{message}\n\n{USAGE}")),
    };
    match result {
        Ok(()) => ExitCode::SUCCESS,
        Err(message) => {
            eprintln!("{message}");
            ExitCode::FAILURE
        }
    }
}

/// Prints this. It is fine if nobody reads to the end, as in `--help | head`.
fn say(text: &str) -> Result<(), String> {
    let mut out = io::stdout();
    match writeln!(out, "{text}").and_then(|()| out.flush()) {
        Err(error) if error.kind() != io::ErrorKind::BrokenPipe => Err(error.to_string()),
        _ => Ok(()),
    }
}

fn parse_args(mut args: impl Iterator<Item = String>) -> Result<Command, String> {
    let mut options = Options::default();
    while let Some(arg) = args.next() {
        let mut value = |what| args.next().ok_or(format!("{arg} needs {what}"));
        match arg.as_str() {
            "--help" | "-h" => return Ok(Command::Help),
            "--list" => return Ok(Command::List),
            "--config" => options.config = Some(value("a file")?.into()),
            "--reduced-motion" => options.calm = true,
            "--phone" => options.phone = true,
            "--window" => options.window = Some(true),
            "--terminal" => options.window = Some(false),
            "--shaders" => {
                options.shaders = Some(value("a folder")?.into());
                options.window = Some(true);
            }
            "--device" => options.source = Source::Device(value("a name or number")?),
            "--test-tone" => options.source = Source::TestTone,
            "--test-beat" => {
                let what = "a tempo from 30 to 300";
                let tempo = value(what)?.parse().ok();
                let tempo = tempo.filter(|tempo| (30.0..=300.0).contains(tempo));
                options.source = Source::TestBeat(tempo.ok_or(format!("{arg} needs {what}"))?);
            }
            _ => return Err(format!("unknown option: {arg}")),
        }
    }
    Ok(Command::Show(options))
}

fn start(options: Options) -> Result<(), String> {
    let mut config = load_config(options.config)?;
    config.reduced_motion |= options.calm;
    let window = options.window.unwrap_or(config.window);
    // A made-up sound isn't the song that a player plays.
    let made_up = matches!(options.source, Source::TestTone | Source::TestBeat(_));
    let songs = (config.song && !made_up).then(song::follow).flatten();
    let news = match options.source {
        Source::Output => follow::follow(config.device.clone())?,
        Source::Device(name) => follow::follow(Some(name))?,
        Source::TestTone => play(TestTone::default(), "Test tone"),
        Source::TestBeat(tempo) => play(Drums::new(tempo), "Test beat"),
    };
    let mut player = Player::new(news, songs, &config);
    let style = |names: &[&str]| config::find(names, config.style.as_ref()?);
    if options.phone {
        let picture = style(&WINDOW_VISUALS).unwrap_or(0);
        let mut terminal = ratatui::init();
        let result = phone::show(&mut terminal, &mut player, picture);
        ratatui::restore();
        return result;
    }
    let names: Vec<&str> = visuals::all(None).iter().map(|v| v.name()).collect();
    let mut chosen = Chosen {
        terminal: style(&names).unwrap_or(0),
        window: style(&WINDOW_VISUALS).unwrap_or(0),
    };
    let mut windows = Windows::new(options.shaders);

    let mut in_window = window;
    let mut problem = None;
    loop {
        let end = if in_window {
            match windows.show(&mut player, &mut chosen.window, !window) {
                Ok(end) => end,
                Err(problem) if window => return Err(problem),
                // It was only a try. Go on in the terminal.
                Err(text) => {
                    problem = Some(text);
                    End::Switch
                }
            }
        } else {
            // `init` switches to a full-screen view and also restores the terminal on a
            // panic.
            let mut terminal = ratatui::init();
            let end = run(
                &mut terminal,
                &mut player,
                &config,
                &mut chosen.terminal,
                problem.take(),
            );
            // Restore before returning, so an error is printed to a normal terminal.
            ratatui::restore();
            end?
        };
        match end {
            End::Quit => return Ok(()),
            End::Switch => in_window = !in_window,
        }
    }
}

fn load_config(path: Option<PathBuf>) -> Result<Config, String> {
    let Some(path) = path.or_else(config::default_path) else {
        return Ok(Config::default());
    };
    let visuals = visuals::all(None);
    let styles = visuals.iter().map(|visual| visual.name());
    let styles: Vec<&str> = styles.chain(WINDOW_VISUALS).collect();
    config::load_or_create(&path, &styles, &theme::NAMES)
}

fn list() -> Result<(), String> {
    let outputs = follow::list()?;
    if outputs.is_empty() {
        return say("No audio outputs found.");
    }
    let mut lines = Vec::new();
    for (number, (name, is_default)) in (1..).zip(outputs) {
        let note = if is_default { " (default)" } else { "" };
        lines.push(format!("{number}  {name}{note}"));
    }
    say(&lines.join("\n"))
}

/// Makes sound at the speed a real device would.
fn play(mut sound: impl Iterator<Item = Frame> + Send + 'static, name: &str) -> Receiver<News> {
    let (mut writer, reader) = sound_queue(signal::SAMPLE_RATE);
    thread::spawn(move || {
        const BLOCK: usize = 480;
        let mut frames = [[0.0; 2]; BLOCK];
        let mut next = Instant::now();
        while writer.is_heard() {
            frames.fill_with(|| sound.next().unwrap_or_default());
            writer.send(&frames, Duration::ZERO);
            next += Duration::from_secs(1) * BLOCK as u32 / signal::SAMPLE_RATE;
            thread::sleep(next.saturating_duration_since(Instant::now()));
        }
    });
    let (sender, news) = mpsc::channel();
    let name = name.to_string();
    let _ = sender.send(News::Listening { reader, name });
    news
}

#[cfg(feature = "window")]
use window::Windows;

/// Stands in for the real one in the small version.
#[cfg(not(feature = "window"))]
struct Windows;

#[cfg(not(feature = "window"))]
impl Windows {
    fn new(_: Option<PathBuf>) -> Self {
        Self
    }

    fn show(&mut self, _: &mut Player, _: &mut usize, _: bool) -> Result<End, String> {
        Err("This version was built without a window (--no-default-features).".into())
    }
}

/// The main loop in the terminal, once for each picture. A `problem` is shown for a while.
fn run(
    terminal: &mut DefaultTerminal,
    player: &mut Player,
    config: &Config,
    visual: &mut usize,
    problem: Option<String>,
) -> Result<End, String> {
    const PROBLEM_STAYS: Duration = Duration::from_secs(8);
    let failed = |error: io::Error| error.to_string();
    let every = Duration::from_secs(1) / config.frame_rate;
    let mut visuals = visuals::all(config.bars);
    let opened = Instant::now();
    let mut show_delay = false;
    loop {
        let start = Instant::now();
        let visual_now = visuals[*visual].as_mut();
        let problem = problem
            .as_deref()
            .filter(|_| opened.elapsed() < PROBLEM_STAYS);
        let [_, area, _] = ui::areas(
            terminal.size().map_err(failed)?.into(),
            player.song().is_some(),
        );
        let shown_delay = show_delay.then_some(player.delay());
        let scene = player.listen(visual_now.bars_per_side(area));
        terminal
            .draw(|frame| ui::draw(frame, visual_now, &scene, shown_delay, problem))
            .map_err(failed)?;
        player.shown();

        let mut key = wait_for_key(start + every).map_err(failed)?;
        while key.is_none() && start.elapsed() < REST && player.can_rest() {
            let soon = (Instant::now() + REST_CHECK).min(start + REST);
            key = wait_for_key(soon).map_err(failed)?;
        }
        match key {
            Some(Key::Quit) => return Ok(End::Quit),
            Some(Key::Window) => return Ok(End::Switch),
            Some(Key::New) | None => {}
            Some(Key::Delay) => show_delay = !show_delay,
            Some(Key::Calm) => player.calm = !player.calm,
            Some(Key::Visual(step)) => *visual = turn(*visual, step, visuals.len()),
            Some(Key::Theme(step)) => player.change_theme(step),
        }
    }
}

enum Key {
    Quit,
    Window,
    Delay,
    Calm,
    /// A new address for phones.
    New,
    /// Go this many visuals or themes further.
    Visual(isize),
    Theme(isize),
}

/// Waits for the next frame, or less if a key is pressed.
fn wait_for_key(next_frame: Instant) -> io::Result<Option<Key>> {
    while event::poll(next_frame.saturating_duration_since(Instant::now()))? {
        if let Event::Key(key) = event::read()?
            && key.kind == KeyEventKind::Press
        {
            // Ctrl+C arrives as an ordinary key in a full-screen program.
            let ctrl_c =
                key.code == KeyCode::Char('c') && key.modifiers.contains(KeyModifiers::CONTROL);
            match key.code {
                _ if ctrl_c => return Ok(Some(Key::Quit)),
                KeyCode::Char('q') => return Ok(Some(Key::Quit)),
                KeyCode::Char('w') if cfg!(feature = "window") => return Ok(Some(Key::Window)),
                KeyCode::Char('c') => return Ok(Some(Key::Calm)),
                KeyCode::Char('n') => return Ok(Some(Key::New)),
                KeyCode::Char('d') => return Ok(Some(Key::Delay)),
                KeyCode::Left => return Ok(Some(Key::Visual(-1))),
                KeyCode::Right => return Ok(Some(Key::Visual(1))),
                KeyCode::Up => return Ok(Some(Key::Theme(-1))),
                KeyCode::Down => return Ok(Some(Key::Theme(1))),
                _ => {}
            }
        }
    }
    Ok(None)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn parse(args: &[&str]) -> Result<Command, String> {
        parse_args(args.iter().map(|arg| arg.to_string()))
    }

    #[test]
    fn reads_options() {
        let show = |options| Ok(Command::Show(options));
        assert_eq!(parse(&[]), show(Options::default()));
        assert_eq!(parse(&["--list"]), Ok(Command::List));
        assert_eq!(
            parse(&["--window", "--device", "usb", "--config", "a.toml"]),
            show(Options {
                config: Some("a.toml".into()),
                source: Source::Device("usb".into()),
                window: Some(true),
                ..Options::default()
            })
        );
        assert_eq!(
            parse(&["--reduced-motion", "--test-beat", "127.5", "--terminal"]),
            show(Options {
                source: Source::TestBeat(127.5),
                window: Some(false),
                calm: true,
                ..Options::default()
            })
        );
        assert_eq!(
            parse(&["--shaders", "mine"]),
            show(Options {
                window: Some(true),
                shaders: Some("mine".into()),
                ..Options::default()
            })
        );
        assert_eq!(
            parse(&["--phone"]),
            show(Options {
                phone: true,
                ..Options::default()
            })
        );
        for wrong in ["fast", "NaN", "0", "1000"] {
            assert!(parse(&["--test-beat", wrong]).is_err());
        }
        for wrong in ["--device", "--shaders", "--config", "--test-beat", "--loud"] {
            assert!(parse(&[wrong]).is_err());
        }
    }

    #[cfg(feature = "window")]
    #[test]
    fn the_names_of_the_window_visuals_are_right() {
        assert_eq!(WINDOW_VISUALS, window::VISUALS);
    }
}
