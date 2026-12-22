//! A pack's `manifest.json`, and the `texts/en_US.lang` its name may point into. Both are read from bytes, so a
//! pack on disk and a pack inside an archive read the same way.
//!
//! Pack authors write manifests by hand, some with `//` and `/* */` comments, which JSON does not allow, so
//! comments outside strings are blanked out before `serde_json` reads the text.
//!
//! The strings these files give reach the UI and the tab-separated output of `bmac`, so each is cleaned
//! ([`super::clean_name`]) before it is shown. Three stay as written: [`Manifest::name`], because it may be a key
//! ([`display_name`] gives the cleaned name), and [`Manifest::uuid`] and [`Manifest::module_types`], because they are
//! compared, and cleaning would make different texts equal.

use std::fmt;

use serde_json::Value;

use super::clean_name;

/// The game's file of display texts for English (United States), relative to a pack folder.
pub const EN_US_LANG_FILE: &str = "texts/en_US.lang";

/// What bmac reads from a manifest: its `header`, and the types of its `modules`. Each header field is `None` when
/// the manifest lacks it or has it in a form bmac does not read.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct Manifest {
    name: Option<String>,
    uuid: Option<String>,
    version: Option<String>,
    module_types: Vec<String>,
}

impl Manifest {
    /// `header.name` as written, uncleaned: either the pack's name or a key into `texts/en_US.lang`. Pass it to
    /// [`display_name`] for the name to show.
    pub fn name(&self) -> Option<&str> {
        self.name.as_deref()
    }

    /// `header.uuid` as written, uncleaned and not checked to be a UUID.
    pub fn uuid(&self) -> Option<&str> {
        self.uuid.as_deref()
    }

    /// `header.version` as dotted text, cleaned: `[1, 2, 0]` and `"1.2.0"` both give `1.2.0`. `None` when that cleans
    /// to nothing.
    pub fn version(&self) -> Option<&str> {
        self.version.as_deref()
    }

    /// The `type` of each entry of `modules`, as written and uncleaned. Entries without a text `type` are left out.
    pub fn module_types(&self) -> &[String] {
        &self.module_types
    }
}

/// Why a manifest could not be read.
#[derive(Debug)]
pub enum ManifestError {
    /// The text, once its comments are blanked out, is not JSON.
    NotJson(serde_json::Error),
}

impl fmt::Display for ManifestError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::NotJson(error) => write!(f, "the pack's manifest is not JSON: {error}"),
        }
    }
}

impl std::error::Error for ManifestError {}

/// Reads `bytes`, a whole `manifest.json`. A JSON document without a `header` object reads as a manifest with no
/// header fields.
pub fn parse(bytes: &[u8]) -> Result<Manifest, ManifestError> {
    let bytes = bytes.strip_prefix(b"\xef\xbb\xbf").unwrap_or(bytes);
    let json: Value =
        serde_json::from_slice(&strip_comments(bytes)).map_err(ManifestError::NotJson)?;
    let modules = json.get("modules").and_then(Value::as_array);
    let module_types = modules
        .into_iter()
        .flatten()
        .filter_map(|module| module.get("type")?.as_str())
        .map(str::to_owned)
        .collect();
    let header = |field: &str| json.get("header")?.get(field);
    let text = |field: &str| header(field).and_then(Value::as_str);
    Ok(Manifest {
        name: text("name").map(str::to_owned),
        uuid: text("uuid").map(str::to_owned),
        version: header("version")
            .and_then(version)
            .as_deref()
            .and_then(cleaned),
        module_types,
    })
}

/// The name to show for a pack whose manifest names it `name`: the value of the line keyed `name` in `lang` (the
/// bytes of `texts/en_US.lang`) when there is one, else `name` itself; cleaned. `None` when that cleans to nothing.
pub fn display_name(name: &str, lang: Option<&[u8]>) -> Option<String> {
    lang.and_then(|lang| lang_value(lang, name))
        .and_then(|value| cleaned(&value))
        .or_else(|| cleaned(name))
}

/// The value of the first `key=value` line of `lang` whose key is `key`, with any text from a tab followed by `#`
/// on dropped, as the game treats that as a comment. Lines that are not UTF-8 are skipped. A caller that read only
/// the start of the file passes [`whole_lines`] of it, so a line cut short is not taken for a whole one.
pub fn lang_value(lang: &[u8], key: &str) -> Option<String> {
    let lang = lang.strip_prefix(b"\xef\xbb\xbf").unwrap_or(lang);
    lang.split(|&b| b == b'\n').find_map(|line| {
        let line = std::str::from_utf8(line).ok()?;
        let line = line.strip_suffix('\r').unwrap_or(line);
        let (found, value) = line.split_once('=')?;
        if found.trim() != key {
            return None;
        }
        let value = value.find("\t#").map_or(value, |comment| &value[..comment]);
        Some(value.to_owned())
    })
}

