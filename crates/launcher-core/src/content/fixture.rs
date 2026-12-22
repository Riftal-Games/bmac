//! Tiny worlds and packs for tests, zipped at test time. Test code only, behind the `fixtures` feature. Nothing
//! here comes from the game: `level.dat` is a few made-up bytes, which bmac never parses.
//!
//! `prefix` goes in front of every entry name: `""` for files at the archive's root, `"My World/"` for files in one
//! top folder. For other entries, or damaged ones, use the general builders re-exported here.

pub use crate::apk::fixture::{Entry, Patch, patch_entry, zip, zip_entries};

/// What a fixture world's `level.dat` holds.
pub const LEVEL_DAT: &[u8] = b"bmac fixture level";

/// A `.mcworld`: `level.dat`, `levelname.txt` with `name`, and one file under `db/`.
pub fn world_zip(prefix: &str, name: &str) -> Vec<u8> {
    zip(&[
        (&format!("{prefix}level.dat"), LEVEL_DAT),
        (&format!("{prefix}levelname.txt"), name.as_bytes()),
        (&format!("{prefix}db/CURRENT"), b"MANIFEST-000001\n"),
    ])
}

/// A `.mcpack`: a `manifest.json` with one module of `module_type` (`resources`, `data`, ...), and one text file.
pub fn pack_zip(prefix: &str, name: &str, uuid: &str, module_type: &str) -> Vec<u8> {
    let manifest = serde_json::json!({
        "format_version": 2,
        "header": {"name": name, "uuid": uuid, "version": [1, 0, 0]},
        "modules": [{
            "type": module_type,
            "uuid": "00000000-0000-4000-8000-000000000001",
            "version": [1, 0, 0],
        }],
    });
    zip(&[
        (
            &format!("{prefix}manifest.json"),
            manifest.to_string().as_bytes(),
        ),
        (
            &format!("{prefix}texts/en_US.lang"),
            b"fixture.key=Fixture\n",
        ),
    ])
}
