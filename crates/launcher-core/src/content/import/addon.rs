//! Finds the worlds and packs in an unpacked `.mcaddon`.
//!
//! With a `manifest.json` at its root, the whole file is one pack. Without one, each of these at the root is an item,
//! in the order of their names:
//!
//! - a `.mcpack` or `.mcworld` file, unpacked here and read as one picked on its own is;
//! - a folder holding a `manifest.json`, which is a pack.
//!
//! Where the root has no item and only one folder, as when Finder compresses the add-on's folder, the items are those
//! in that folder. No other folder is looked into.
//!
//! Everything else is left out: other files, folders without a `manifest.json` (a world's among them), add-ons in the
//! add-on, and names that start with `.`, such as the `._name.mcpack` macOS puts beside a file for its metadata. So is
//! the `__MACOSX` folder, which [`archive`](crate::content::archive) never unpacks. A file inside one of the unpacked
//! files is never unpacked, so archives go one level deep.
//!
//! An item that cannot be added refuses the whole file. So do two packs of one kind with one uuid, which a profile
//! cannot both have: the second would replace the first.

#[cfg(test)]
mod tests;

use std::fs::{self, FileType};
use std::path::{Path, PathBuf};

use super::{FileKind, Item, pack};
use crate::content::archive::{Limits, Unpacked};
use crate::content::{self, ContentError, MANIFEST_FILE};

/// The items in the `.mcaddon` unpacked as `addon`, at least one, all checked. The files in it are unpacked into
/// folders of their own in the temp folder `temp`, within what `addon` has left of `limits`.
pub(super) fn items(
    addon: &mut Unpacked,
    temp: &Path,
    limits: &Limits,
) -> Result<Vec<Item>, ContentError> {
    if holds_manifest(addon.path()) {
        return Ok(vec![Item::Pack(pack::check(addon.path())?)]);
    }

    let root = entries(addon.path())?;
    let mut items = items_among(&root, addon, temp, limits)?;
    if items.is_empty() {
        let mut folders = root.iter().filter(|(_, file_type)| file_type.is_dir());
        if let (Some((folder, _)), None) = (folders.next(), folders.next()) {
            items = items_among(&entries(folder)?, addon, temp, limits)?;
        }
    }
    if items.is_empty() {
        return Err(ContentError::NotContent);
    }
    Ok(items)
}

fn holds_manifest(folder: &Path) -> bool {
    content::regular(&folder.join(MANIFEST_FILE)).is_some()
}

/// What `folder` holds, in the order of the names, without those that start with `.`.
fn entries(folder: &Path) -> Result<Vec<(PathBuf, FileType)>, ContentError> {
    let mut found = Vec::new();
    for entry in fs::read_dir(folder).map_err(ContentError::Read)? {
        let entry = entry.map_err(ContentError::Read)?;
        if !entry.file_name().as_encoded_bytes().starts_with(b".") {
            found.push((entry.path(), entry.file_type().map_err(ContentError::Read)?));
        }
    }
    found.sort_by(|(a, _), (b, _)| a.cmp(b));
    Ok(found)
}

/// The items among `entries`, which are all in one folder of the add-on.
fn items_among(
    entries: &[(PathBuf, FileType)],
    addon: &mut Unpacked,
    temp: &Path,
    limits: &Limits,
) -> Result<Vec<Item>, ContentError> {
    let mut items: Vec<Item> = Vec::new();
    for (n, (path, file_type)) in entries.iter().enumerate() {
        let item = if file_type.is_dir() {
            if !holds_manifest(path) {
                continue;
            }
            Item::Pack(pack::check(path)?)
        } else {
            let Some(kind @ (FileKind::World | FileKind::Pack)) = FileKind::of(path) else {
                continue;
            };
            let root = temp.join(format!("nested-{n}"));
            fs::create_dir(&root).map_err(ContentError::Write)?;
            addon.unpack_inner(path, &root, limits)?;
            if kind == FileKind::World {
                Item::world(&root)?
            } else {
                Item::Pack(pack::check(&root)?)
            }
        };
        if let Item::Pack(new) = &item
            && items
                .iter()
                .any(|item| matches!(item, Item::Pack(pack) if pack.same_as(new)))
        {
            return Err(ContentError::RepeatedPack);
        }
        items.push(item);
    }
    Ok(items)
}
