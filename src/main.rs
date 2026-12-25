mod analysis;
mod capture;
mod signal;
mod ui;

use std::{
    io,
    process::ExitCode,
    sync::mpsc,
    thread,
    time::{Duration, Instant},
};

use ratatui::{
    DefaultTerminal,
    crossterm::event::{self, Event, KeyCode, KeyEventKind, KeyModifiers},
};
use rtrb::{Consumer, Producer, RingBuffer};

use analysis::{Analyzer, Motion};
use signal::TestTone;

const USAGE: &str = "\
Shows the sound of your computer as moving bars. Press q to quit.

Usage: music-visualizer [options]

  --list          List the audio outputs
  --device NAME   Listen to this output: its number in the list or part of its name
  --test-tone     Use a made-up sound (silent) instead of an audio output
  --help          Show this help";

const FRAME: Duration = Duration::from_micros(1_000_000 / 60);
/// An output that sent nothing for this long is silent, not just late.
const SILENT_AFTER: Duration = Duration::from_millis(100);

#[derive(Debug, PartialEq)]
enum Command {
    Listen { device: Option<String> },
    TestTone,
    List,
    Help,
}

fn main() -> ExitCode {
    let result = match parse_args(std::env::args().skip(1)) {
        Ok(Command::Listen { device }) => listen(device.as_deref()),
        Ok(Command::TestTone) => play_test_tone(),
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
    let mut device = None;
    while let Some(arg) = args.next() {
        match arg.as_str() {
            "--help" | "-h" => return Ok(Command::Help),
            "--list" => return Ok(Command::List),
            "--test-tone" => return Ok(Command::TestTone),
            "--device" => device = Some(args.next().ok_or("--device needs a name or number")?),
            other => return Err(format!("unknown option: {other}")),
        }
    }
    Ok(Command::Listen { device })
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

fn listen(device: Option<&str>) -> Result<(), String> {
    let outputs = capture::outputs()?;
    let output = capture::choose(&outputs, device)?;
    let (mut writer, reader) = sound_queue(output.sample_rate());
    let (sender, problems) = mpsc::channel();

    // Listening ends when this is dropped, so it has to stay alive.
    let _stream = output.listen(move |samples| send(&mut writer, samples), sender)?;
    show(reader, output.sample_rate(), &output.name, || {
        problems.try_recv().ok()
    })
}

/// Makes sound at the speed a real device would.
fn play_test_tone() -> Result<(), String> {
    let (mut writer, reader) = sound_queue(signal::SAMPLE_RATE);
    thread::spawn(move || {
        const BLOCK: usize = 480;
        let mut tone = TestTone::default();
        let mut samples = [0.0; BLOCK];
        let mut next = Instant::now();
        while !writer.is_abandoned() {
            samples.fill_with(|| tone.next().unwrap_or_default());
            send(&mut writer, &samples);
            next += Duration::from_secs(1) * BLOCK as u32 / signal::SAMPLE_RATE;
            thread::sleep(next.saturating_duration_since(Instant::now()));
        }
    });
    show(reader, signal::SAMPLE_RATE, "Test tone", || None)
}

/// Carries samples from the audio thread to the drawing thread without either ever
/// waiting for the other. It holds one second of sound.
fn sound_queue(sample_rate: u32) -> (Producer<f32>, Consumer<f32>) {
    RingBuffer::new(sample_rate as usize)
}

/// Runs on the audio thread. If the drawing is stuck, new sound is dropped.
fn send(writer: &mut Producer<f32>, samples: &[f32]) {
    let _ = writer.push_partial_slice(samples);
}

fn show(
    reader: Consumer<f32>,
    sample_rate: u32,
    source: &str,
    problem: impl Fn() -> Option<String>,
) -> Result<(), String> {
    // `init` switches to a full-screen view and also restores the terminal on a panic.
    let mut terminal = ratatui::init();
    let result = run(&mut terminal, reader, sample_rate, source, problem);
    // Restore before returning, so an error is printed to a normal terminal.
    ratatui::restore();
    result
}

/// The main loop: take in new sound, analyze it, draw it, 60 times a second.
fn run(
    terminal: &mut DefaultTerminal,
    mut reader: Consumer<f32>,
    sample_rate: u32,
    source: &str,
    problem: impl Fn() -> Option<String>,
) -> Result<(), String> {
    let failed = |error: io::Error| error.to_string();
    let mut analyzer = Analyzer::new(sample_rate);
    let mut motion = Motion::default();
    let mut samples = vec![0.0; sample_rate as usize];
    let mut last_frame = Instant::now();
    let mut last_sound = last_frame;
    loop {
        let now = Instant::now();
        let passed = now - last_frame;
        last_frame = now;

        let (new, _) = reader.pop_partial_slice(&mut samples);
        if !new.is_empty() {
            analyzer.hear(new);
            last_sound = now;
        } else if now - last_sound > SILENT_AFTER {
            analyzer.hear_silence(passed);
        }

        let width = terminal.size().map_err(failed)?.width;
        let bars = analyzer.bars(ui::bar_count(width));
        let heights = motion.update(&bars, passed);
        terminal
            .draw(|frame| ui::draw(frame, heights, source))
            .map_err(failed)?;

        if let Some(problem) = problem() {
            return Err(format!("Stopped listening: {problem}"));
        }
        if quit_pressed(now + FRAME).map_err(failed)? {
            return Ok(());
        }
    }
}

/// Waits for the next frame while watching the keyboard.
fn quit_pressed(next_frame: Instant) -> io::Result<bool> {
    while event::poll(next_frame.saturating_duration_since(Instant::now()))? {
        if let Event::Key(key) = event::read()?
            && key.kind == KeyEventKind::Press
        {
            // Ctrl+C arrives as an ordinary key in a full-screen program.
            let ctrl_c =
                key.code == KeyCode::Char('c') && key.modifiers.contains(KeyModifiers::CONTROL);
            if ctrl_c || key.code == KeyCode::Char('q') {
                return Ok(true);
            }
        }
    }
    Ok(false)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn parse(args: &[&str]) -> Result<Command, String> {
        parse_args(args.iter().map(|arg| arg.to_string()))
    }

    #[test]
    fn reads_options() {
        assert_eq!(parse(&[]), Ok(Command::Listen { device: None }));
        let device = Some("usb".to_string());
        assert_eq!(parse(&["--device", "usb"]), Ok(Command::Listen { device }));
        assert_eq!(parse(&["--list"]), Ok(Command::List));
        assert_eq!(parse(&["--test-tone"]), Ok(Command::TestTone));
        assert!(parse(&["--device"]).is_err());
        assert!(parse(&["--loud"]).is_err());
    }
}
