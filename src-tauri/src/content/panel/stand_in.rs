//! What a pick answers with in place of the panel, so that a test can pick without one. The parent module declares this
//! one for debug builds only, so a release build has none of it.
//!
//! With a pick's environment variable set to a text file's absolute path, the pick reads one absolute path per line from
//! that file and opens no panel; an empty file is a cancel. The file is read at each pick, so a test can rewrite it
//! while the app runs. An unset or empty variable leaves the pick to the panel. One set wrong is `internal`: only a
//! developer can meet it.

use std::ffi::OsString;
use std::fs;
use std::path::{Path, PathBuf};

use super::Picked;
use crate::ipc::ErrorKind;

/// A text file listing the files a content import or an APK import picks.
pub(super) const PICK_FILES_ENV: &str = "BMAC_PICK_FILES";

/// A text file holding the one folder a version import picks.
pub(super) const PICK_FOLDER_ENV: &str = "BMAC_PICK_FOLDER";

pub(super) fn files() -> Option<Picked<Vec<PathBuf>>> {
    files_from(std::env::var_os(PICK_FILES_ENV))
}

pub(super) fn folder() -> Option<Picked<PathBuf>> {
    folder_from(std::env::var_os(PICK_FOLDER_ENV))
}

/// [`files`] with the variable's value passed in.
pub(super) fn files_from(value: Option<OsString>) -> Option<Picked<Vec<PathBuf>>> {
    let file = value.filter(|file| !file.is_empty())?;
    Some(listed(Path::new(&file)))
}

/// [`folder`] with the variable's value passed in. The panel gives one folder, so a list of more is set wrong.
pub(super) fn folder_from(value: Option<OsString>) -> Option<Picked<PathBuf>> {
    let picked = files_from(value)?;
    Some(picked.and_then(|folders| match folders.as_deref() {
        None => Ok(None),
        Some([folder]) => Ok(Some(folder.clone())),
        Some(_) => Err(ErrorKind::Internal),
    }))
}

/// The paths `file` lists, one per line, or `None` when it lists none.
fn listed(file: &Path) -> Picked<Vec<PathBuf>> {
    if !file.is_absolute() {
        return Err(ErrorKind::Internal);
    }
    let text = fs::read_to_string(file).map_err(|_| ErrorKind::Internal)?;
    let files: Vec<PathBuf> = text
        .lines()
        .filter(|line| !line.is_empty())
        .map(PathBuf::from)
        .collect();
    if files.iter().any(|file| !file.is_absolute()) {
        return Err(ErrorKind::Internal);
    }
    Ok((!files.is_empty()).then_some(files))
}
