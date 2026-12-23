//! Game version download commands over launcher-core's `install::make_ready`: a version, then the launch files its
//! recipe needs. Its events go to the caller's channel. [`Downloads`] also keeps the app to one piece of version work
//! at a time: a download, an import or a delete.

use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex, MutexGuard};

use launcher_core::endpoints::{Endpoints, Google};
use launcher_core::http::Http;
use launcher_core::install::{self, Event};
use launcher_core::keychain;
use launcher_core::launch_files::LaunchFiles;
use launcher_core::paths;
use launcher_core::versiondb;
use serde::Serialize;
use tauri::ipc::Channel;
use tauri::{State, WebviewWindow};

use crate::ipc::{self, ErrorKind, Store, Tokens};

#[cfg(test)]
mod tests;

// The UI redraws on every progress event. launcher-core lets through one per file per interval, launch files
// included, so an interval of 100 ms or more keeps them at or under about 10 a second per file.
const _: () = assert!(install::PROGRESS_INTERVAL.as_millis() >= 100);

/// What the channel of `versions_download` receives, tagged by `event`: `started` first, then `planned` once
/// Google's plan is known, then `progress` and `extracting`, then exactly one of `finished`, `failed` and
/// `cancelled`. Never a URL, cookie, token or id.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(tag = "event", rename_all = "snake_case")]
pub enum DownloadEvent {
    Started,
    /// The download fetches `files` files of `total` bytes in all: the APKs, unless the version is installed, then
    /// the launch files still missing. A `progress` event's `done` counts bytes on disk, resumed ones included, so
    /// the sum of each file's latest `done` reaches `total`.
    Planned {
        files: usize,
        total: u64,
    },
    /// `file` is the APK's name, such as `base.apk`, or a launch file's source id: `libmaesdk`, `playfab`,
    /// `graphics` or `mod`. A file's first event has `done` 0.
    Progress {
        file: String,
        done: u64,
        total: u64,
    },
    Extracting,
    /// `apks_left` downloaded APKs could not be deleted after the install; they stay in the downloads folder. No
    /// event holds a file system path (ADR-008).
    Finished {
        apks_left: usize,
    },
    Failed {
        kind: ErrorKind,
    },
    Cancelled,
}

impl DownloadEvent {
    /// `None` for [`Event::NotDeleted`], which the UI learns from `finished`.
    fn from_core(event: &Event<'_>) -> Option<Self> {
        match *event {
            Event::Planned { files, total } => Some(Self::Planned { files, total }),
            Event::File { name, size, .. } => Some(Self::Progress {
                file: name.to_owned(),
                done: 0,
                total: size,
            }),
            Event::Progress { name, done, size } => Some(Self::Progress {
                file: name.to_owned(),
                done,
                total: size,
            }),
            Event::Extracting => Some(Self::Extracting),
            Event::NotDeleted { .. } => None,
        }
    }
}

/// What the app does to the installed versions.
enum VersionWork {
    Download {
        name: String,
        cancel: Arc<AtomicBool>,
    },
    Import,
    Delete,
}

/// The version work that runs, if any. A download, an import and a delete share the one place, so none starts during
/// another. App state.
#[derive(Default)]
pub struct Downloads(Arc<Mutex<Option<VersionWork>>>);

/// Holds the app's one place for version work until dropped, panics included.
pub struct VersionWorkPlace(Arc<Mutex<Option<VersionWork>>>);

impl Drop for VersionWorkPlace {
    fn drop(&mut self) {
        *lock(&self.0) = None;
    }
}

/// A download's [`VersionWorkPlace`] and its cancel flag.
struct Slot {
    _place: VersionWorkPlace,
    cancel: Arc<AtomicBool>,
}

fn lock(current: &Mutex<Option<VersionWork>>) -> MutexGuard<'_, Option<VersionWork>> {
    // The guarded value is replaced whole, so a panic while the lock was held cannot leave it half-written.
    current
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner())
}

impl Downloads {
    fn start(&self, name: &str) -> Result<Slot, ErrorKind> {
        let cancel = Arc::new(AtomicBool::new(false));
        let place = self.take(VersionWork::Download {
            name: name.to_owned(),
            cancel: Arc::clone(&cancel),
        })?;
        Ok(Slot {
            _place: place,
            cancel,
        })
    }

    /// The place for deleting any version. launcher-core keeps a delete and a download apart only while a version folder
    /// is moved or removed, not for the whole download.
    pub fn start_delete(&self) -> Result<VersionWorkPlace, ErrorKind> {
        self.take(VersionWork::Delete)
    }

    /// The place for importing a version, held while its panel is open too.
    pub fn start_import(&self) -> Result<VersionWorkPlace, ErrorKind> {
        self.take(VersionWork::Import)
    }

