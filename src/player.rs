//! Takes in the sound and gets it ready to be drawn, in the terminal or in a window.

use std::{
    sync::{
        Arc,
        atomic::{AtomicU64, Ordering},
        mpsc::Receiver,
    },
    time::{Duration, Instant},
};

use rtrb::{Consumer, Producer, RingBuffer};

use crate::{
    analysis::Analyzer,
    beat::{Beat, BeatDetector},
    capture::Frame,
    config::{Config, find},
    motion::Motion,
    song::Song,
    theme::{self, Theme},
    visuals::Scene,
};

/// An output that sent nothing for this long is silent, not just late.
const SILENT_AFTER: Duration = Duration::from_millis(100);
/// Sound that never gets louder than this counts as silence (-66 decibels).
const SILENCE: f32 = 0.0005;
/// After this much silence, only the slow idle wave is left to see.
const RESTS_AFTER: Duration = Duration::from_secs(5);
/// The time from picture to picture while resting, which is enough for a slow wave.
pub const REST: Duration = Duration::from_millis(33);
/// How often to check while resting whether there is sound again.
pub const REST_CHECK: Duration = Duration::from_millis(8);
/// How long the colors take to change to those of the next song.
const FADE: Duration = Duration::from_millis(1500);

/// Tells the player where its sound comes from.
pub enum News {
    Listening {
        reader: SoundReader,
        name: String,
    },
    /// The output with this name is gone, but may come back.
    Waiting(String),
}

pub struct Player {
    pub calm: bool,
    news: Receiver<News>,
    /// Nothing is there to read while waiting for an output.
    reader: Option<SoundReader>,
    source: String,
    sample_rate: u32,
    channels: [Analyzer; 2],
    beats: BeatDetector,
    motion: Motion,
    themes: Vec<Theme>,
    theme: usize,
    /// Nothing if songs aren't followed. Otherwise the first theme is the cover's.
    songs: Option<Receiver<Option<Song>>>,
    song: Option<Song>,
    /// What the cover's theme changes from and to, and how much of `FADE` is over.
    fade: (Theme, Theme, f32),
    /// Room for new sound.
    frames: Vec<Frame>,
    last_frame: Instant,
    /// When sound last arrived, and when it was last loud enough to hear.
    last_sound: Instant,
    last_loud: Instant,
    /// How old the newest sound was when it was taken in.
    waited: Duration,
    delay: Duration,
}

impl Player {
    /// `songs` tells which song is playing.
    pub fn new(
        news: Receiver<News>,
        songs: Option<Receiver<Option<Song>>>,
        config: &Config,
    ) -> Self {
        const USUAL_RATE: u32 = 48_000;
        let now = Instant::now();
        let mut themes = theme::all();
        let cover = themes[0].with_cover(None);
        if songs.is_some() {
            themes.insert(0, cover.clone());
        }
        let names: Vec<&str> = themes.iter().map(|theme| theme.name).collect();
        let theme = config.colors.as_ref().and_then(|name| find(&names, name));
        Self {
            calm: config.reduced_motion,
            channels: [(); 2].map(|()| Analyzer::new(USUAL_RATE)),
            beats: BeatDetector::new(USUAL_RATE),
            motion: Motion::new(config.sensitivity),
            // The wanted one may be from a desktop that isn't there.
            theme: theme.unwrap_or(0),
            themes,
            songs,
            song: None,
            fade: (cover.clone(), cover, 1.0),
            frames: vec![[0.0; 2]; USUAL_RATE as usize],
            last_frame: now,
            last_sound: now,
            last_loud: now,
            waited: Duration::ZERO,
            delay: Duration::ZERO,
            news,
            reader: None,
            source: String::new(),
            sample_rate: USUAL_RATE,
        }
    }

    /// Changes to another output if there is one.
    fn read_news(&mut self) {
        for news in self.news.try_iter() {
            match news {
                News::Listening { reader, name } => {
                    if reader.sample_rate != self.sample_rate {
                        self.sample_rate = reader.sample_rate;
                        self.channels = [(); 2].map(|()| Analyzer::new(self.sample_rate));
                        self.beats = BeatDetector::new(self.sample_rate);
                        self.frames = vec![[0.0; 2]; self.sample_rate as usize];
                    }
                    self.reader = Some(reader);
                    self.source = name;
                }
                News::Waiting(name) => {
                    self.reader = None;
                    self.source = format!("Waiting for {name}");
                }
            }
        }
    }

    /// The song that is playing, if it is known.
    pub fn song(&self) -> Option<&Song> {
        self.song.as_ref()
    }

