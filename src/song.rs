//! The song that is playing now.

use std::sync::mpsc::Receiver;

use crate::color::Rgb;

#[derive(Clone, Debug, PartialEq)]
#[cfg_attr(not(target_os = "linux"), allow(dead_code))]
pub struct Song {
    pub title: String,
    /// Empty if it isn't known.
    pub artist: String,
    /// The colors of its cover, from dark to light.
    pub cover: Option<[Rgb; 3]>,
}

/// Tells which song is playing each time that changes. Only Linux has one way to ask
/// all players.
pub fn follow() -> Option<Receiver<Option<Song>>> {
    #[cfg(target_os = "linux")]
    return Some(crate::mpris::follow());
    #[cfg(not(target_os = "linux"))]
    None
}
