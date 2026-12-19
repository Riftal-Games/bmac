//! The game version list from upstream's versiondb repository.
//!
//! The list is fetched at run time and never stored in this repo: the versiondb repository has no licence.
//! Each entry is `[versionCode, versionName, isBeta]`, with an optional fourth value: the top of a
//! "roll forward" range of version codes that starts at `versionCode`.

use std::fmt;

use serde::Serialize;
use serde_json::Value;

use crate::compat;
use crate::endpoints::Endpoints;
use crate::http::{Http, HttpError};

/// The list for the only ABI bmac runs: arm64 on Apple silicon.
pub const LIST_FILE: &str = "versions.arm64-v8a.json.min";

/// The real list is about 11 KB; anything far beyond that is not a version list.
const MAX_LIST_BYTES: u64 = 4 * 1024 * 1024;

/// Real names are at most 11 characters, such as `1.26.71.1`.
const MAX_NAME_LEN: usize = 64;

/// One entry of the version list. Fields are private so that every value has passed the name check in
/// [`RemoteVersion::new`]: code outside this module can neither build one directly nor change its name.
///
/// ```compile_fail,E0451
/// let version = launcher_core::versiondb::RemoteVersion {
///     name: "1.0\u{1b}[31m".to_owned(),
///     code: 1,
///     beta: false,
///     roll_forward_to: None,
///     runs_on_this_mac: true,
/// };
/// ```
///
/// ```compile_fail,E0616
/// let mut version = launcher_core::versiondb::parse_list(br#"[[1,"1.0",0]]"#).unwrap().remove(0);
/// version.name = "1.0\u{1b}[31m".to_owned();
/// ```
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct RemoteVersion {
    name: String,
    code: u64,
    beta: bool,
    #[serde(skip_serializing)]
    roll_forward_to: Option<u64>,
    runs_on_this_mac: bool,
}

impl RemoteVersion {
    /// Fails with [`EntryProblem::Name`] unless `name` matches `^[0-9A-Za-z][0-9A-Za-z.+-]{0,63}$`.
    pub fn new(name: &str, code: u64, beta: bool) -> Result<Self, EntryProblem> {
        if !is_safe_name(name) {
            return Err(EntryProblem::Name);
        }
        Ok(Self {
            name: name.to_owned(),
            code,
            beta,
            roll_forward_to: None,
            runs_on_this_mac: compat::runs_on_this_mac(name),
        })
    }

    pub fn name(&self) -> &str {
        &self.name
    }

    pub fn code(&self) -> u64 {
        self.code
    }

    pub fn beta(&self) -> bool {
        self.beta
    }

    /// Whether bmac can launch it: the launch module has a recipe for this exact name
    /// ([`compat::runs_on_this_mac`]). Says nothing about betas, which also need the account to be in the Play
    /// beta programme.
    pub fn runs_on_this_mac(&self) -> bool {
        self.runs_on_this_mac
    }

    /// Highest version code of the roll-forward range starting at `code`, when the entry has one.
    pub fn roll_forward_to(&self) -> Option<u64> {
        self.roll_forward_to
    }
}

/// Downloads the arm64 version list and returns its entries in file order.
pub fn fetch_remote(
    http: &Http,
    endpoints: &Endpoints,
) -> Result<Vec<RemoteVersion>, VersionDbError> {
    let body = http
        .get_bytes(&list_url(endpoints), MAX_LIST_BYTES)
        .map_err(VersionDbError::Http)?;
    parse_list(&body).map_err(VersionDbError::Parse)
}

/// The version code of the entry named exactly `name` in the downloaded list. Fails with
/// [`VersionDbError::NotListed`] when no entry has that name.
pub fn code_of(http: &Http, endpoints: &Endpoints, name: &str) -> Result<u64, VersionDbError> {
    fetch_remote(http, endpoints)?
        .iter()
        .find(|version| version.name() == name)
        .map(RemoteVersion::code)
        .ok_or(VersionDbError::NotListed)
}

pub fn list_url(endpoints: &Endpoints) -> String {
    format!("{}/{LIST_FILE}", endpoints.versiondb.trim_end_matches('/'))
}

