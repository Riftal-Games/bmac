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
