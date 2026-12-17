//! Zip entry names: which ones are safe to turn into a path, and where the game layout puts them.

use std::fmt;

/// APFS stores at most 255 bytes of UTF-8 per name.
pub const MAX_COMPONENT_BYTES: usize = 255;

/// Far longer than any path in a game APK, and well under macOS's 1024-byte `PATH_MAX` once the data folder is
/// in front.
pub const MAX_NAME_BYTES: usize = 512;

/// Why an entry name is refused. Holds no text from the name.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum NameProblem {
    Empty,
    NotUtf8,
    /// Starts with `/`.
    Absolute,
    /// Holds a `\`, which other zip tools read as a separator.
    Backslash,
    /// Holds NUL or another control character.
    Control,
    /// Has an empty component, such as `a//b`.
    EmptyComponent,
    /// Has a `.` or `..` component.
    DotComponent,
    TooLong,
}

impl fmt::Display for NameProblem {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(match self {
            Self::Empty => "is empty",
            Self::NotUtf8 => "is not UTF-8",
            Self::Absolute => "is an absolute path",
            Self::Backslash => "holds a backslash",
            Self::Control => "holds a control character",
            Self::EmptyComponent => "has an empty path component",
            Self::DotComponent => "has a . or .. path component",
            Self::TooLong => "is too long",
        })
    }
}

/// A checked entry name.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct EntryName<'a> {
    /// The path components, none empty, `.` or `..`.
    pub components: Vec<&'a str>,
    /// Whether the name ended with `/`, which marks a directory entry.
    pub is_dir: bool,
}

/// Checks a raw zip entry name. Every entry of an APK goes through this, used by the layout or not.
pub fn check(raw: &[u8]) -> Result<EntryName<'_>, NameProblem> {
    if raw.is_empty() {
        return Err(NameProblem::Empty);
    }
    let name = std::str::from_utf8(raw).map_err(|_| NameProblem::NotUtf8)?;
    if name.chars().any(char::is_control) {
        return Err(NameProblem::Control);
    }
    if name.contains('\\') {
        return Err(NameProblem::Backslash);
    }
    if name.starts_with('/') {
        return Err(NameProblem::Absolute);
    }
    if name.len() > MAX_NAME_BYTES {
        return Err(NameProblem::TooLong);
    }
    let (body, is_dir) = match name.strip_suffix('/') {
        Some(body) => (body, true),
        None => (name, false),
    };
    let mut components = Vec::new();
    for component in body.split('/') {
        match component {
            "" => return Err(NameProblem::EmptyComponent),
            "." | ".." => return Err(NameProblem::DotComponent),
            _ if component.len() > MAX_COMPONENT_BYTES => return Err(NameProblem::TooLong),
            _ => components.push(component),
        }
    }
    Ok(EntryName { components, is_dir })
}

/// Where a file entry goes in the game folder, as path components, or `None` for an entry the game does not
/// use. The rules follow upstream's extractor (ADR-002 step 6). The manifest is handled apart: only the base
/// APK's is kept.
pub fn destination<'a>(components: &[&'a str]) -> Option<Vec<&'a str>> {
    match components {
        ["assets", rest @ ..] | ["lib", rest @ ..] if !rest.is_empty() => Some(components.to_vec()),
        ["res", "raw", rest @ ..] if !rest.is_empty() => {
            let mut out = vec!["assets"];
            out.extend_from_slice(rest);
            Some(out)
        }
        ["res", "drawable-xxxhdpi-v4", "icon.png"] => Some(vec!["assets", "icon.png"]),
        _ => None,
    }
}
