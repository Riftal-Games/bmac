//! Android APK files: reading what bmac needs from them.

pub mod extract;
#[cfg(any(test, feature = "fixtures"))]
#[doc(hidden)]
pub mod fixture;
pub mod manifest;
pub mod remote;
pub mod signature;

pub use manifest::{ApkError, ApkInfo, read_info, read_info_from};

/// The zip entry that holds the binary manifest.
pub const MANIFEST_ENTRY: &str = "AndroidManifest.xml";