    /// Takes the song and its colors from the players.
    fn read_songs(&mut self, passed: Duration) {
        let Some(songs) = &self.songs else {
            return;
        };
        if let Some(song) = songs.try_iter().last() {
            self.song = song;
            self.fade_to_cover();
        }
        let (from, to, over) = &mut self.fade;
        *over = (*over + passed.as_secs_f32() / FADE.as_secs_f32()).min(1.0);
        self.themes[0] = from.toward(to, *over);
    }

    /// Starts to change the cover's theme to the colors of the current song.
    fn fade_to_cover(&mut self) {
        let cover = self.song.as_ref().and_then(|song| song.cover.as_ref());
        let cover = cover.map(|cover| cover.colors);
        let to = self.themes[1].with_cover(cover);
        if to != self.fade.1 {
            self.fade = (self.themes[0].clone(), to, 0.0);
        }
    }

    /// Takes in new sound and analyzes it. `bars` is the number for each channel.
    pub fn listen(&mut self, bars: usize) -> Scene<'_> {
        self.read_news();
        let now = Instant::now();
        let passed = now - self.last_frame;
        self.last_frame = now;
        self.read_songs(passed);

        let mut new: &[Frame] = &[];
        if let Some(reader) = &mut self.reader {
            // Read before taking the sound: anything that arrives in between is newer.
            self.waited = reader.clock.since_played();
            (new, _) = reader.queue.pop_partial_slice(&mut self.frames);
        }
        if !new.is_empty() {
            for (side, analyzer) in self.channels.iter_mut().enumerate() {
                analyzer.hear(new.iter().map(|frame| frame[side]));
            }
            self.beats
                .hear(new.iter().map(|[left, right]| (left + right) / 2.0));
            self.last_sound = now;
            if is_loud(new) {
                self.last_loud = now;
            }
        } else if now - self.last_sound > SILENT_AFTER {
            for analyzer in &mut self.channels {
                analyzer.hear_silence(passed);
            }
            self.beats.hear_silence(passed);
        }

        let mut beat = self.beats.update(passed);
        if self.calm {
            // The tempo is still shown, but nothing moves with it.
            beat = Beat { pulse: 0.0, ..beat };
        }
        let [left, right] = self.channels.each_mut().map(|c| c.strengths(bars));
        let silent = now - self.last_loud > SILENT_AFTER;
        self.motion.set_calm(self.calm);
        Scene {
            source: &self.source,
            song: self.song.as_ref(),
            motion: self.motion.update([&left, &right], silent, passed),
            sound: self.channels.each_ref().map(Analyzer::recent),
            beat,
            theme: &self.themes[self.theme],
            calm: self.calm,
            passed,
        }
    }

    /// Whether nothing plays, so that fewer pictures are enough. It is false as soon as
    /// new sound arrives, even if that wasn't taken in yet.
    pub fn can_rest(&mut self) -> bool {
        let fading = self.songs.is_some() && self.fade.2 < 1.0;
        self.last_loud.elapsed() > RESTS_AFTER
            && !fading
            && !self.reader.as_mut().is_some_and(SoundReader::has_sound)
    }

    /// Must be called when the last scene is on the screen, to measure the delay.
    pub fn shown(&mut self) {
        // Averaged over about a second, so the number can be read.
        let delay = self.waited + self.last_frame.elapsed();
        self.delay = self.delay.mul_f32(0.98) + delay.mul_f32(0.02);
    }

    /// The time from sound to picture.
    pub fn delay(&self) -> Duration {
        self.delay
    }

    /// Goes this many themes further.
    pub fn change_theme(&mut self, step: isize) {
        // The desktop may have changed its colors in the meantime.
        let mut themes = theme::all();
        if self.songs.is_some() {
            themes.insert(0, self.themes[0].clone());
        }
        self.themes = themes;
        if self.songs.is_some() {
            self.fade_to_cover();
        }
        self.theme = turn(self.theme, step, self.themes.len());
    }
}

/// Whether there is anything to hear.
fn is_loud(frames: &[Frame]) -> bool {
    frames.iter().flatten().any(|sample| sample.abs() > SILENCE)
}

/// Goes from one of `count` things to another. After the last one comes the first.
pub fn turn(from: usize, step: isize, count: usize) -> usize {
    from.wrapping_add_signed(step + count as isize) % count
}

