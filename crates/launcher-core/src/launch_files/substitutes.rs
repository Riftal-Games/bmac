//! Fetches the libraries a recipe takes from another game version (ADR-015 decision 4): with the player's Google
//! account, only that library, read out of the version's native split by ranged requests and checked against the
//! recipe's size and sha256. No version folder is made and no other file of the split is written.
//!
//! [`delivery::plan`] gives the split's URL and download cookie; it fails while Google asks for terms, which only
//! the user accepts. [`remote::extract_entry`] writes the entry to a temp sibling of the target, which is renamed
//! into place only once it is the expected build.
//!
//! Errors hold no URL, cookie or token.

use std::fs;
use std::path::Path;
use std::sync::atomic::AtomicBool;

use super::{Event, FetchError, UNKNOWN_SIZE_CAP, file_matches, progress_events, remove_any};
use crate::apk::remote::{self, HttpSource};
use crate::download::Remote;
use crate::endpoints::Google;
use crate::google::play::PlayError;
use crate::google::play::delivery::{self, DeliveryError};
use crate::http::Http;
use crate::keychain::TokenStore;
use crate::launch::{LAUNCH_FILES_DIR, SUBSTITUTES_DIR, SubstituteFile};

/// The split of a delivery whose `lib/arm64-v8a/` holds the native libraries.
pub const NATIVE_SPLIT: &str = "config.arm64_v8a";

/// Where an arm64 library sits in [`NATIVE_SPLIT`].
const NATIVE_LIBRARIES: &str = "lib/arm64-v8a";

/// ADR-006 decision 7: the user agent upstream sends with the download cookie, as a version download does.
const USER_AGENT: &str =
    "AndroidDownloadManager/6.0.1 (Linux; U; Android 6.0.1; DIY_D001 Build/DSKTOP)";

/// Places each of `substitutes` that is missing or not the expected build under `<data_dir>/launch-files`, asking
/// Google Play through the account in `store`. Asks nothing when every one is in place. Fails with
/// [`FetchError::SignInNeeded`] when no account is stored, and with the terms error while Google asks for terms,
/// never accepting them. Refuses a substitutes folder that is a symbolic link before asking Google. Stops at the
/// first library that fails.
pub fn fetch_substitutes(
    http: &Http,
    google: &Google,
    store: &dyn TokenStore,
    data_dir: &Path,
    substitutes: &[SubstituteFile],
    on_event: &mut dyn FnMut(Event<'_>),
    cancel: &AtomicBool,
) -> Result<(), FetchError> {
    for (i, file) in substitutes.iter().enumerate() {
        let conflicting = substitutes[..i].iter().any(|other| {
            other.file() == file.file() && (other.sha256 != file.sha256 || other.size != file.size)
        });
        if conflicting {
            return Err(FetchError::ConflictingRecipes { file: file.library });
        }
    }
    let launch_files = data_dir.join(LAUNCH_FILES_DIR);
    let mut done: Vec<String> = Vec::new();
    for file in substitutes {
        let relative = file.file();
        if done.contains(&relative)
            || file_matches(&launch_files.join(&relative), &file.sha256, file.size)
        {
            continue;
        }
        fetch_one(http, google, store, &launch_files, file, on_event, cancel)?;
        done.push(relative);
    }
    Ok(())
}

fn fetch_one(
    http: &Http,
    google: &Google,
    store: &dyn TokenStore,
    launch_files: &Path,
    file: &SubstituteFile,
    on_event: &mut dyn FnMut(Event<'_>),
    cancel: &AtomicBool,
) -> Result<(), FetchError> {
    let target = launch_files.join(file.file());
    let dir = target.parent().unwrap_or(launch_files);
    // A link would put a game file wherever it points, outside bmac's data folder.
    for folder in [&launch_files.join(SUBSTITUTES_DIR), dir] {
        if fs::symlink_metadata(folder).is_ok_and(|meta| meta.is_symlink()) {
            return Err(FetchError::LinkedFolder {
                path: folder.to_path_buf(),
            });
        }
    }
    let plan_error = |error| match error {
        DeliveryError::Setup(PlayError::NotSignedIn) => FetchError::SignInNeeded {
            role: file.role,
            file: file.library,
        },
        error => FetchError::Plan {
            role: file.role,
            file: file.library,
            error,
        },
    };
    let plan = delivery::plan(http, google, store, file.version_code).map_err(plan_error)?;
    let split = plan
        .splits()
        .iter()
        .find(|split| split.split_id() == Some(NATIVE_SPLIT))
        .ok_or_else(|| plan_error(DeliveryError::BadPlan("it has no config.arm64_v8a split")))?;

    let write_error = |path: &Path| {
        let path = path.to_path_buf();
        move |source| FetchError::Write { path, source }
    };
    fs::create_dir_all(dir).map_err(write_error(dir))?;
    let temp = dir.join(format!(".{}.fetch", file.library));
    let mut temp_part = temp.clone();
    temp_part.as_mut_os_string().push(".part");
    // Left by a killed run. Removed without following a link, so the write below never lands where a link points.
    for leftover in [&temp, &temp_part] {
        remove_any(leftover).map_err(write_error(leftover))?;
    }

    let cookie = plan.cookie().map(|cookie| [("cookie", cookie.expose())]);
    let headers: &[(&str, &str)] = cookie.as_ref().map_or(&[], |cookie| cookie.as_slice());
    let http_origins = plan.http_origins();
    let request = Remote {
        url: split.url().expose(),
        user_agent: USER_AGENT,
        headers,
        http_origins: &http_origins,
        // Google Play's download hosts are not fixed, as for a version download.
        allowed_hosts: None,
    };
    let mut source = HttpSource::new(http, &request);
    let entry = format!("{NATIVE_LIBRARIES}/{}", file.library);
    let cap = file.size.unwrap_or(UNKNOWN_SIZE_CAP);
    let mut progress = progress_events(file.library, file.size, on_event);
    remote::extract_entry(&mut source, &entry, cap, &temp, &mut progress, cancel).map_err(
        |error| FetchError::Entry {
            role: file.role,
            file: file.library,
            error,
        },
    )?;

    if !file_matches(&temp, &file.sha256, file.size) {
        let _ = fs::remove_file(&temp);
        return Err(FetchError::WrongBuild {
            role: file.role,
            file: file.library,
        });
    }
    fs::rename(&temp, &target).map_err(|error| {
        let _ = fs::remove_file(&temp);
        write_error(&target)(error)
    })
}

#[cfg(test)]
mod tests;
