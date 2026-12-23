//! Duplicates a profile: its settings, and its worlds, packs and game options ([`crate::content::copy`]).
//!
//! The content is copied to a temp folder first, which can take a while, without the lock on the profiles. Under that
//! lock the new profile's id is read, the copy becomes that id's data folder, and the profile is written last. So a
//! profile is listed only once all of its content is in place. Killed before that, bmac leaves the temp folder, which
//! the next duplicate removes, or a data folder no profile has, which the next new profile moves aside.
//!
//! The [`launch::Claim`] is held throughout: no game runs or starts meanwhile, and one duplicate waits for another.

#[cfg(test)]
mod tests;

use std::fmt;
use std::path::Path;

use super::{Lock, Profile, ProfileError, append, copy_name, find, list, load, save, unknown};
use crate::content::CopyError;
use crate::content::copy::{self, Step};
use crate::launch::{self, LaunchError};

/// Appends a profile with a fresh id and the game version and window size of the profile `id`, named after it with
/// " copy" at the end. A long name loses its last characters, never the " copy". The new profile starts with the
/// source's worlds, packs and game options, but not its Xbox sign-in. Refused while a game runs, whichever profile's.
pub fn duplicate(data_dir: &Path, id: &str) -> Result<Profile, DuplicateError> {
    duplicate_with(data_dir, id, &mut |_| {})
}

/// [`duplicate`], calling `reached` at each [`Step`].
fn duplicate_with(
    data_dir: &Path,
    id: &str,
    reached: &mut dyn FnMut(Step),
) -> Result<Profile, DuplicateError> {
    if !list(data_dir)?.iter().any(|profile| profile.id == id) {
        return Err(unknown(id).into());
    }
    let _claim = launch::claim(data_dir).map_err(DuplicateError::Claim)?;
    let copied = copy::copy(data_dir, id, reached)?;

    let _lock = Lock::take(data_dir)?;
    let (mut store, _) = load(data_dir)?;
    // The profile may have been changed or deleted since the first look.
    let source = find(&mut store, id)?.clone();
    let new = append(
        data_dir,
        &mut store,
        copy_name(&source.name),
        source.version,
        source.window,
    )?;
    if let Some(copied) = &copied {
        copied.place(data_dir, new.id())?;
    }
    reached(Step::Placed);
    if let Err(error) = save(data_dir, &store) {
        if let Some(copied) = &copied {
            // What cannot be taken back is a data folder without a profile, as a kill here would leave.
            let _ = copied.take_back(data_dir, new.id());
        }
        return Err(error.into());
    }
    Ok(new)
}

/// Why a profile was not duplicated. No profile was added, and no copied file is left where bmac could remove it.
/// Holds no path of its own; a [`LaunchError`] may name one.
#[derive(Debug)]
pub enum DuplicateError {
    Profiles(ProfileError),
    /// A game runs ([`LaunchError::Playing`]), or bmac could not tell.
    Claim(LaunchError),
    Copy(CopyError),
}

impl fmt::Display for DuplicateError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Profiles(error) => write!(f, "{error}"),
            Self::Claim(error) => write!(f, "{error}"),
            Self::Copy(error) => write!(f, "the profile was not duplicated: {error}"),
        }
    }
}

impl std::error::Error for DuplicateError {
    fn source(&self) -> Option<&(dyn std::error::Error + 'static)> {
        Some(match self {
            Self::Profiles(error) => error,
            Self::Claim(error) => error,
            Self::Copy(error) => error,
        })
    }
}

impl From<ProfileError> for DuplicateError {
    fn from(error: ProfileError) -> Self {
        Self::Profiles(error)
    }
}

impl From<CopyError> for DuplicateError {
    fn from(error: CopyError) -> Self {
        Self::Copy(error)
    }
}