/// Carries sound from the audio thread to the drawing thread without either ever
/// waiting for the other. It holds one second of sound.
pub fn sound_queue(sample_rate: u32) -> (SoundWriter, SoundReader) {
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

pub struct SoundWriter {
    queue: Producer<Frame>,
    clock: Clock,
}

pub struct SoundReader {
    queue: Consumer<Frame>,
    clock: Clock,
    sample_rate: u32,
}

impl SoundWriter {
    /// Runs on the audio thread. If the drawing is stuck, new sound is dropped.
    pub fn send(&mut self, frames: &[Frame], age: Duration) {
        let _ = self.queue.push_partial_slice(frames);
        self.clock.sound_was_played(age);
    }

    /// Whether somebody still takes the sound out of the queue.
    pub fn is_heard(&self) -> bool {
        !self.queue.is_abandoned()
    }
}

impl SoundReader {
    /// Whether anything can be heard in the waiting sound. It is left in the queue.
    fn has_sound(&mut self) -> bool {
        let waiting = self.queue.slots();
        self.queue.read_chunk(waiting).is_ok_and(|chunk| {
            let (first, second) = chunk.as_slices();
            is_loud(first) || is_loud(second)
        })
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

#[cfg(test)]
mod tests {
    use std::{sync::mpsc, thread};

    use super::*;

    #[test]
    fn the_clock_knows_how_old_the_newest_sound_is() {
        let (mut writer, mut reader) = sound_queue(48_000);
        thread::sleep(Duration::from_millis(30));
        writer.send(&[[0.5, -0.5]; 3], Duration::from_millis(20));
        let age = reader.clock.since_played();
        assert!(age >= Duration::from_millis(20) && age < Duration::from_millis(500));
        assert_eq!(reader.queue.pop(), Ok([0.5, -0.5]));
    }

    #[test]
    fn changes_to_another_output_while_running() {
        let (news, receiver) = mpsc::channel();
        let mut player = Player::new(receiver, None, &Config::default());
        assert_eq!(player.listen(4).source, "");
        for (rate, name) in [(48_000, "Speakers"), (44_100, "Headset")] {
            let (mut writer, reader) = sound_queue(rate);
            let name = name.to_string();
            let listening = News::Listening {
                reader,
                name: name.clone(),
            };
            news.send(listening).unwrap();
            writer.send(&[[0.5, 0.5]; 4_800], Duration::ZERO);
            let scene = player.listen(4);
            assert_eq!(scene.source, name);
            assert_eq!(scene.sound[0].last(), Some(&0.5));
            assert_eq!(player.sample_rate, rate);
        }
        news.send(News::Waiting("Headset".into())).unwrap();
        assert_eq!(player.listen(4).source, "Waiting for Headset");
        assert!(player.reader.is_none());
    }

    #[test]
    fn rests_in_silence_until_there_is_sound() {
        let (news, receiver) = mpsc::channel();
        let mut player = Player::new(receiver, None, &Config::default());
        let (mut writer, reader) = sound_queue(48_000);
        let name = "Speakers".to_string();
        news.send(News::Listening { reader, name }).unwrap();
        player.listen(4);
        assert!(!player.can_rest(), "a short pause");
        player.last_loud -= RESTS_AFTER;
        assert!(player.can_rest());
        writer.send(&[[0.0, 0.0001]; 480], Duration::ZERO);
        assert!(player.can_rest(), "too faint to hear");
        writer.send(&[[0.0, 0.1]; 480], Duration::ZERO);
        assert!(!player.can_rest());
        // Looking at the sound didn't take it away.
        assert_eq!(player.listen(4).sound[1].last(), Some(&0.1));
        assert!(!player.can_rest());
    }

    #[test]
    fn the_colors_change_slowly_to_those_of_the_song() {
        let (_news, news) = mpsc::channel();
        let (sender, songs) = mpsc::channel();
        let mut player = Player::new(news, Some(songs), &Config::default());
        let red = |player: &mut Player, milliseconds| {
            player.last_frame -= Duration::from_millis(milliseconds);
            let scene = player.listen(4);
            assert_eq!(scene.theme.name, theme::COVER);
            match scene.theme.color(0.0, 1.0) {
                ratatui::style::Color::Rgb(red, _, _) => i32::from(red),
                other => panic!("{other:?}"),
            }
        };
        let own = red(&mut player, 0);
        let song = Song {
            title: "Yor".into(),
            artist: String::new(),
            cover: Some(crate::song::Cover::plain([255, 30, 30])),
        };
        sender.send(Some(song.clone())).unwrap();
        assert!((red(&mut player, 0) - own).abs() < 5);
        assert_eq!(player.song(), Some(&song));
        let half = red(&mut player, 750);
        let whole = red(&mut player, 1_000);
        assert!(own + 30 < half && half + 30 < whole, "{own} {half} {whole}");
        // Other themes don't care.
        player.change_theme(1);
        assert_ne!(player.listen(4).theme.name, theme::COVER);
        player.change_theme(-1);
        assert!((red(&mut player, 0) - whole).abs() < 5);
        // Nothing plays anymore.
        sender.send(None).unwrap();
        red(&mut player, 0);
        assert!((red(&mut player, 2_000) - own).abs() < 5);
        assert_eq!(player.song(), None);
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
}
