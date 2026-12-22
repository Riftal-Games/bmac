//! The files last dropped on the main window, kept until an import takes them.
//!
//! They come only from the window's own [`WindowEvent`]. Tauri's `tauri://drag-drop` event is not used: a page can emit
//! that one itself, with any paths it likes.
//!
//! wry takes every `file:` URL on the drag pasteboard as a dropped file, wherever the drag began. That a page cannot
//! name a file by having the player drag something in it rests on WebKit, which starts no drag of a `file:` link from a
//! page that may not show that file, and keeps a `file:` address given to `DataTransfer.setData` off the pasteboard.

use std::path::PathBuf;
use std::sync::{Mutex, MutexGuard};
use std::time::{Duration, Instant};

use tauri::{DragDropEvent, Manager, Window, WindowEvent};

use crate::ipc;

#[cfg(test)]
mod tests;

/// How long after a drop an import may still take its files. Measured with [`Instant`], which stands still while the
/// Mac sleeps, so time asleep does not count.
const KEPT_FOR: Duration = Duration::from_secs(30);

/// The last drop, in app state. It has no `Debug`, so nothing can print the paths.
#[derive(Default)]
pub struct Dropped(Mutex<Option<LastDrop>>);

struct LastDrop {
    files: Vec<PathBuf>,
    at: Instant,
}

/// The app's handler for the events of every window.
pub fn on_window_event(window: &Window, event: &WindowEvent) {
    window
        .state::<Dropped>()
        .record(window.label(), event, Instant::now());
}

impl Dropped {
    /// Keeps the files of a drop on the main window in place of any earlier ones. Every other event, and every event
    /// of another window, changes nothing.
    pub(super) fn record(&self, label: &str, event: &WindowEvent, now: Instant) {
        if label != ipc::MAIN_WINDOW {
            return;
        }
        if let WindowEvent::DragDrop(DragDropEvent::Drop { paths, .. }) = event {
            // wry gives no paths for a drop without a `file:` URL, such as text or an `https:` link.
            *self.lock() = (!paths.is_empty()).then(|| LastDrop {
                files: paths.clone(),
                at: now,
            });
        }
    }

    /// The files of the last drop, once: whatever this answers, the next call has nothing until another drop. `None`
    /// too when the drop is more than [`KEPT_FOR`] old.
    pub(super) fn take(&self, now: Instant) -> Option<Vec<PathBuf>> {
        let last = self.lock().take()?;
        (now.saturating_duration_since(last.at) <= KEPT_FOR).then_some(last.files)
    }

    fn lock(&self) -> MutexGuard<'_, Option<LastDrop>> {
        // The guarded value is replaced whole, so a panic while the lock was held cannot leave it half-written.
        self.0
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner())
    }
}
