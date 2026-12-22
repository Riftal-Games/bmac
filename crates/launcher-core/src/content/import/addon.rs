//! Finds the worlds and packs in an unpacked `.mcaddon`.
//!
//! With a `manifest.json` at its root, the whole file is one pack. Without one, each of these at the root is an item,
//! in the order of their names:
//!
//! - a `.mcpack` or `.mcworld` file, unpacked here and read as one picked on its own is;
//! - a folder holding a `manifest.json`, which is a pack.
//!
//! Everything else is left out: other files, folders without a `manifest.json` (a world's among them), add-ons in the
//! add-on, and names that start with `.`, such as the `._name.mcpack` macOS puts beside a file for its metadata. A file inside one of the unpacked files is never unpacked, so archives go one level deep.
//!
//! An item that cannot be added refuses the whole file. So do two packs of one kind with one uuid, which a profile
//! cannot both have: the second would replace the first.

#[cfg(test)]
mod tests;

use std::fs;
use std::path::Path;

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
    let holds_manifest = |folder: &Path| content::regular(&folder.join(MANIFEST_FILE)).is_some();
    if holds_manifest(addon.path()) {
        return Ok(vec![Item::Pack(pack::check(addon.path())?)]);
    }

    let mut entries = fs::read_dir(addon.path())
        .and_then(Iterator::collect::<Result<Vec<_>, _>>)
        .map_err(ContentError::Read)?;
    entries.sort_by_key(fs::DirEntry::file_name);
    let mut items: Vec<Item> = Vec::new();
    for (n, entry) in entries.iter().enumerate() {
        if entry.file_name().as_encoded_bytes().starts_with(b".") {
            continue;
        }
        let path = entry.path();
        let item = if entry.file_type().map_err(ContentError::Read)?.is_dir() {
            if !holds_manifest(&path) {
                continue;
            }
            Item::Pack(pack::check(&path)?)
        } else {
            let Some(kind @ (FileKind::World | FileKind::Pack)) = FileKind::of(&path) else {
                continue;
            };
            let root = temp.join(format!("nested-{n}"));
            fs::create_dir(&root).map_err(ContentError::Write)?;
            addon.unpack_inner(&path, &root, limits)?;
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
    if items.is_empty() {
        return Err(ContentError::NotContent);
    }
    Ok(items)
}
