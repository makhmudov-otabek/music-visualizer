//! Keeps listening while audio outputs come and go, for example headphones.

use std::{
    sync::mpsc::{self, Receiver, RecvTimeoutError, Sender},
    thread,
    time::Duration,
};

use cpal::{DeviceId, Stream};

use crate::{
    capture::{self, Outputs, Target},
    player::{News, sound_queue},
};

/// How often it looks for a change.
const EVERY: Duration = Duration::from_secs(1);

/// Listens to the wanted output, or to the one that the system uses. Fails if that
/// doesn't work at the start. Later problems only mean waiting for a better time.
pub fn follow(wanted: Option<String>) -> Result<Receiver<News>, String> {
    let (news, receiver) = mpsc::channel();
    let (started, start) = mpsc::channel();
    // Some systems want an audio stream to stay on the thread that made it.
    thread::spawn(move || {
        let outputs = match Outputs::new() {
            Ok(outputs) => outputs,
            Err(problem) => return drop(started.send(Err(problem))),
        };
        let first = outputs
            .target(wanted.as_deref())
            .and_then(|target| Ear::open(&outputs, &target, &news).map(|ear| (target, ear)));
        match first {
            Ok((target, ear)) => {
                let _ = started.send(Ok(()));
                keep_listening(outputs, &target, ear, &news);
            }
            Err(problem) => drop(started.send(Err(problem))),
        }
    });
    start
        .recv()
        .unwrap_or_else(|_| Err("Listening stopped right away.".into()))
        .map(|()| receiver)
}

/// Runs until the program ends.
fn keep_listening(mut outputs: Outputs, target: &Target, ear: Ear, news: &Sender<News>) {
    let mut ear = Some(ear);
    loop {
        let broken = match &ear {
            // Wakes up early if there is a problem.
            Some(ear) => match ear.problems.recv_timeout(EVERY) {
                Err(RecvTimeoutError::Timeout) => outputs.id(target) != ear.meant,
                Ok(_) | Err(RecvTimeoutError::Disconnected) => true,
            },
            None => {
                thread::sleep(EVERY);
                true
            }
        };
        if !broken {
            continue;
        }
        let was_listening = ear.take().is_some();
        // The connection to the sound system may be what broke.
        if let Ok(new) = Outputs::new() {
            outputs = new;
        }
        ear = Ear::open(&outputs, target, news).ok();
        if ear.is_none()
            && was_listening
            && news.send(News::Waiting(target.name().to_string())).is_err()
        {
            return;
        }
    }
}

/// Listens to one output until it is dropped.
struct Ear {
    /// What the target meant when this was opened. It may be nothing, and then any
    /// output was taken.
    meant: Option<DeviceId>,
    problems: Receiver<String>,
    _stream: Stream,
}

impl Ear {
    fn open(outputs: &Outputs, target: &Target, news: &Sender<News>) -> Result<Self, String> {
        let meant = outputs.id(target);
        let output = outputs.open(target)?;
        let (mut writer, reader) = sound_queue(output.sample_rate());
        let (sender, problems) = mpsc::channel();
        let stream = output.listen(move |frames, age| writer.send(frames, age), sender)?;
        let name = output.name.clone();
        let _ = news.send(News::Listening { reader, name });
        Ok(Self {
            meant,
            problems,
            _stream: stream,
        })
    }
}

/// The names of all outputs, and whether the system uses them.
pub fn list() -> Result<Vec<(String, bool)>, String> {
    let outputs = Outputs::new()?.all()?;
    Ok(outputs
        .into_iter()
        .map(
            |capture::Output {
                 name, is_default, ..
             }| (name, is_default),
        )
        .collect())
}
