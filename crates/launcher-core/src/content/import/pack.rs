//! Adds an unpacked pack to a profile, in place of the packs of its kind with the same uuid.
//!
//! The pack's folder is named after its uuid, in lower case. The packs it replaces can be in folders of any name.
//! Something else that has the uuid's name, such as a folder with another uuid in its manifest, is left alone, and
//! the new pack's folder has `-2`, or the next number nothing else has, after its name.
//!
//! The profile has the old pack or the new one at every moment, so a bmac killed at any point leaves one of them:
//!
//! 1. The new pack goes into place with one rename. When a pack it replaces has the name it is to have, the two trade
//!    places in that one rename.
//! 2. Any other pack it replaces is then moved out. A kill in between leaves such a pack beside the new one, and the
//!    next import of the pack removes it.
//!
//! What is replaced goes to a temp folder of [`archive`](crate::content::archive), whose lock keeps other imports from
//! deleting it, and is deleted once everything has been moved, the other items of an add-on included. An error before
//! that moves it all back. Should moving back fail as well, the new pack stays and what could not be moved back is
//! deleted: only ever packs the new one replaces.
//!
//! One import at a time changes a pack folder: each holds an exclusive `flock` on it from looking for the packs to
//! replace until its last rename ([`lock`]). It looks once, before its first rename, for all the packs it adds there
//! ([`Installed`]), so the lock is held no longer for an add-on of many packs than reading each manifest once takes.

#[cfg(test)]
mod tests;

use std::collections::{BTreeSet, HashMap};
use std::fs::File;
use std::io;
use std::path::{Path, PathBuf};

use rustix::fs::RenameFlags;

use super::{Moves, root_with};
use crate::content::manifest::Manifest;
use crate::content::{self, ContentError, MANIFEST_FILE, PackKind};

/// The module types that make a pack a behaviour pack, whatever its other modules are.
const BEHAVIOR_MODULES: [&str; 4] = ["data", "script", "javascript", "client_data"];

/// The module type that makes a pack without [`BEHAVIOR_MODULES`] a resource pack.
const RESOURCE_MODULE: &str = "resources";

/// A pack that can be added, still where it was unpacked.
#[derive(Debug)]
pub(super) struct NewPack {
    folder: PathBuf,
    kind: PackKind,
    /// A UUID in text form, in lower case.
    uuid: String,
}

/// Finds the pack in the unpacked archive at `unpacked` and reads its uuid and kind. Changes nothing.
pub(super) fn check(unpacked: &Path) -> Result<NewPack, ContentError> {
    let folder = root_with(unpacked, MANIFEST_FILE)?;
    let manifest = content::read_manifest(&folder).ok_or(ContentError::NotContent)?;
    let uuid = manifest
        .uuid()
        .filter(|uuid| is_uuid(uuid))
        .ok_or(ContentError::NotContent)?
        .to_ascii_lowercase();
    let kind = kind(manifest.module_types()).ok_or(ContentError::Unsupported)?;
    Ok(NewPack { folder, kind, uuid })
}

fn kind(module_types: &[String]) -> Option<PackKind> {
    let has = |wanted: &str| module_types.iter().any(|found| found == wanted);
    if BEHAVIOR_MODULES.into_iter().any(has) {
        Some(PackKind::BehaviorPack)
    } else if has(RESOURCE_MODULE) {
        Some(PackKind::ResourcePack)
    } else {
        None
    }
}

/// Whether `text` is 32 hex digits in the groups of a UUID, 8-4-4-4-12.
fn is_uuid(text: &str) -> bool {
    text.len() == 36
        && text.bytes().enumerate().all(|(at, byte)| match at {
            8 | 13 | 18 | 23 => byte == b'-',
            _ => byte.is_ascii_hexdigit(),
        })
}

impl NewPack {
    pub(super) fn folder(&self) -> &Path {
        &self.folder
    }

    pub(super) fn kind(&self) -> PackKind {
        self.kind
    }

    pub(super) fn uuid(&self) -> &str {
        &self.uuid
    }

    /// Whether a profile can have only one of the two.
    pub(super) fn same_as(&self, other: &Self) -> bool {
        self.kind == other.kind && self.uuid == other.uuid
    }
}

/// Waits for the lock of each of `pack_folders`, which may name a folder more than once, and holds them until the
/// result is dropped. Every import takes them in the order of their paths, so two never wait for each other.
pub(super) fn lock<'a>(
    pack_folders: impl Iterator<Item = &'a Path>,
) -> Result<Vec<File>, ContentError> {
    // A second lock on one folder would wait for the first for ever.
    let folders: BTreeSet<&Path> = pack_folders.collect();
    folders
        .into_iter()
        .map(|folder| {
            let folder = File::open(folder).map_err(ContentError::Read)?;
            folder.lock().map_err(ContentError::Write)?;
            Ok(folder)
        })
        .collect()
}

/// The packs a pack folder has, each as its id and folder, by the uuid its manifest gives, in lower case. A pack whose
/// manifest gives anything but a UUID in text form is not in it, as no new pack can replace that one.
///
/// Read it with the folder's lock held ([`lock`]), and use it no longer than the lock is.
#[derive(Debug)]
pub(super) struct Installed(HashMap<String, Vec<(String, PathBuf)>>);

impl Installed {
    /// Reads the manifest of every pack in the folder `packs`.
    pub(super) fn read(packs: &Path) -> Result<Self, ContentError> {
        let mut by_uuid: HashMap<_, Vec<_>> = HashMap::new();
        for (id, folder) in content::folders(packs)? {
            let manifest = content::read_manifest(&folder);
            if let Some(uuid) = manifest.as_ref().and_then(Manifest::uuid)
                && is_uuid(uuid)
            {
                let same = by_uuid.entry(uuid.to_ascii_lowercase()).or_default();
                same.push((id, folder));
            }
        }
        Ok(Self(by_uuid))
    }

    /// Takes out the packs that `new` is to replace, so that no other pack replaces them too.
    pub(super) fn take_replaced_by(&mut self, new: &NewPack) -> Vec<(String, PathBuf)> {
        self.0.remove(&new.uuid).unwrap_or_default()
    }
}

/// Moves the pack at `waiting` into the folder `packs` and those in `replaced` to `temp`, and returns the new pack's
/// id. On an error, the renames done so far are left for the caller to undo.
pub(super) fn swap(
    waiting: &Path,
    packs: &Path,
    uuid: &str,
    mut replaced: Vec<(String, PathBuf)>,
    temp: &Path,
    moves: &mut Moves,
) -> io::Result<String> {
    let mut number = 1;
    let id = loop {
        let name = match number {
            1 => uuid.to_owned(),
            _ => format!("{uuid}-{number}"),
        };
        let same_name = replaced
            .iter()
            .position(|(id, _)| id.eq_ignore_ascii_case(&name));
        if let Some(at) = same_name {
            let (id, folder) = replaced.swap_remove(at);
            moves.rename(waiting, &folder, RenameFlags::EXCHANGE)?;
            break id;
        }
        match moves.rename(waiting, &packs.join(&name), RenameFlags::NOREPLACE) {
            Ok(()) => break name,
            Err(error) if error.kind() == io::ErrorKind::AlreadyExists => number += 1,
            Err(error) => return Err(error),
        }
    };
    for (n, (_, folder)) in replaced.into_iter().enumerate() {
        moves.rename(&folder, &temp.join(n.to_string()), RenameFlags::NOREPLACE)?;
    }
    Ok(id)
}
