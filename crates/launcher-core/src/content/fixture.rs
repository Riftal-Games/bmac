//! Tiny worlds and packs for tests, zipped at test time, and a stand-in for a running game. Test code only, behind the `fixtures` feature. Nothing
//! here comes from the game: `level.dat` is a few made-up bytes, which bmac never parses.
//!
//! `prefix` goes in front of every entry name: `""` for files at the archive's root, `"My World/"` for files in one
//! top folder. For other entries, or damaged ones, use the general builders re-exported here.

use std::fs;
use std::os::unix::fs::symlink;
use std::path::Path;
use std::process::{Child, Command};

pub use crate::apk::fixture::{Entry, Patch, patch_entry, zip, zip_entries};
use crate::{gamebundle, launch};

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

/// `zip`, one made here without a comment, with `count` as the number of entries its end record states.
pub fn stating(mut zip: Vec<u8>, count: u16) -> Vec<u8> {
    let end = zip.len() - 22;
    zip[end + 8..end + 10].copy_from_slice(&count.to_le_bytes());
    zip[end + 10..end + 12].copy_from_slice(&count.to_le_bytes());
    zip
}

/// `zip`, one made here without a comment, with a zip64 end record that states `count` entries, or the number it has.
pub fn zip64(mut zip: Vec<u8>, count: Option<u64>) -> Vec<u8> {
    let mut end = zip.split_off(zip.len() - 22);
    let at = zip.len() as u64;
    let field = |from: usize, len: usize| {
        let mut bytes = [0; 8];
        bytes[..len].copy_from_slice(&end[from..from + len]);
        u64::from_le_bytes(bytes)
    };
    let count = count.unwrap_or(field(10, 2));
    zip.extend(b"PK\x06\x06");
    zip.extend(44u64.to_le_bytes());
    zip.extend([45, 0, 45, 0]);
    zip.extend([0; 8]);
    for value in [count, count, field(12, 4), field(16, 4)] {
        zip.extend(value.to_le_bytes());
    }
    zip.extend(b"PK\x06\x07");
    zip.extend([0; 4]);
    zip.extend(at.to_le_bytes());
    zip.extend(1u32.to_le_bytes());
    end[8..20].fill(0xFF);
    zip.extend(end);
    zip
}

/// `zip`, one made here without a comment, with `comment`.
pub fn with_comment(mut zip: Vec<u8>, comment: &[u8]) -> Vec<u8> {
    zip.truncate(zip.len() - 2);
    zip.extend((comment.len() as u16).to_le_bytes());
    zip.extend(comment);
    zip
}

/// A stand-in for a profile's running game: `/bin/sleep` under the game's executable path, which is how bmac knows
/// its game, and the record a launch writes. Killed when dropped; the record stays, stale.
pub struct FakeGame(Child);

impl FakeGame {
    /// Starts it in the data folder `data_dir` as the game of the profile `profile_id`.
    pub fn start(data_dir: &Path, profile_id: &str) -> Self {
        let executable = gamebundle::Part::Executable.path(&gamebundle::bundle_dir(data_dir));
        fs::create_dir_all(executable.parent().unwrap()).unwrap();
        symlink("/bin/sleep", &executable).unwrap();
        let game = Self(Command::new(executable).arg("60").spawn().unwrap());
        let started = start_time(game.0.id());
        let record = serde_json::json!({
            "schema": 1,
            "pid": game.0.id(),
            "started": started,
            "profile": profile_id,
            "log": "/nowhere.log",
            "owner": std::process::id(),
            "owner_started": start_time(std::process::id()),
        });
        fs::write(data_dir.join(launch::RUNNING_FILE), record.to_string()).unwrap();
        let found = launch::running(data_dir).unwrap();
        assert!(found.is_some(), "the stand-in does not read as running");
        game
    }
}

impl Drop for FakeGame {
    fn drop(&mut self) {
        let _ = self.0.kill();
        let _ = self.0.wait();
    }
}

/// `ps -o lstart` for `pid`, as bmac records it.
fn start_time(pid: u32) -> String {
    let output = Command::new("/bin/ps")
        .args(["-p", &pid.to_string(), "-o", "lstart="])
        .env_clear()
        .envs([("LC_ALL", "C"), ("TZ", "UTC0")])
        .output()
        .unwrap();
    let text = String::from_utf8(output.stdout).unwrap();
    text.split_whitespace().collect::<Vec<_>>().join(" ")
}
