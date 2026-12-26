//! The song that is playing now.

use std::sync::{Arc, mpsc::Receiver};

use crate::color::Rgb;

#[derive(Clone, Debug, PartialEq)]
#[cfg_attr(not(target_os = "linux"), allow(dead_code))]
pub struct Song {
    pub title: String,
    /// Empty if it isn't known.
    pub artist: String,
    pub cover: Option<Arc<Cover>>,
}

// `Eq` lets two that are the same one be compared without looking at the picture.
#[derive(Debug, PartialEq, Eq)]
#[cfg_attr(not(target_os = "linux"), allow(dead_code))]
pub struct Cover {
    /// Three colors that stand for it, from dark to light.
    pub colors: [Rgb; 3],
    /// Red, green, blue and opaque values of a square picture.
    #[cfg(feature = "window")]
    pub picture: Vec<u8>,
    /// The same picture as a small JPEG file, for a phone.
    pub file: Arc<[u8]>,
}

impl Cover {
    /// The width and height of the picture.
    #[cfg_attr(not(any(target_os = "linux", feature = "window")), allow(dead_code))]
    pub const SIDE: u32 = 512;

    /// A cover in one color.
    #[cfg(test)]
    pub fn plain(color: Rgb) -> Arc<Self> {
        Arc::new(Self {
            colors: [color; 3],
            #[cfg(feature = "window")]
            picture: [color[0], color[1], color[2], 255].repeat((Self::SIDE * Self::SIDE) as usize),
            file: Arc::new([]),
        })
    }
}

/// Tells which song is playing each time that changes. Only Linux has one way to ask
/// all players.
pub fn follow() -> Option<Receiver<Option<Song>>> {
    #[cfg(target_os = "linux")]
    return Some(crate::mpris::follow());
    #[cfg(not(target_os = "linux"))]
    None
}
