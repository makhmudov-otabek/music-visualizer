mod analysis;
mod beat;
mod capture;
mod motion;
mod signal;
mod theme;
mod ui;
mod visuals;

use std::{
    io,
    process::ExitCode,
    sync::{
        Arc,
        atomic::{AtomicU64, Ordering},
        mpsc,
    },
    thread,
    time::{Duration, Instant},
};

use ratatui::{
    DefaultTerminal,
    crossterm::event::{self, Event, KeyCode, KeyEventKind, KeyModifiers},
};
use rtrb::{Consumer, Producer, RingBuffer};

use analysis::Analyzer;
use beat::{Beat, BeatDetector};
use capture::Frame;
use motion::Motion;
use signal::{Drums, TestTone};
use visuals::Scene;

const USAGE: &str = "\
Shows the sound of your computer as moving pictures: the left channel on the left,
the right one on the right, low notes in the middle.

Keys:
  left, right     Change the picture
  up, down        Change the colors
  c               Calm: move less and more slowly, without a beat
  d               Show the delay between sound and picture
  q               Quit

Usage: music-visualizer [options]

  --list          List the audio outputs
  --device NAME   Listen to this output: its number in the list or part of its name
  --reduced-motion
                  Start calm
  --test-tone     Use a made-up sound (silent) instead of an audio output
  --test-beat BPM Use made-up drums (silent) with this tempo
  --help          Show this help";

const FRAME: Duration = Duration::from_micros(1_000_000 / 60);
/// An output that sent nothing for this long is silent, not just late.
const SILENT_AFTER: Duration = Duration::from_millis(100);
/// Sound that never gets louder than this counts as silence (-66 decibels).
const SILENCE: f32 = 0.0005;