/// Parses a version list. Errors say where the list is wrong, never what it contains.
pub fn parse_list(body: &[u8]) -> Result<Vec<RemoteVersion>, ParseError> {
    let value: Value = serde_json::from_slice(body).map_err(|error| ParseError::NotJson {
        line: error.line(),
        column: error.column(),
    })?;
    let Value::Array(entries) = value else {
        return Err(ParseError::NotAList);
    };
    entries
        .iter()
        .enumerate()
        .map(|(index, entry)| {
            parse_entry(entry).map_err(|problem| ParseError::Entry { index, problem })
        })
        .collect()
}

fn parse_entry(entry: &Value) -> Result<RemoteVersion, EntryProblem> {
    let Value::Array(fields) = entry else {
        return Err(EntryProblem::NotAList);
    };
    if !(3..=4).contains(&fields.len()) {
        return Err(EntryProblem::Length(fields.len()));
    }
    let code = fields[0].as_u64().ok_or(EntryProblem::Code)?;
    let name = fields[1].as_str().ok_or(EntryProblem::Name)?;
    let beta = match fields[2].as_u64() {
        Some(0) => false,
        Some(1) => true,
        _ => return Err(EntryProblem::Beta),
    };
    // Upstream ignores a fourth value that does not lie above the version code.
    let roll_forward_to = match fields.get(3) {
        None => None,
        Some(value) => {
            let top = value.as_u64().ok_or(EntryProblem::RollForward)?;
            (top > code).then_some(top)
        }
    };
    let mut version = RemoteVersion::new(name, code, beta)?;
    version.roll_forward_to = roll_forward_to;
    Ok(version)
}

/// Whether `name` matches `^[0-9A-Za-z][0-9A-Za-z.+-]{0,63}$`.
///
/// Names come from a remote file and reach the terminal and the UI, so anything that could carry control
/// characters or escape sequences is refused here, once, rather than escaped at every place that prints.
fn is_safe_name(name: &str) -> bool {
    let bytes = name.as_bytes();
    let Some((first, rest)) = bytes.split_first() else {
        return false;
    };
    bytes.len() <= MAX_NAME_LEN
        && first.is_ascii_alphanumeric()
        && rest
            .iter()
            .all(|byte| byte.is_ascii_alphanumeric() || matches!(byte, b'.' | b'-' | b'+'))
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ParseError {
    NotJson { line: usize, column: usize },
    NotAList,
    Entry { index: usize, problem: EntryProblem },
}

/// What is wrong with one entry. Holds no text from the entry.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum EntryProblem {
    NotAList,
    /// The entry has this many values instead of 3 or 4.
    Length(usize),
    Code,
    Name,
    Beta,
    RollForward,
}

impl fmt::Display for ParseError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::NotJson { line, column } => {
                write!(
                    f,
                    "the version list is not valid JSON (line {line}, column {column})"
                )
            }
            Self::NotAList => f.write_str("the version list is not a JSON array"),
            Self::Entry { index, problem } => write!(f, "version list entry {index}: {problem}"),
        }
    }
}

impl fmt::Display for EntryProblem {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::NotAList => f.write_str("not an array"),
            Self::Length(length) => write!(f, "has {length} values, expected 3 or 4"),
            Self::Code => f.write_str("version code is not a non-negative integer"),
            Self::Name => f.write_str(
                "version name is missing, longer than 64 characters or has characters other than \
                 letters, digits, '.', '-' and '+'",
            ),
            Self::Beta => f.write_str("beta flag is not 0 or 1"),
            Self::RollForward => f.write_str("roll-forward value is not a non-negative integer"),
        }
    }
}

impl std::error::Error for ParseError {}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum VersionDbError {
    Http(HttpError),
    Parse(ParseError),
    /// No entry has the name asked for.
    NotListed,
}

impl fmt::Display for VersionDbError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Http(error) => write!(f, "could not download the version list: {error}"),
            Self::Parse(error) => error.fmt(f),
            Self::NotListed => f.write_str("the version is not in the version list"),
        }
    }
}

impl std::error::Error for VersionDbError {}

#[cfg(test)]
mod tests;