    /// Refuses rather than waits, so a command never hangs on another one.
    fn take(&self, work: VersionWork) -> Result<VersionWorkPlace, ErrorKind> {
        let mut current = lock(&self.0);
        if current.is_some() {
            return Err(ErrorKind::Busy);
        }
        *current = Some(work);
        Ok(VersionWorkPlace(Arc::clone(&self.0)))
    }

    /// Sets launcher-core's cancel flag of the running download of `name`. Returns whether one runs.
    fn cancel(&self, name: &str) -> bool {
        match lock(&self.0).as_ref() {
            Some(VersionWork::Download {
                name: running,
                cancel,
            }) if running == name => {
                cancel.store(true, Ordering::SeqCst);
                true
            }
            _ => false,
        }
    }
}

/// Downloads `name`, named as in the version list, and the launch files its recipe needs. An installed version
/// gets only its missing launch files; `already_installed` means nothing was missing. Fails with `busy` while
/// another download, a version import or a version delete runs, sending no event; otherwise resolves after the
/// last event. Never accepts Google Play's terms: while Google asks for them the download fails with
/// `terms_not_accepted`.
#[tauri::command]
pub async fn versions_download(
    window: WebviewWindow,
    tokens: State<'_, Tokens>,
    downloads: State<'_, Downloads>,
    name: String,
    on_event: Channel<DownloadEvent>,
) -> Result<(), ErrorKind> {
    ipc::main_only(window.label())?;
    let slot = downloads.start(&name)?;
    let job = Job {
        endpoints: Endpoints::from_env(),
        google: Google::from_env(),
        data_dir: paths::data_dir().map_err(|_| ErrorKind::Disk),
        store: tokens.store(),
        launch_files: LaunchFiles::for_version(&name).map_err(ErrorKind::from),
    };
    // A send fails only when the page that made the channel is gone, and the download goes on without it.
    run(job, name, slot, move |event| {
        let _ = on_event.send(event);
    })
    .await;
    Ok(())
}

/// Asks the running download of `name` to stop; it ends with `cancelled`, or `finished` if it was already
/// extracting. Returns whether a download of `name` runs.
#[tauri::command]
pub fn versions_download_cancel(
    window: WebviewWindow,
    downloads: State<'_, Downloads>,
    name: String,
) -> Result<bool, ErrorKind> {
    ipc::main_only(window.label())?;
    Ok(downloads.cancel(&name))
}

/// What a download reads from the environment, taken as values so tests can use a mock server, the memory store
/// and a temp folder.
struct Job {
    endpoints: Endpoints,
    google: Google,
    data_dir: Result<PathBuf, ErrorKind>,
    store: Result<Store, keychain::Error>,
    launch_files: Result<LaunchFiles, ErrorKind>,
}

async fn run(
    job: Job,
    name: String,
    slot: Slot,
    emit: impl Fn(DownloadEvent) + Clone + Send + 'static,
) {
    emit(DownloadEvent::Started);
    let progress = emit.clone();
    let last = tauri::async_runtime::spawn_blocking(move || {
        let result = fetch(&job, &name, &slot.cancel, &progress);
        let last = match result {
            Ok(apks_left) => DownloadEvent::Finished { apks_left },
            Err(_) if slot.cancel.load(Ordering::SeqCst) => DownloadEvent::Cancelled,
            Err(kind) => DownloadEvent::Failed { kind },
        };
        // Free before the last event, so a download the UI starts on `finished` is not refused as busy.
        drop(slot);
        last
    })
    .await
    .unwrap_or(DownloadEvent::Failed {
        kind: ErrorKind::Internal,
    });
    emit(last);
}

/// Looks the version code up with launcher-core's `versiondb::code_of`, as `bmac versions download` does, then
/// downloads the version and its launch files. Returns how many APKs could not be deleted.
fn fetch(
    job: &Job,
    name: &str,
    cancel: &AtomicBool,
    emit: &dyn Fn(DownloadEvent),
) -> Result<usize, ErrorKind> {
    let store = job.store.clone()?;
    let data_dir = job.data_dir.clone()?;
    let launch_files = job.launch_files.clone()?;
    let http = Http::new();
    let code = versiondb::code_of(&http, &job.endpoints, name)?;
    if cancel.load(Ordering::SeqCst) {
        return Err(ErrorKind::Cancelled);
    }
    let mut apks_left = 0;
    install::make_ready(
        &http,
        &job.google,
        &*store,
        &data_dir,
        name,
        code,
        &launch_files,
        &mut |event| forward(&event, &mut apks_left, emit),
        cancel,
    )?;
    Ok(apks_left)
}

/// Sends `event` to the UI, or adds the APKs it reports as not deleted to `apks_left`.
fn forward(event: &Event<'_>, apks_left: &mut usize, emit: &dyn Fn(DownloadEvent)) {
    match (event, DownloadEvent::from_core(event)) {
        (_, Some(event)) => emit(event),
        (Event::NotDeleted { files, .. }, None) => *apks_left += files,
        (_, None) => {}
    }
}
