//! The Unix socket `bmac launch --input-socket` asks the engine for. Any program run by the same user can play the
//! game through it, so nothing stores its path and the app never asks for one.

use std::ffi::OsString;
use std::fmt;
use std::fs;
use std::path::{Path, PathBuf};

use super::SOCKET_PATH_MAX;

const FLAG: &str = "--input-socket";

/// A path the engine can create its input socket at, as far as the path alone tells: the engine checks the folder.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct InputSocket(PathBuf);

impl InputSocket {
    pub fn new(path: &Path) -> Result<Self, InputSocketError> {
        if !path.is_absolute() {
            return Err(InputSocketError::Relative);
        }
        let bytes = path.as_os_str().len();
        if bytes > SOCKET_PATH_MAX {
            return Err(InputSocketError::TooLong { bytes });
        }
        if fs::symlink_metadata(path).is_ok() {
            return Err(InputSocketError::Exists(path.to_path_buf()));
        }
        Ok(Self(path.to_path_buf()))
    }

    pub(super) fn args(&self) -> [OsString; 2] {
        [FLAG.into(), self.0.clone().into()]
    }
}

/// Why a path cannot be the input socket's. Not part of [`super::LaunchError`], which the app handles case by case.
#[derive(Debug, PartialEq, Eq)]
pub enum InputSocketError {
    Relative,
    TooLong {
        bytes: usize,
    },
    /// Something is at the path; a link to nowhere counts.
    Exists(PathBuf),
}

impl fmt::Display for InputSocketError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Relative => f.write_str("the input socket's path must be an absolute path"),
            Self::TooLong { bytes } => write!(
                f,
                "the input socket's path is too long: it is {bytes} bytes, and macOS allows {SOCKET_PATH_MAX}"
            ),
            Self::Exists(path) => write!(
                f,
                "the input socket's path {path:?} already exists; the game creates the socket itself, so name a \
                 path where nothing is"
            ),
        }
    }
}

impl std::error::Error for InputSocketError {}
