//! `package`, `versionCode`, `versionName` and `split` from an APK's binary `AndroidManifest.xml`.
//!
//! APKs are untrusted input. The manifest entry's size is checked against [`MAX_MANIFEST_BYTES`] before any of
//! it is read, the reader never panics on malformed bytes, and errors carry offsets, indices and sizes but no
//! text from the file. Values that reach the terminal or the UI pass a character check here, once.

pub(in crate::apk) mod axml;

use std::fmt;
use std::fs::File;
use std::io::{self, BufReader, Read, Seek};
use std::path::Path;

use zip::ZipArchive;
use zip::result::ZipError;

use super::MANIFEST_ENTRY;

/// Real manifests are tens of kilobytes; anything far beyond that is not one.
pub const MAX_MANIFEST_BYTES: u64 = 1024 * 1024;

/// Android limits package and split names to 255 characters.
pub const MAX_PACKAGE_LEN: usize = 255;

/// Real version names are about ten characters, such as `1.21.72.01`. Same limit as the version list.
pub const MAX_VERSION_NAME_LEN: usize = 64;

/// The four values bmac reads from an APK's manifest.
///
/// Fields are private so that every value has passed the checks in this module.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ApkInfo {
    package: String,
    version_code: u32,
    version_name: Option<String>,
    split: Option<String>,
}

impl ApkInfo {
    /// Matches `^[A-Za-z0-9_]+(\.[A-Za-z0-9_]+)*$`, at most [`MAX_PACKAGE_LEN`] bytes.
    pub fn package(&self) -> &str {
        &self.package
    }

    /// The typed integer value of `android:versionCode`.
    pub fn version_code(&self) -> u32 {
        self.version_code
    }

    /// Matches `^[0-9A-Za-z][0-9A-Za-z.+-]{0,63}$`. Split APKs often have none.
    pub fn version_name(&self) -> Option<&str> {
        self.version_name.as_deref()
    }

    /// The split name, such as `config.arm64_v8a`; `None` for a base APK. Same characters as the package.
    pub fn split(&self) -> Option<&str> {
        self.split.as_deref()
    }
}

/// One `name<TAB>value` line per field, in the order package, versionCode, versionName, split. A missing
/// value prints as `-`, which no checked value can be.
impl fmt::Display for ApkInfo {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        writeln!(f, "package\t{}", self.package)?;
        writeln!(f, "versionCode\t{}", self.version_code)?;
        writeln!(f, "versionName\t{}", self.version_name().unwrap_or("-"))?;
        write!(f, "split\t{}", self.split().unwrap_or("-"))
    }
}

/// Reads the manifest of the APK at `path`.
pub fn read_info(path: &Path) -> Result<ApkInfo, ApkError> {
    let file = File::open(path).map_err(ApkError::Open)?;
    read_info_from(BufReader::new(file))
}

/// Reads the manifest of an APK held by `reader`.
pub fn read_info_from<R: Read + Seek>(reader: R) -> Result<ApkInfo, ApkError> {
    let mut archive = ZipArchive::new(reader).map_err(ApkError::Zip)?;
    read_manifest(&mut archive).map(|(_, info)| info)
}

/// Reads the manifest of an open APK: its bytes, and what they parse to.
pub(in crate::apk) fn read_manifest<R: Read + Seek>(
    archive: &mut ZipArchive<R>,
) -> Result<(Vec<u8>, ApkInfo), ApkError> {
    let entry = archive
        .by_name(MANIFEST_ENTRY)
        .map_err(|error| match error {
            ZipError::FileNotFound => ApkError::NoManifest,
            other => ApkError::Zip(other),
        })?;
    let claimed = entry.size();
    let bytes = read_entry_bytes(entry, claimed)?;
    let info = parse(&bytes).map_err(ApkError::Manifest)?;
    Ok((bytes, info))
}

/// Reads and parses a manifest entry whose zip directory gives `claimed` as its size.
#[cfg(test)]
fn read_entry(entry: impl Read, claimed: u64) -> Result<ApkInfo, ApkError> {
    let bytes = read_entry_bytes(entry, claimed)?;
    parse(&bytes).map_err(ApkError::Manifest)
}

