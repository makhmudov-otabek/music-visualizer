mod capture;
mod meter;
mod signal;

use std::{
    io::{self, Write},
    process::ExitCode,
    sync::{Arc, mpsc},
    thread,
    time::{Duration, Instant},
};

use meter::{Level, Meter};
use signal::TestTone;

const USAGE: &str = "\
Shows how loud the sound of your computer is. Press Ctrl+C to stop.

Usage: music-visualizer [options]

  --list          List the audio outputs
  --device NAME   Listen to this output: its number in the list or part of its name
  --test-tone     Use a made-up sound (silent) instead of an audio output
  --help          Show this help";

const FRAME: Duration = Duration::from_millis(33);
const METER_WIDTH: usize = 50;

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
    let level = Arc::new(Level::default());
    let (sender, problems) = mpsc::channel();

    let heard = Arc::clone(&level);
    // Listening ends when this is dropped, so it has to stay alive.
    let _stream = output.listen(move |samples| heard.add(samples), sender)?;
    println!("Listening to {}", output.name);
    show(&level, || problems.try_recv().ok())
}

/// Makes sound at the speed a real device would.
fn play_test_tone() -> Result<(), String> {
    let level = Arc::new(Level::default());
    let heard = Arc::clone(&level);
    thread::spawn(move || {
        const BLOCK: usize = 480;
        let mut tone = TestTone::default();
        let mut samples = [0.0; BLOCK];
        let mut next = Instant::now();
        loop {
            samples.fill_with(|| tone.next().unwrap_or_default());
            heard.add(&samples);
            next += Duration::from_secs(1) * BLOCK as u32 / signal::SAMPLE_RATE;
            thread::sleep(next.saturating_duration_since(Instant::now()));
        }
    });
    println!("Playing a silent test tone");
    show(&level, || None)
}

/// Draws the meter until something goes wrong.
fn show(level: &Level, problem: impl Fn() -> Option<String>) -> Result<(), String> {
    let mut meter = Meter::new();
    let mut last = Instant::now();
    loop {
        thread::sleep(FRAME);
        let now = Instant::now();
        meter.update(level.take(), now - last);
        last = now;
        let mut screen = io::stdout();
        let drawn = write!(screen, "\r{}", meter.draw(METER_WIDTH)).and_then(|()| screen.flush());
        if drawn.is_err() {
            // Nobody is reading any more, for example after `| head`.
            return Ok(());
        }
        if let Some(problem) = problem() {
            println!();
            return Err(format!("Stopped listening: {problem}"));
        }
    }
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
