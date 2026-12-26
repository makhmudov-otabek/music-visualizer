//! Asks the music players which song they play. On Linux, nearly all of them answer in
//! the same way, called MPRIS, over D-Bus.

use std::{
    collections::HashMap,
    sync::mpsc::{self, Receiver, Sender},
    thread,
    time::Duration,
};

use zbus::{Connection, OwnedVariant, block_on, connection};

use crate::{cover, song::Song};

/// How often the players are asked.
const EVERY: Duration = Duration::from_secs(1);
/// A player that doesn't answer in this time is left out.
const PATIENCE: Duration = Duration::from_millis(500);
const NAMES: &str = "org.mpris.MediaPlayer2.";
/// Repeats what other players say.
const REPEATER: &str = "org.mpris.MediaPlayer2.playerctld";

type Answer = HashMap<String, OwnedVariant>;

/// Tells which song is playing each time that changes, until nobody listens.
pub fn follow() -> Receiver<Option<Song>> {
    let (songs, receiver) = mpsc::channel();
    thread::spawn(move || {
        while songs.send(None).is_ok() {
            if let Ok(connection) = connect() {
                watch(&connection, &songs);
            }
            // The connection is gone, or there is none on this computer.
            thread::sleep(5 * EVERY);
        }
    });
    receiver
}

fn connect() -> zbus::Result<Connection> {
    block_on(
        connection::Builder::session()
            .method_timeout(PATIENCE)
            .build(),
    )
}

/// Returns when the connection breaks or nobody listens anymore.
fn watch(connection: &Connection, songs: &Sender<Option<Song>>) {
    let mut turns = Turns::default();
    let mut covers = Covers::new();
    let mut last = None;
    while let Ok(players) = block_on(ask(connection)) {
        let song = turns.choose(players).map(|track| Song {
            cover: covers.cover(&track, cover::read),
            title: track.title,
            artist: track.artist,
        });
        if song != last {
            if songs.send(song.clone()).is_err() {
                return;
            }
            last = song;
        }
        thread::sleep(EVERY);
    }
}

/// What all players say.
async fn ask(connection: &Connection) -> zbus::Result<Vec<(String, Track)>> {
    let bus = "org.freedesktop.DBus";
    let names = connection
        .call_method(
            Some(bus),
            "/org/freedesktop/DBus",
            Some(bus),
            "ListNames",
            &(),
        )
        .await?;
    let names: Vec<String> = names.body().deserialize()?;
    let mut players = Vec::new();
    for name in names {
        if !name.starts_with(NAMES) || name == REPEATER {
            continue;
        }
        let answer = connection
            .call_method(
                Some(name.as_str()),
                "/org/mpris/MediaPlayer2",
                Some("org.freedesktop.DBus.Properties"),
                "GetAll",
                &("org.mpris.MediaPlayer2.Player"),
            )
            .await;
        // It may have been closed a moment ago, or be stuck.
        if let Ok(answer) = answer
            && let Ok(answer) = answer.body().deserialize::<Answer>()
            && let Some(track) = Track::read(answer)
        {
            players.push((name, track));
        }
    }
    Ok(players)
}

#[derive(Clone, Debug, Default, PartialEq)]
struct Track {
    playing: bool,
    title: String,
    artist: String,
    cover: Option<String>,
}

impl Track {
    /// Nothing if the player is stopped or doesn't know what it plays.
    fn read(mut answer: Answer) -> Option<Self> {
        let status = String::try_from(answer.remove("PlaybackStatus")?).ok()?;
        let mut about = Answer::try_from(answer.remove("Metadata")?).ok()?;
        let mut text = |name| String::try_from(about.remove(name)?).ok();
        let title = clean(&text("xesam:title")?);
        let cover = text("mpris:artUrl").filter(|address| !address.is_empty());
        let artists = about.remove("xesam:artist");
        let artists = artists.and_then(|artists| Vec::<String>::try_from(artists).ok());
        let track = Self {
            playing: status == "Playing",
            title,
            artist: clean(&artists.unwrap_or_default().join(", ")),
            cover,
        };
        (status != "Stopped" && !track.title.is_empty()).then_some(track)
    }
}

/// One line without anything that could confuse a terminal.
fn clean(text: &str) -> String {
    let words = text.split(|c: char| c.is_whitespace() || c.is_control());
    let words: Vec<&str> = words.filter(|word| !word.is_empty()).collect();
    words.join(" ").chars().take(200).collect()
}

/// Remembers in which order the players started.
#[derive(Default)]
struct Turns {
    /// When each player last started, and whether it still plays.
    started: HashMap<String, (u64, bool)>,
    now: u64,
}

