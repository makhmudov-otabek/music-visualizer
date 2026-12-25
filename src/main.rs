mod analysis;
mod beat;
mod capture;
mod motion;
mod player;
mod signal;
mod theme;
mod ui;
mod visuals;
#[cfg(feature = "window")]
mod window;

use std::{
    io,
    path::PathBuf,
    process::ExitCode,
    sync::mpsc,
    thread,
    time::{Duration, Instant},
};

use ratatui::{
    DefaultTerminal,
    crossterm::event::{self, Event, KeyCode, KeyEventKind, KeyModifiers},
};

use capture::Frame;
use player::{Player, sound_queue, turn};
use signal::{Drums, TestTone};

const USAGE: &str = "\
Shows the sound of your computer as moving pictures: the left channel on the left,
the right one on the right, low notes in the middle.

Keys:
  left, right     Change the picture
  up, down        Change the colors
  c               Calm: move less and more slowly, without a beat
  d               Show the delay between sound and picture
  q               Quit
  f               Full screen (only in a window)

Usage: music-visualizer [options]

  --list          List the audio outputs
  --device NAME   Listen to this output: its number in the list or part of its name
  --reduced-motion
                  Start calm
  --window        Use a window of its own, drawn by the graphics card
  --shaders DIR   The same, with the shaders in this folder. A change to them is shown
                  right away
  --test-tone     Use a made-up sound (silent) instead of an audio output
  --test-beat BPM Use made-up drums (silent) with this tempo
  --help          Show this help";

const FRAME: Duration = Duration::from_micros(1_000_000 / 60);
#[derive(Debug, PartialEq)]
enum Command {
    Show {
        source: Source,
        view: View,
        calm: bool,
    },
    List,
    Help,
}

/// Where the sound comes from.
#[derive(Debug, PartialEq)]
enum Source {
    Output(Option<String>),
    TestTone,
    TestBeat(f32),
}

/// Where the music is shown.
#[derive(Debug, PartialEq)]
enum View {
    Terminal,
    /// `shaders` is a folder to use instead of the built-in ones.
    Window {
        shaders: Option<PathBuf>,
    },
}

