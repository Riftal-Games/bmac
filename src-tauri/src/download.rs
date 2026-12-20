//! Game version download commands over launcher-core's `install::make_ready`: a version, then the launch files its
//! recipe needs. One download runs at a time; its events go to the caller's channel.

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
    /// `path` is the version folder. `apks_left` downloaded APKs could not be deleted after the install; they
    /// stay in the downloads folder.
    Finished {
        path: String,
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

struct Running {
    name: String,
    cancel: Arc<AtomicBool>,
}

/// The download that runs, if any. App state.
#[derive(Default)]
pub struct Downloads(Arc<Mutex<Option<Running>>>);

/// Holds the one download place until dropped, panics included.
struct Slot {
    current: Arc<Mutex<Option<Running>>>,
    cancel: Arc<AtomicBool>,
}

impl Drop for Slot {
    fn drop(&mut self) {
        *lock(&self.current) = None;
    }
}

fn lock(current: &Mutex<Option<Running>>) -> MutexGuard<'_, Option<Running>> {
    // The guarded value is replaced whole, so a panic while the lock was held cannot leave it half-written.
    current
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner())
}

impl Downloads {
    fn start(&self, name: &str) -> Result<Slot, ErrorKind> {
        let mut current = lock(&self.0);
        if current.is_some() {
            return Err(ErrorKind::Busy);
        }
        let cancel = Arc::new(AtomicBool::new(false));
        *current = Some(Running {
            name: name.to_owned(),
            cancel: Arc::clone(&cancel),
        });
        Ok(Slot {
            current: Arc::clone(&self.0),
            cancel,
        })
    }

    /// Sets launcher-core's cancel flag of the running download of `name`. Returns whether one runs.
    fn cancel(&self, name: &str) -> bool {
        lock(&self.0)
            .as_ref()
            .filter(|running| running.name == name)
            .map(|running| running.cancel.store(true, Ordering::SeqCst))
            .is_some()
    }
}

/// Downloads `name`, named as in the version list, and the launch files its recipe needs. An installed version
/// gets only its missing launch files; `already_installed` means nothing was missing. Fails with `busy` while
/// another download runs, sending no event; otherwise resolves after the last event. Never accepts Google Play's
/// terms: while Google asks for them the download fails with `terms_not_accepted`.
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
            Ok((path, apks_left)) => DownloadEvent::Finished {
                path: path.to_string_lossy().into_owned(),
                apks_left,
            },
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
/// downloads the version and its launch files. Returns the version folder and how many APKs could not be deleted.
fn fetch(
    job: &Job,
    name: &str,
    cancel: &AtomicBool,
    emit: &dyn Fn(DownloadEvent),
) -> Result<(PathBuf, usize), ErrorKind> {
    let store = job.store.clone()?;
    let data_dir = job.data_dir.clone()?;
    let launch_files = job.launch_files.clone()?;
    let http = Http::new();
    let code = versiondb::code_of(&http, &job.endpoints, name)?;
    if cancel.load(Ordering::SeqCst) {
        return Err(ErrorKind::Cancelled);
    }
    let mut apks_left = 0;
    let path = install::make_ready(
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
    Ok((path, apks_left))
}

/// Sends `event` to the UI, or adds the APKs it reports as not deleted to `apks_left`.
fn forward(event: &Event<'_>, apks_left: &mut usize, emit: &dyn Fn(DownloadEvent)) {
    match (event, DownloadEvent::from_core(event)) {
        (_, Some(event)) => emit(event),
        (Event::NotDeleted { files, .. }, None) => *apks_left += files,
        (_, None) => {}
    }
}