impl Turns {
    /// The one that started last. A paused one counts only if none is playing.
    fn choose(&mut self, players: Vec<(String, Track)>) -> Option<Track> {
        self.now += 1;
        self.started
            .retain(|name, _| players.iter().any(|(other, _)| other == name));
        for (name, track) in &players {
            let (start, playing) = self.started.entry(name.clone()).or_default();
            if track.playing && !*playing {
                *start = self.now;
            }
            *playing = track.playing;
        }
        let best = players
            .into_iter()
            .max_by_key(|(name, track)| (track.playing, self.started[name].0));
        best.map(|(_, track)| track)
    }
}

/// Remembers the current cover.
struct Covers<Cover> {
    track: Track,
    cover: Option<Cover>,
    found: bool,
    tries: u32,
}

impl<Cover: Clone> Covers<Cover> {
    fn new() -> Self {
        Self {
            track: Track::default(),
            cover: None,
            found: false,
            tries: 0,
        }
    }

    /// `read` gets the cover at an address.
    fn cover(&mut self, track: &Track, read: impl Fn(&str) -> Option<Cover>) -> Option<Cover> {
        // Many players tell the title first and have the cover a moment later. Until
        // then, the old one stays.
        const TRIES: u32 = 4;
        let track = Track {
            playing: true,
            ..track.clone()
        };
        if track != self.track {
            self.track = track;
            (self.found, self.tries) = (false, 0);
        }
        if !self.found && self.tries < TRIES {
            self.tries += 1;
            let cover = self.track.cover.as_deref().and_then(read);
            self.found = cover.is_some();
            if self.found || self.tries == TRIES {
                self.cover = cover;
            }
        }
        self.cover.clone()
    }
}

#[cfg(test)]
mod tests {
    use zbus::Variant;

    use super::*;

    fn answer(status: &str, title: &str) -> Answer {
        let value = |value: Variant<'_>| value.try_to_owned().unwrap();
        let about: Answer = [
            ("xesam:title", value(Variant::new(title))),
            ("xesam:artist", value(Variant::new(vec!["A", "B"]))),
            ("mpris:artUrl", value(Variant::new("file:///a.png"))),
            ("mpris:length", value(Variant::new(5_i64))),
        ]
        .map(|(name, value)| (name.to_string(), value))
        .into();
        [
            ("PlaybackStatus".to_string(), value(Variant::new(status))),
            ("Metadata".to_string(), about.into()),
        ]
        .into()
    }

    fn track(playing: bool, title: &str) -> Track {
        Track {
            playing,
            title: title.into(),
            ..Track::default()
        }
    }

    #[test]
    fn reads_what_a_player_says() {
        let track = Track::read(answer("Playing", " Yor\n\u{1b}[31m yor ")).unwrap();
        assert!(track.playing);
        assert_eq!(track.title, "Yor [31m yor");
        assert_eq!(track.artist, "A, B");
        assert_eq!(track.cover.as_deref(), Some("file:///a.png"));
        assert!(!Track::read(answer("Paused", "Yor")).unwrap().playing);
        assert_eq!(Track::read(answer("Stopped", "Yor")), None);
        assert_eq!(Track::read(answer("Playing", " ")), None);
        assert_eq!(Track::read(Answer::new()), None);
    }

    #[test]
    fn the_player_that_started_last_counts() {
        let mut turns = Turns::default();
        let mut choose = |players: &[(&str, bool)]| {
            let players = players
                .iter()
                .map(|(name, playing)| (name.to_string(), track(*playing, name)));
            turns.choose(players.collect()).map(|track| track.title)
        };
        assert_eq!(choose(&[]), None);
        assert_eq!(choose(&[("a", true), ("b", false)]).unwrap(), "a");
        assert_eq!(choose(&[("a", true), ("b", true)]).unwrap(), "b");
        assert_eq!(choose(&[("a", true), ("b", false)]).unwrap(), "a");
        // While all are paused, the last one stays.
        assert_eq!(choose(&[("a", false), ("b", false)]).unwrap(), "b");
        assert_eq!(choose(&[("a", false)]).unwrap(), "a");
    }

    #[test]
    fn the_cover_stays_until_the_next_one_is_there() {
        const RED: Option<&str> = Some("red");
        const BLUE: Option<&str> = Some("blue");
        let mut covers = Covers::new();
        let (first, second) = (track(true, "a"), track(true, "b"));
        let with_cover = |track: &Track| Track {
            cover: Some("file:///x".into()),
            ..track.clone()
        };
        assert_eq!(covers.cover(&with_cover(&first), |_| RED), RED);
        // It isn't read twice, not even when paused.
        let paused = Track {
            playing: false,
            ..with_cover(&first)
        };
        assert_eq!(covers.cover(&paused, |_| panic!()), RED);
        assert_eq!(covers.cover(&second, |_| BLUE), RED);
        assert_eq!(covers.cover(&with_cover(&second), |_| None), RED);
        assert_eq!(covers.cover(&with_cover(&second), |_| BLUE), BLUE);
        // A song without a cover.
        let seen: Vec<_> = (0..5).map(|_| covers.cover(&first, |_| BLUE)).collect();
        assert_eq!(seen, [BLUE, BLUE, BLUE, None, None]);
    }
}
