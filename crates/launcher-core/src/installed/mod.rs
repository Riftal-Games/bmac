//! The game versions installed in `<data dir>/versions/`, by name only, newest first, and deleting one ([`delete`]).
//!
//! A version counts as installed when its folder is a real folder with a plain name and holds the manifest and
//! the arm64 game library ([`is_complete`]). `apk::extract` renames a folder into place only once every file is
//! written, so these two checks skip only folders made by hand or copied in half; downloading that version
//! replaces such a folder. Its `.extract-*` temp folders start with a dot, which no plain name does.

mod delete;
#[cfg(test)]
mod tests;

pub use delete::{DeleteError, delete};

use std::cmp::Ordering;
use std::fmt;
use std::fs;
use std::io;
use std::path::Path;

use serde::Serialize;

use crate::apk::MANIFEST_ENTRY;
use crate::apk::extract::GAME_LIBRARY;
use crate::install::plain_name;
use crate::paths;

/// One installed version. Holds its name only: the UI gets no paths.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct InstalledVersion {
    name: String,
}

impl InstalledVersion {
    pub fn name(&self) -> &str {
        &self.name
    }
}

/// The installed versions under `data_dir`, newest first. A missing data or `versions` folder lists nothing, and
/// so does one that is a symbolic link, as bmac never installs through a link.
pub fn list(data_dir: &Path) -> Result<Vec<InstalledVersion>, InstalledError> {
    let versions = paths::versions_dir(data_dir);
    if is_link(data_dir) || is_link(&versions) {
        return Ok(Vec::new());
    }
    let entries = match fs::read_dir(&versions) {
        Ok(entries) => entries,
        Err(error) if error.kind() == io::ErrorKind::NotFound => return Ok(Vec::new()),
        Err(error) => return Err(InstalledError::Read(error)),
    };
    let mut names: Vec<String> = entries
        .flatten()
        .filter_map(|entry| entry.file_name().into_string().ok())
        .filter(|name| plain_name(name) && is_complete(&versions.join(name)))
        .collect();
    names.sort_by(|a, b| newest_first(a, b));
    Ok(names
        .into_iter()
        .map(|name| InstalledVersion { name })
        .collect())
}

fn is_link(path: &Path) -> bool {
    fs::symlink_metadata(path).is_ok_and(|meta| meta.is_symlink())
}

/// Whether `folder` holds an installed version: a real folder, not a link, with the manifest and the arm64 game
/// library as files. `install` refuses to download over a folder that passes and replaces one that does not.
pub(crate) fn is_complete(folder: &Path) -> bool {
    fs::symlink_metadata(folder).is_ok_and(|meta| meta.is_dir())
        && [MANIFEST_ENTRY, GAME_LIBRARY]
            .iter()
            .all(|file| fs::symlink_metadata(folder.join(file)).is_ok_and(|meta| meta.is_file()))
}

/// Compares dot-separated parts numerically, so `1.21.100.1` is newer than `1.21.9.0`. A part that is not a
/// number counts as older than one that is. Names that tie, such as `1.21.72.1` and `1.21.72.01`, fall back to
/// their text so the order never depends on the folder listing.
fn newest_first(a: &str, b: &str) -> Ordering {
    let key = |name: &str| -> Vec<(Option<u64>, String)> {
        name.split('.')
            .map(|part| (part.parse().ok(), part.to_owned()))
            .collect()
    };
    key(b).cmp(&key(a))
}

/// The `versions` folder exists but cannot be read. Holds no path.
#[derive(Debug)]
pub enum InstalledError {
    Read(io::Error),
}

impl fmt::Display for InstalledError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Read(error) => write!(f, "could not read the versions folder: {error}"),
        }
    }
}

impl std::error::Error for InstalledError {}