/// `bytes` up to and including its last line break: the lines of a file whose read stopped at a limit that are
/// known to be whole.
pub fn whole_lines(bytes: &[u8]) -> &[u8] {
    bytes
        .iter()
        .rposition(|&b| b == b'\n')
        .map_or(&[], |end| &bytes[..=end])
}

fn cleaned(text: &str) -> Option<String> {
    Some(clean_name(text)).filter(|text| !text.is_empty())
}

/// `[1, 2, 0]` as `1.2.0`, or a string as it is. Any other form, an empty array, or an element that is not a
/// whole number from 0 up gives `None`.
fn version(value: &Value) -> Option<String> {
    match value {
        Value::String(text) => Some(text.clone()),
        Value::Array(parts) if !parts.is_empty() => parts
            .iter()
            .map(|part| part.as_u64().map(|n| n.to_string()))
            .collect::<Option<Vec<_>>>()
            .map(|parts| parts.join(".")),
        _ => None,
    }
}

/// `bytes` with every `//` comment (to the end of its line) and `/* */` comment outside a JSON string replaced by
/// spaces, so the JSON around them keeps its shape. An unclosed `/*` blanks out the rest.
fn strip_comments(bytes: &[u8]) -> Vec<u8> {
    enum State {
        Code,
        Text { escaped: bool },
        LineComment,
        BlockComment,
    }
    let mut out = Vec::with_capacity(bytes.len());
    let mut state = State::Code;
    let mut i = 0;
    while i < bytes.len() {
        let b = bytes[i];
        let next = bytes.get(i + 1).copied();
        match state {
            State::Code => match (b, next) {
                (b'"', _) => {
                    state = State::Text { escaped: false };
                    out.push(b);
                }
                (b'/', Some(b'/')) => {
                    state = State::LineComment;
                    out.extend_from_slice(b"  ");
                    i += 1;
                }
                (b'/', Some(b'*')) => {
                    state = State::BlockComment;
                    out.extend_from_slice(b"  ");
                    i += 1;
                }
                _ => out.push(b),
            },
            State::Text { escaped } => {
                state = match b {
                    b'"' if !escaped => State::Code,
                    b'\\' if !escaped => State::Text { escaped: true },
                    _ => State::Text { escaped: false },
                };
                out.push(b);
            }
            State::LineComment => {
                if b == b'\n' {
                    state = State::Code;
                    out.push(b);
                } else {
                    out.push(b' ');
                }
            }
            State::BlockComment => {
                if (b, next) == (b'*', Some(b'/')) {
                    state = State::Code;
                    out.extend_from_slice(b"  ");
                    i += 1;
                } else {
                    out.push(if b == b'\n' { b'\n' } else { b' ' });
                }
            }
        }
        i += 1;
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    fn read(text: &str) -> Manifest {
        parse(text.as_bytes()).unwrap()
    }

    #[test]
    fn the_header_gives_the_name_uuid_and_version() {
        let manifest = read(
            r#"{"format_version": 2, "header": {"name": "My Pack", "description": "x",
                "uuid": "0c9a6e2c-3f5b-4c8e-9d1a-2b3c4d5e6f70", "version": [1, 2, 0],
                "min_engine_version": [1, 21, 0]}, "modules": []}"#,
        );
        assert_eq!(manifest.name(), Some("My Pack"));
        assert_eq!(
            manifest.uuid(),
            Some("0c9a6e2c-3f5b-4c8e-9d1a-2b3c4d5e6f70")
        );
        assert_eq!(manifest.version(), Some("1.2.0"));
    }

    #[test]
    fn a_version_string_is_kept_as_it_is() {
        let manifest = read(r#"{"header": {"version": "1.2.0"}}"#);
        assert_eq!(manifest.version(), Some("1.2.0"));
    }

    #[test]
    fn a_version_in_another_form_is_none() {
        for version in [
            "3",
            "1.5",
            "null",
            "{}",
            "[]",
            "[1, -2, 0]",
            "[1, 2.5, 0]",
            r#"[1, "2", 0]"#,
            r#""""#,
        ] {
            let manifest = read(&format!(r#"{{"header": {{"version": {version}}}}}"#));
            assert_eq!(manifest.version(), None, "{version}");
        }
    }

    #[test]
    fn a_manifest_without_a_header_or_with_fields_of_other_types_reads_as_none() {
        assert_eq!(read(r#"{"format_version": 2}"#), Manifest::default());
        assert_eq!(read("[]"), Manifest::default());
        assert_eq!(
            read(r#"{"header": {"name": 5, "uuid": ["a"], "version": true}}"#),
            Manifest::default()
        );
    }

    #[test]
    fn module_types_are_read_as_written_with_or_without_a_header() {
        let manifest = read(
            r#"{"modules": [{"type": "resources"}, {"type": "Data "}, {"type": 3}, {}, "script", {"type": "x"}]}"#,
        );
        assert_eq!(manifest.module_types(), ["resources", "Data ", "x"]);
        for text in [
            "{}",
            r#"{"modules": {"type": "data"}}"#,
            r#"{"modules": []}"#,
        ] {
            assert_eq!(read(text).module_types(), [""; 0], "{text}");
        }
    }

    #[test]
    fn line_and_block_comments_outside_strings_are_accepted() {
        let manifest = read(
            "// made by hand\n{\n  /* the header */ \"header\": {\n    \"name\": \"A // not a comment /* nor this */\", // trailing\n    \"uuid\": \"u\\\"//x\", /* multi\n line */ \"version\": [1, /* minor */ 0, 3]\n  }\n}\n// end",
        );
        assert_eq!(manifest.name(), Some("A // not a comment /* nor this */"));
        assert_eq!(manifest.uuid(), Some("u\"//x"));
        assert_eq!(manifest.version(), Some("1.0.3"));
    }

    #[test]
    fn a_byte_order_mark_is_skipped() {
        let mut bytes = b"\xef\xbb\xbf".to_vec();
        bytes.extend_from_slice(br#"{"header": {"name": "Marked"}}"#);
        assert_eq!(parse(&bytes).unwrap().name(), Some("Marked"));
    }

    #[test]
    fn text_that_is_not_json_is_an_error() {
        for text in [
            "",
            "{",
            "{\"header\": /* unclosed {}}",
            "{\"header\": {\"name\": \"x\",}}",
            "not json",
        ] {
            let error = parse(text.as_bytes()).unwrap_err();
            assert!(matches!(error, ManifestError::NotJson(_)), "{text}");
        }
        assert!(parse(b"{\"header\": \xff}").is_err());
    }

    #[test]
    fn the_version_is_cleaned_and_the_uuid_is_not() {
        let manifest = read(r#"{"header": {"uuid": " ab\tcd\u202e ", "version": "\u00a7a1.0\n"}}"#);
        assert_eq!(manifest.uuid(), Some(" ab\tcd\u{202e} "));
        assert_eq!(manifest.version(), Some("1.0"));
        let blank = read(r#"{"header": {"uuid": " \u200b ", "version": "  "}}"#);
        assert_eq!(blank.uuid(), Some(" \u{200b} "));
        assert_eq!(blank.version(), None);
    }

    #[test]
    fn a_name_that_is_a_lang_key_shows_its_value() {
        let lang = b"## comment\npack.description=Things\npack.name=Better Leaves\t#\tcomment\n";
        assert_eq!(
            display_name("pack.name", Some(lang)).as_deref(),
            Some("Better Leaves")
        );
    }

    #[test]
    fn a_name_without_a_lang_value_shows_as_it_is_cleaned() {
        let lang = b"other.key=Value\n";
        assert_eq!(
            display_name("pack.name", Some(lang)).as_deref(),
            Some("pack.name")
        );
        assert_eq!(
            display_name(" \u{a7}bBlue\u{202e} ", None).as_deref(),
            Some("Blue")
        );
        assert_eq!(display_name("\u{a7}a", None), None);
    }

    #[test]
    fn a_lang_value_that_cleans_to_nothing_gives_way_to_the_name() {
        assert_eq!(
            display_name("pack.name", Some(b"pack.name=\t# nothing\n")).as_deref(),
            Some("pack.name")
        );
    }

    #[test]
    fn lang_lines_are_read_with_crlf_a_byte_order_mark_and_bad_lines() {
        let mut lang = b"\xef\xbb\xbfpack.name=First\r\n".to_vec();
        assert_eq!(lang_value(&lang, "pack.name").as_deref(), Some("First"));
        lang = b"bad=\xff\r\nkey=A=B\nkey=Second".to_vec();
        assert_eq!(lang_value(&lang, "bad"), None);
        assert_eq!(lang_value(&lang, "key").as_deref(), Some("A=B"));
        assert_eq!(lang_value(b"no equals sign", "no equals sign"), None);
        assert_eq!(
            lang_value(b"tab=a\tb # c\n", "tab").as_deref(),
            Some("a\tb # c")
        );
    }

    #[test]
    fn whole_lines_ends_at_the_last_line_break() {
        assert_eq!(whole_lines(b"a=1\nb=2\nc=par"), b"a=1\nb=2\n");
        assert_eq!(whole_lines(b"a=1\n"), b"a=1\n");
        assert_eq!(whole_lines(b"no break"), b"");
    }
}
