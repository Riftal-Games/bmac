//! Deleting an installed version: `<data dir>/versions/<name>/` and the run folder built from it,
//! `<data dir>/game-run/<name>/`. Nothing else goes: the profiles that use the version keep its name, and their
//! worlds, logs and the launch files stay.

#[cfg(test)]
mod tests;

use std::fmt;
use std::fs;
use std::io;
use std::path::Path;

use super::{InstalledError, is_link, list};
use crate::install::{aside_path, plain_name};
use crate::launch::{self, LaunchError, RUN_DIR};
use crate::paths;

/// Deletes the installed version `name`, one that [`list`] gives.
///
/// Holds the [`launch::Claim`] throughout, so it is refused while a game runs and no game starts until it is done.
/// The version folder is renamed before its files are deleted, so a delete that is cut short never leaves half a
/// version under its name, and a later download removes the rest.
pub fn delete(data_dir: &Path, name: &str) -> Result<(), DeleteError> {
    delete_with(data_dir, name, &|_| {})
}

/// [`delete`], calling `moved` with the version folder's new path before its files are deleted, so tests can look at
/// what a delete cut short there leaves.
fn delete_with(data_dir: &Path, name: &str, moved: &dyn Fn(&Path)) -> Result<(), DeleteError> {
    check(data_dir, name)?;
    let _claim = launch::claim(data_dir).map_err(DeleteError::Claim)?;
    // The claim may have waited for another bmac, which may have deleted the version meanwhile.
    check(data_dir, name)?;

    // First, so that a delete cut short here can be run again: the version is still listed, and a launch rebuilds
    // its run folder.
    remove_run_folder(&data_dir.join(RUN_DIR).join(name)).map_err(DeleteError::Write)?;
    let versions = paths::versions_dir(data_dir);
    let aside = aside_path(&versions, name);
    fs::rename(versions.join(name), &aside).map_err(DeleteError::Write)?;
    moved(&aside);
    // `remove_dir_all` deletes a link it finds, never what the link points to.
    fs::remove_dir_all(&aside).map_err(|source| DeleteError::Leftover {
        version: name.to_owned(),
        source,
    })
}

/// Refuses a name that is not an installed version's, and a link at any folder the delete goes through. The name must
/// be the listed one exactly: the volume may take another case for the same folder.
fn check(data_dir: &Path, name: &str) -> Result<(), DeleteError> {
    if !plain_name(name) {
        return Err(DeleteError::BadName);
    }
    let versions = paths::versions_dir(data_dir);
    for (path, folder) in [
        (data_dir, "data"),
        (&versions, "versions"),
        (&versions.join(name), "version"),
        (&data_dir.join(RUN_DIR), RUN_DIR),
    ] {
        if is_link(path) {
            return Err(DeleteError::LinkedFolder { folder });
        }
    }
    let installed = list(data_dir).map_err(DeleteError::List)?;
    if !installed.iter().any(|version| version.name() == name) {
        return Err(DeleteError::NotInstalled {
            version: name.to_owned(),
        });
    }
    Ok(())
}

/// The run folder holds links into the version folder and the launch files, which are deleted without following them.
fn remove_run_folder(path: &Path) -> io::Result<()> {
    match fs::symlink_metadata(path) {
        Ok(meta) if meta.is_dir() => fs::remove_dir_all(path),
        Ok(_) => fs::remove_file(path),
        Err(error) if error.kind() == io::ErrorKind::NotFound => Ok(()),
        Err(error) => Err(error),
    }
}

/// Why a version was not deleted, or not all of it. Holds no path of its own; a [`LaunchError`] may name one.
#[derive(Debug)]
pub enum DeleteError {
    /// The version name is not a plain folder name.
    BadName,
    NotInstalled {
        version: String,
    },
    /// A folder the delete goes through is a symbolic link: `folder` is `data`, `versions`, `version` or `game-run`.
    LinkedFolder {
        folder: &'static str,
    },
    List(InstalledError),
    /// A game runs ([`LaunchError::Playing`]), or bmac could not tell.
    Claim(LaunchError),
    /// The version is still installed.
    Write(io::Error),
    /// The version is no longer installed, but some of its files are still on the disk.
    Leftover {
        version: String,
        source: io::Error,
    },
}

impl fmt::Display for DeleteError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::BadName => f.write_str("the version name is not a plain name"),
            Self::NotInstalled { version } => write!(
                f,
                "{version} is not installed; \"bmac versions installed\" lists the versions that are"
            ),
            Self::LinkedFolder { folder } => write!(
                f,
                "the {folder} folder is a symbolic link; bmac deletes game versions only from a real folder"
            ),
            Self::List(error) => write!(f, "{error}"),
            Self::Claim(error) => write!(f, "{error}"),
            Self::Write(error) => write!(f, "could not delete the version: {error}"),
            Self::Leftover { version, source } => write!(
                f,
                "{version} is no longer installed, but some of its files could not be deleted: {source}; the next \
                 version download tries again"
            ),
        }
    }
}

impl std::error::Error for DeleteError {
    fn source(&self) -> Option<&(dyn std::error::Error + 'static)> {
        match self {
            Self::List(error) => Some(error),
            Self::Claim(error) => Some(error),
            Self::Write(source) | Self::Leftover { source, .. } => Some(source),
            Self::BadName | Self::NotInstalled { .. } | Self::LinkedFolder { .. } => None,
        }
    }
}