#[derive(Debug, PartialEq)]
enum Command {
    Show { source: Source, calm: bool },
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

fn main() -> ExitCode {
    let result = match parse_args(std::env::args().skip(1)) {
        Ok(Command::Show { source, calm }) => match source {
            Source::Output(device) => listen(device.as_deref(), calm),
            Source::TestTone => play(TestTone::default(), "Test tone", calm),
            Source::TestBeat(tempo) => play(Drums::new(tempo), "Test beat", calm),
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
    let mut calm = false;
    while let Some(arg) = args.next() {
        match arg.as_str() {
            "--help" | "-h" => return Ok(Command::Help),
            "--list" => return Ok(Command::List),
            "--reduced-motion" => calm = true,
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
    Ok(Command::Show { source, calm })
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

fn listen(device: Option<&str>, calm: bool) -> Result<(), String> {
    let outputs = capture::outputs()?;
    let output = capture::choose(&outputs, device)?;
    let (mut writer, reader) = sound_queue(output.sample_rate());
    let (sender, problems) = mpsc::channel();

    // Listening ends when this is dropped, so it has to stay alive.
    let _stream = output.listen(move |frames, age| writer.send(frames, age), sender)?;
    show(reader, &output.name, calm, || problems.try_recv().ok())
}

/// Makes sound at the speed a real device would.
fn play(
    mut sound: impl Iterator<Item = Frame> + Send + 'static,
    name: &str,
    calm: bool,
) -> Result<(), String> {
    let (mut writer, reader) = sound_queue(signal::SAMPLE_RATE);
    thread::spawn(move || {
        const BLOCK: usize = 480;
        let mut frames = [[0.0; 2]; BLOCK];
        let mut next = Instant::now();
        while !writer.queue.is_abandoned() {
            frames.fill_with(|| sound.next().unwrap_or_default());
            writer.send(&frames, Duration::ZERO);
            next += Duration::from_secs(1) * BLOCK as u32 / signal::SAMPLE_RATE;
            thread::sleep(next.saturating_duration_since(Instant::now()));
        }
    });
    show(reader, name, calm, || None)
}

/// Carries sound from the audio thread to the drawing thread without either ever
/// waiting for the other. It holds one second of sound.
fn sound_queue(sample_rate: u32) -> (SoundWriter, SoundReader) {
    let (writer, reader) = RingBuffer::new(sample_rate as usize);
    let clock = Clock {
        start: Instant::now(),
        played: Arc::default(),
    };
    let writer = SoundWriter {
        queue: writer,
        clock: clock.clone(),
    };
    let reader = SoundReader {
        queue: reader,
        clock,
        sample_rate,
    };
    (writer, reader)
}

struct SoundWriter {
    queue: Producer<Frame>,
    clock: Clock,
}

struct SoundReader {
    queue: Consumer<Frame>,
    clock: Clock,
    sample_rate: u32,
}

impl SoundWriter {
    /// Runs on the audio thread. If the drawing is stuck, new sound is dropped.
    fn send(&mut self, frames: &[Frame], age: Duration) {
        let _ = self.queue.push_partial_slice(frames);
        self.clock.sound_was_played(age);
    }
}

/// Remembers when the newest sound was played.
#[derive(Clone)]
struct Clock {
    start: Instant,
    /// Microseconds after `start`. A plain number can be shared without locks.
    played: Arc<AtomicU64>,
}

impl Clock {
    fn sound_was_played(&self, ago: Duration) {
        let played = self.start.elapsed().saturating_sub(ago);
        self.played
            .store(played.as_micros() as u64, Ordering::Relaxed);
    }

    fn since_played(&self) -> Duration {
        let played = Duration::from_micros(self.played.load(Ordering::Relaxed));
        self.start.elapsed().saturating_sub(played)
    }
}

fn show(
    reader: SoundReader,
    source: &str,
    calm: bool,
    problem: impl Fn() -> Option<String>,
) -> Result<(), String> {
    // `init` switches to a full-screen view and also restores the terminal on a panic.
    let mut terminal = ratatui::init();
    let result = run(&mut terminal, reader, source, calm, problem);
    // Restore before returning, so an error is printed to a normal terminal.
    ratatui::restore();
    result
}

/// The main loop: take in new sound, analyze it, draw it, 60 times a second.
fn run(
    terminal: &mut DefaultTerminal,
    mut reader: SoundReader,
    source: &str,
    mut calm: bool,
    problem: impl Fn() -> Option<String>,
) -> Result<(), String> {
    let failed = |error: io::Error| error.to_string();
    let mut channels = [(); 2].map(|()| Analyzer::new(reader.sample_rate));
    let mut beats = BeatDetector::new(reader.sample_rate);
    let mut motion = Motion::default();
    let mut frames = vec![[0.0; 2]; reader.sample_rate as usize];
    let mut last_frame = Instant::now();
    // When sound last arrived, and when it was last loud enough to hear.
    let (mut last_sound, mut last_loud) = (last_frame, last_frame);
    let mut visuals = visuals::all();
    let mut themes = theme::all();
    let (mut visual, mut theme) = (0, 0);
    let mut show_delay = false;
    let mut delay = Duration::ZERO;
    loop {
        let now = Instant::now();
        let passed = now - last_frame;
        last_frame = now;

        // Read before taking the sound: anything that arrives in between is newer.
        let waited = reader.clock.since_played();
        let (new, _) = reader.queue.pop_partial_slice(&mut frames);
        if !new.is_empty() {
            for (side, analyzer) in channels.iter_mut().enumerate() {
                analyzer.hear(new.iter().map(|frame| frame[side]));
            }
            beats.hear(new.iter().map(|[left, right]| (left + right) / 2.0));
            last_sound = now;
            if new.iter().flatten().any(|sample| sample.abs() > SILENCE) {
                last_loud = now;
            }
        } else if now - last_sound > SILENT_AFTER {
            for analyzer in &mut channels {
                analyzer.hear_silence(passed);
            }
            beats.hear_silence(passed);
        }

        let visual_now = visuals[visual].as_mut();
        let [area, _] = ui::areas(terminal.size().map_err(failed)?.into());
        let count = visual_now.bars_per_side(area);
        let [left, right] = channels.each_mut().map(|channel| channel.strengths(count));
        let mut beat = beats.update(passed);
        if calm {
            // The tempo is still shown, but nothing moves with it.
            beat = Beat { pulse: 0.0, ..beat };
        }
        motion.set_calm(calm);
        let scene = Scene {
            motion: motion.update([&left, &right], now - last_loud > SILENT_AFTER, passed),
            sound: channels.each_ref().map(Analyzer::recent),
            beat,
            theme: &themes[theme],
            calm,
            passed,
        };
        let shown_delay = show_delay.then_some(delay);
        terminal
            .draw(|frame| ui::draw(frame, visual_now, &scene, source, shown_delay))
            .map_err(failed)?;
        // Averaged over about a second, so the number can be read.
        delay = delay.mul_f32(0.98) + (waited + now.elapsed()).mul_f32(0.02);

        if let Some(problem) = problem() {
            return Err(format!("Stopped listening: {problem}"));
        }
        match wait_for_key(now + FRAME).map_err(failed)? {
            Some(Key::Quit) => return Ok(()),
            Some(Key::Delay) => show_delay = !show_delay,
            Some(Key::Calm) => calm = !calm,
            Some(Key::Visual(step)) => visual = turn(visual, step, visuals.len()),
            Some(Key::Theme(step)) => {
                // The desktop may have changed its colors in the meantime.
                themes = theme::all();
                theme = turn(theme, step, themes.len());
            }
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

/// Goes from one of `count` things to another. After the last one comes the first.
fn turn(from: usize, step: isize, count: usize) -> usize {
    from.wrapping_add_signed(step + count as isize) % count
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
    fn the_clock_knows_how_old_the_newest_sound_is() {
        let (mut writer, mut reader) = sound_queue(48_000);
        thread::sleep(Duration::from_millis(30));
        writer.send(&[[0.5, -0.5]; 3], Duration::from_millis(20));
        let age = reader.clock.since_played();
        assert!(age >= Duration::from_millis(20) && age < Duration::from_millis(500));
        assert_eq!(reader.queue.pop(), Ok([0.5, -0.5]));
    }

    /// Hears a sudden tone the way it arrives from a device, and returns after how
    /// many milliseconds of it the bars have come most of the way up.
    fn reaction(frequency: f32) -> usize {
        const MILLISECOND: usize = 48;
        let mut analyzer = Analyzer::new(48_000);
        let mut motion = Motion::default();
        let wave = |i: usize| 0.3 * (std::f32::consts::TAU * frequency * i as f32 / 48_000.0).sin();
        let mut frame = |samples: Vec<f32>| {
            let passed = Duration::from_millis((samples.len() / MILLISECOND) as u64);
            analyzer.hear(samples.into_iter());
            let bars = analyzer.strengths(20);
            let bars = motion.update([&bars, &bars], false, passed);
            let heights = bars.bars().iter().map(|bar| bar.height);
            heights.fold(0.0, f32::max)
        };
        // The gain already knows the song.
        for start in 0..100 {
            frame(
                (0..16 * MILLISECOND)
                    .map(|i| wave(start * 16 * MILLISECOND + i))
                    .collect(),
            );
        }
        for _ in 0..100 {
            frame(vec![0.0; 16 * MILLISECOND]);
        }
        (1..200)
            .find(|time| {
                frame(
                    (0..MILLISECOND)
                        .map(|i| wave(time * MILLISECOND + i))
                        .collect(),
                ) > 0.7
            })
            .unwrap()
    }

    #[test]
    fn bars_react_to_a_sudden_sound_in_time() {
        let times = [60.0, 200.0, 1_000.0, 5_000.0].map(reaction);
        println!("milliseconds: {times:?}");
        // Capturing and drawing take about 20 more, and the total should stay below 50.
        assert!(times[0] <= 25 && times[1] <= 25, "{times:?}");
        assert!(times[2] <= 20 && times[3] <= 20, "{times:?}");
    }

    #[test]
    fn choices_go_around() {
        assert_eq!(turn(0, 1, 5), 1);
        assert_eq!(turn(4, 1, 5), 0);
        assert_eq!(turn(0, -1, 5), 4);
        // The list may have become shorter.
        assert_eq!(turn(3, 1, 3), 1);
    }

    #[test]
    fn reads_options() {
        let show = |source, calm| Ok(Command::Show { source, calm });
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
        assert!(parse(&["--loud"]).is_err());
    }
}