fn main() -> ExitCode {
    let result = match parse_args(std::env::args().skip(1)) {
        Ok(Command::Show { source, view, calm }) => match source {
            Source::Output(device) => listen(device.as_deref(), view, calm),
            Source::TestTone => play(TestTone::default(), "Test tone", view, calm),
            Source::TestBeat(tempo) => play(Drums::new(tempo), "Test beat", view, calm),
        },
        Ok(Command::List) => list(),
        Ok(Command::Help) => {
            println!("{USAGE}");
            Ok(())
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

fn parse_args(mut args: impl Iterator<Item = String>) -> Result<Command, String> {
    let mut source = Source::Output(None);
    let mut view = View::Terminal;
    let mut calm = false;
    while let Some(arg) = args.next() {
        match arg.as_str() {
            "--help" | "-h" => return Ok(Command::Help),
            "--list" => return Ok(Command::List),
            "--reduced-motion" => calm = true,
            "--window" if view == View::Terminal => view = View::Window { shaders: None },
            "--window" => {}
            "--shaders" => {
                let folder = args.next().ok_or("--shaders needs a folder")?;
                view = View::Window {
                    shaders: Some(folder.into()),
                };
            }
            "--test-tone" => source = Source::TestTone,
            "--test-beat" => {
                let tempo = args.next().and_then(|tempo| tempo.parse().ok());
                let tempo = tempo.filter(|tempo| (30.0..=300.0).contains(tempo));
                source = Source::TestBeat(tempo.ok_or("--test-beat needs a tempo from 30 to 300")?);
            }
            "--device" => {
                let name = args.next().ok_or("--device needs a name or number")?;
                source = Source::Output(Some(name));
            }
            other => return Err(format!("unknown option: {other}")),
        }
    }
    Ok(Command::Show { source, view, calm })
}

fn list() -> Result<(), String> {
    let outputs = capture::outputs()?;
    if outputs.is_empty() {
        println!("No audio outputs found.");
    }
    for (number, output) in (1..).zip(&outputs) {
        let note = if output.is_default { " (default)" } else { "" };
        println!("{number}  {}{note}", output.name);
    }
    Ok(())
}

fn listen(device: Option<&str>, view: View, calm: bool) -> Result<(), String> {
    let outputs = capture::outputs()?;
    let output = capture::choose(&outputs, device)?;
    let (mut writer, reader) = sound_queue(output.sample_rate());
    let (sender, problems) = mpsc::channel();

    // Listening ends when this is dropped, so it has to stay alive.
    let _stream = output.listen(move |frames, age| writer.send(frames, age), sender)?;
    let problem = move || problems.try_recv().ok();
    let player = Player::new(reader, calm, Box::new(problem));
    show(player, &output.name, view)
}

/// Makes sound at the speed a real device would.
fn play(
    mut sound: impl Iterator<Item = Frame> + Send + 'static,
    name: &str,
    view: View,
    calm: bool,
) -> Result<(), String> {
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
    show(Player::new(reader, calm, Box::new(|| None)), name, view)
}

fn show(player: Player, source: &str, view: View) -> Result<(), String> {
    match view {
        View::Terminal => {
            // `init` switches to a full-screen view and also restores the terminal on a
            // panic.
            let mut terminal = ratatui::init();
            let result = run(&mut terminal, player, source);
            // Restore before returning, so an error is printed to a normal terminal.
            ratatui::restore();
            result
        }
        #[cfg(feature = "window")]
        View::Window { shaders } => window::show(player, shaders),
        #[cfg(not(feature = "window"))]
        View::Window { .. } => Err("This version was built without a window. \
            Build it with: cargo build --release --features window"
            .into()),
    }
}

/// The main loop in the terminal, 60 times a second.
fn run(terminal: &mut DefaultTerminal, mut player: Player, source: &str) -> Result<(), String> {
    let failed = |error: io::Error| error.to_string();
    let mut visuals = visuals::all();
    let mut visual = 0;
    let mut show_delay = false;
    loop {
        let next_frame = Instant::now() + FRAME;
        let visual_now = visuals[visual].as_mut();
        let [area, _] = ui::areas(terminal.size().map_err(failed)?.into());
        let shown_delay = show_delay.then_some(player.delay());
        let scene = player.listen(visual_now.bars_per_side(area))?;
        terminal
            .draw(|frame| ui::draw(frame, visual_now, &scene, source, shown_delay))
            .map_err(failed)?;
        player.shown();

        match wait_for_key(next_frame).map_err(failed)? {
            Some(Key::Quit) => return Ok(()),
            Some(Key::Delay) => show_delay = !show_delay,
            Some(Key::Calm) => player.calm = !player.calm,
            Some(Key::Visual(step)) => visual = turn(visual, step, visuals.len()),
            Some(Key::Theme(step)) => player.change_theme(step),
            None => {}
        }
    }
}

enum Key {
    Quit,
    Delay,
    Calm,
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
                KeyCode::Char('c') => return Ok(Some(Key::Calm)),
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
        let show = |source, calm| {
            let view = View::Terminal;
            Ok(Command::Show { source, view, calm })
        };
        assert_eq!(parse(&[]), show(Source::Output(None), false));
        let device = Source::Output(Some("usb".to_string()));
        assert_eq!(parse(&["--device", "usb"]), show(device, false));
        let beat = Source::TestBeat(127.5);
        assert_eq!(
            parse(&["--reduced-motion", "--test-beat", "127.5"]),
            show(beat, true)
        );
        assert_eq!(parse(&["--list"]), Ok(Command::List));
        assert_eq!(parse(&["--test-tone"]), show(Source::TestTone, false));
        assert!(parse(&["--device"]).is_err());
        for wrong in ["fast", "NaN", "0", "1000"] {
            assert!(parse(&["--test-beat", wrong]).is_err());
        }
        for (args, folder) in [
            (&["--window"][..], None),
            (&["--shaders", "mine", "--window"], Some("mine")),
        ] {
            let Ok(Command::Show { view, .. }) = parse(args) else {
                panic!("{args:?}");
            };
            let shaders = folder.map(PathBuf::from);
            assert_eq!(view, View::Window { shaders });
        }
        assert!(parse(&["--shaders"]).is_err());
        assert!(parse(&["--loud"]).is_err());
    }
}