/// Reads a manifest entry whose zip directory gives `claimed` as its size, at most one byte past the limit.
fn read_entry_bytes(mut entry: impl Read, claimed: u64) -> Result<Vec<u8>, ApkError> {
    if claimed > MAX_MANIFEST_BYTES {
        return Err(ApkError::Manifest(ManifestError::TooLarge {
            size: claimed,
        }));
    }
    // `claimed` comes from the zip directory. Whatever the entry really holds, the read stops one byte past
    // the limit and `parse` refuses that byte.
    let mut bytes = Vec::with_capacity(claimed as usize);
    entry
        .by_ref()
        .take(MAX_MANIFEST_BYTES + 1)
        .read_to_end(&mut bytes)
        .map_err(ApkError::Read)?;
    Ok(bytes)
}

/// Parses a binary `AndroidManifest.xml`.
pub fn parse(data: &[u8]) -> Result<ApkInfo, ManifestError> {
    let size = data.len() as u64;
    if size > MAX_MANIFEST_BYTES {
        return Err(ManifestError::TooLarge { size });
    }
    axml::parse(data)
}

#[derive(Debug)]
pub enum ApkError {
    Open(io::Error),
    /// Not a zip file, or a zip that the reader cannot handle.
    Zip(ZipError),
    NoManifest,
    Read(io::Error),
    Manifest(ManifestError),
}

impl fmt::Display for ApkError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Open(error) => write!(f, "could not open the APK: {error}"),
            Self::Zip(error) => write!(f, "the APK is not a readable zip file: {error}"),
            Self::NoManifest => write!(f, "the APK has no {MANIFEST_ENTRY}"),
            Self::Read(error) => write!(f, "could not read {MANIFEST_ENTRY}: {error}"),
            Self::Manifest(error) => write!(f, "{MANIFEST_ENTRY}: {error}"),
        }
    }
}

impl std::error::Error for ApkError {
    fn source(&self) -> Option<&(dyn std::error::Error + 'static)> {
        match self {
            Self::Open(error) | Self::Read(error) => Some(error),
            Self::Zip(error) => Some(error),
            Self::NoManifest => None,
            Self::Manifest(error) => Some(error),
        }
    }
}

/// What is wrong with a binary manifest. Holds no text from it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ManifestError {
    /// Bigger than [`MAX_MANIFEST_BYTES`].
    TooLarge {
        size: u64,
    },
    /// The input stops before the size its header gives.
    Truncated {
        length: usize,
    },
    /// The first chunk is not an XML chunk.
    NotBinaryXml,
    /// A chunk, or a value inside one, does not fit in the chunk around it.
    BadChunk {
        offset: usize,
    },
    /// No string pool before the first element.
    NoStringPool,
    BadStringPool {
        offset: usize,
    },
    /// A string index that is out of range, points outside the pool, or is not valid UTF-8 or UTF-16.
    BadString {
        index: u32,
    },
    NoElement,
    /// The first element is not `<manifest>`.
    NotManifest,
    Attribute {
        name: &'static str,
        problem: AttributeProblem,
    },
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum AttributeProblem {
    Missing,
    Repeated,
    /// Not a literal string, for example a resource reference.
    NotAString,
    NotAnInteger,
    /// Too long, or has characters outside the allowed set.
    Refused,
}

impl fmt::Display for ManifestError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::TooLarge { size } => write!(
                f,
                "is {size} bytes, more than the {MAX_MANIFEST_BYTES} bytes allowed"
            ),
            Self::Truncated { length } => write!(f, "ends early, after {length} bytes"),
            Self::NotBinaryXml => f.write_str("is not binary XML"),
            Self::BadChunk { offset } => write!(f, "the chunk at byte {offset} is malformed"),
            Self::NoStringPool => f.write_str("has no string pool before its first element"),
            Self::BadStringPool { offset } => {
                write!(f, "the string pool at byte {offset} is malformed")
            }
            Self::BadString { index } => write!(f, "string {index} of the string pool is invalid"),
            Self::NoElement => f.write_str("has no element"),
            Self::NotManifest => f.write_str("the first element is not <manifest>"),
            Self::Attribute { name, problem } => write!(f, "attribute {name} {problem}"),
        }
    }
}

impl fmt::Display for AttributeProblem {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(match self {
            Self::Missing => "is missing",
            Self::Repeated => "appears more than once",
            Self::NotAString => "is not a literal string",
            Self::NotAnInteger => "is not an integer",
            Self::Refused => "is too long or has characters that are not allowed",
        })
    }
}

impl std::error::Error for ManifestError {}

#[cfg(test)]
mod tests;
