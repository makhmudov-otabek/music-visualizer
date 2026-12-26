//! The secret part of the address. It is kept, so that a phone finds the computer again
//! the next time.

use std::{
    fs::{self, OpenOptions},
    io::{self, Write},
    path::{Path, PathBuf},
};

use directories::ProjectDirs;

const LETTERS: &[u8; 32] = b"abcdefghijkmnpqrstuvwxyz23456789";
const LENGTH: usize = 16;

pub fn default_path() -> Option<PathBuf> {
    let dirs = ProjectDirs::from("", "", "music-visualizer")?;
    let folder = dirs.state_dir().unwrap_or(dirs.data_local_dir());
    Some(folder.join("phone-secret"))
}

/// The one from the last time, or a new one.
pub fn load(path: Option<&Path>) -> Result<String, String> {
    if let Some(text) = path.and_then(|path| fs::read_to_string(path).ok()) {
        let text = text.trim();
        // Anything else would be easier to guess.
        if text.len() == LENGTH && text.bytes().all(|letter| LETTERS.contains(&letter)) {
            return Ok(text.into());
        }
    }
    let secret = new()?;
    if let Some(path) = path {
        // If it can't be kept, it still works until the program ends.
        let _ = keep(path, &secret);
    }
    Ok(secret)
}

/// A new one, which is also used the next time.
pub fn renew(path: Option<&Path>) -> Result<String, String> {
    let secret = new()?;
    if let Some(path) = path {
        keep(path, &secret).map_err(|error| format!("Can't write {}: {error}", path.display()))?;
    }
    Ok(secret)
}

/// 80 random bits in letters that are easy to type.
fn new() -> Result<String, String> {
    let mut bytes = [0; LENGTH];
    getrandom::fill(&mut bytes).map_err(|error| format!("No random numbers: {error}"))?;
    let letters = bytes.map(|byte| char::from(LETTERS[usize::from(byte % 32)]));
    Ok(letters.iter().collect())
}

/// Other users of this computer can't read it.
fn keep(path: &Path, secret: &str) -> io::Result<()> {
    if let Some(folder) = path.parent() {
        fs::create_dir_all(folder)?;
    }
    let mut options = OpenOptions::new();
    options.write(true).create(true).truncate(true);
    #[cfg(unix)]
    std::os::unix::fs::OpenOptionsExt::mode(&mut options, 0o600);
    options.open(path)?.write_all(secret.as_bytes())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn stays_the_same_until_it_is_renewed() {
        let folder = std::env::temp_dir().join(format!("mv secret {}", std::process::id()));
        let path = folder.join("state/phone-secret");
        let first = load(Some(&path)).unwrap();
        assert_eq!(first.len(), LENGTH);
        assert_eq!(load(Some(&path)).unwrap(), first);
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            let mode = fs::metadata(&path).unwrap().permissions().mode();
            assert_eq!(mode & 0o777, 0o600);
        }
        let second = renew(Some(&path)).unwrap();
        assert_ne!(first, second);
        assert_eq!(load(Some(&path)).unwrap(), second);
        for weak in ["", "abc", "aaaaaaaaaaaaaaa/", "AAAAAAAAAAAAAAAA"] {
            fs::write(&path, weak).unwrap();
            assert_ne!(load(Some(&path)).unwrap(), weak);
        }
        assert_ne!(load(None).unwrap(), load(None).unwrap());
        fs::remove_dir_all(folder).unwrap();
    }
}
