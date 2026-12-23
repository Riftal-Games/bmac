//! All launcher logic. No Tauri imports: everything here is reachable from the `bmac` CLI.

pub mod apk;
pub mod compat;
pub mod content;
pub mod download;
pub mod endpoints;
pub mod gamebundle;
pub mod google;
pub mod http;
pub mod install;
pub mod installed;
pub mod keychain;
pub mod launch;
pub mod launch_files;
pub mod paths;
pub mod profiles;
pub mod version_import;
pub mod versiondb;

/// The launcher's version, shared by the CLI, the Tauri app and the UI.
pub fn app_version() -> &'static str {
    env!("CARGO_PKG_VERSION")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn app_version_is_three_numeric_parts() {
        let parts: Vec<&str> = app_version().split('.').collect();
        assert_eq!(parts.len(), 3, "got {:?}", app_version());
        for part in parts {
            assert!(part.parse::<u64>().is_ok(), "non-numeric part {part:?}");
        }
    }
}
