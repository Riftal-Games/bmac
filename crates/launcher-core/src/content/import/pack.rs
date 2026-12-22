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
//! What is replaced goes to a temp folder of [`archive`], whose lock keeps other imports from deleting it, and is
//! deleted once everything has been moved. An error before that moves it all back. Should moving back fail as well,
//! the new pack stays and what could not be moved back is deleted: only ever packs the new one replaces.
//!
//! One import at a time changes a pack folder: each holds an exclusive `flock` on it from looking for the packs to
//! replace until its last rename.

#[cfg(test)]
mod tests;

use std::fs::{self, File};
use std::io;
use std::path::{Path, PathBuf};

use rustix::fs::{CWD, RenameFlags, renameat_with};

use super::{Added, Step, refuse_while_playing, root_with};
use crate::content::{self, ContentError, MANIFEST_FILE, PackKind, archive};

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
    /// Moves the pack into the profile's folder for its kind, and the packs it replaces out.
    pub(super) fn add(
        self,
        data_dir: &Path,
        profile_id: &str,
        reached: &mut dyn FnMut(Step),
    ) -> Result<Added, ContentError> {
        let packs = content::make_content_folder(data_dir, profile_id, self.kind.folder())?;
        // Locals drop in reverse, so the replaced packs in here are deleted after `lock` is released.
        let temp = archive::temp_folder(data_dir, profile_id).map_err(ContentError::Write)?;
        // The pack can be the unpacked archive's own temp folder. Trading places from there would leave the old pack
        // in that folder's place without its lock, which stays with the folder it was taken on.
        let waiting = temp.path().join("new");
        fs::rename(&self.folder, &waiting).map_err(ContentError::Write)?;

        let lock = File::open(&packs).map_err(ContentError::Read)?;
        lock.lock().map_err(ContentError::Write)?;
        refuse_while_playing(data_dir, profile_id)?;
        let replaced = with_uuid(&packs, &self.uuid)?;
        let id = swap(&waiting, &packs, &self.uuid, replaced, temp.path(), reached)
            .map_err(ContentError::Write)?;
        let pack = content::pack(&packs.join(&id), self.kind, id);
        Ok(Added {
            kind: self.kind.into(),
            id: pack.id,
            name: pack.name,
        })
    }
}

/// The packs in the folder `packs` whose manifest gives `uuid`, in any case but otherwise exactly, each as its id and
/// folder.
fn with_uuid(packs: &Path, uuid: &str) -> Result<Vec<(String, PathBuf)>, ContentError> {
    let mut found = content::folders(packs)?;
    found.retain(|(_, folder)| {
        content::read_manifest(folder).is_some_and(|manifest| {
            manifest
                .uuid()
                .is_some_and(|u| u.eq_ignore_ascii_case(uuid))
        })
    });
    Ok(found)
}

/// Moves the pack at `waiting` into the folder `packs` and those in `replaced` to `temp`, and returns the new pack's
/// id. On an error, moves everything back as far as that works. Calls `reached` after every rename, moving back
/// included.
fn swap(
    waiting: &Path,
    packs: &Path,
    uuid: &str,
    mut replaced: Vec<(String, PathBuf)>,
    temp: &Path,
    reached: &mut dyn FnMut(Step),
) -> io::Result<String> {
    let mut rename = |from: &Path, to: &Path, how: RenameFlags| -> io::Result<()> {
        renameat_with(CWD, from, CWD, to, how)?;
        reached(Step::PackMoved);
        Ok(())
    };

    let mut number = 1;
    let (id, how) = loop {
        let name = match number {
            1 => uuid.to_owned(),
            _ => format!("{uuid}-{number}"),
        };
        let same_name = replaced
            .iter()
            .position(|(id, _)| id.eq_ignore_ascii_case(&name));
        if let Some(at) = same_name {
            let (id, folder) = replaced.swap_remove(at);
            rename(waiting, &folder, RenameFlags::EXCHANGE)?;
            break (id, RenameFlags::EXCHANGE);
        }
        match rename(waiting, &packs.join(&name), RenameFlags::NOREPLACE) {
            Ok(()) => break (name, RenameFlags::NOREPLACE),
            Err(error) if error.kind() == io::ErrorKind::AlreadyExists => number += 1,
            Err(error) => return Err(error),
        }
    };

    let mut undo = vec![(packs.join(&id), waiting.to_path_buf(), how)];
    for (n, (_, folder)) in replaced.into_iter().enumerate() {
        let out = temp.join(n.to_string());
        if let Err(error) = rename(&folder, &out, RenameFlags::NOREPLACE) {
            // Last move first, so the new pack leaves only once every pack it replaced is back.
            let _ = undo
                .iter()
                .rev()
                .try_for_each(|(from, to, how)| rename(from, to, *how));
            return Err(error);
        }
        undo.push((out, folder, RenameFlags::NOREPLACE));
    }
    Ok(id)
}
