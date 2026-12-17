//! Binary XML (AXML) reader for the first element of `AndroidManifest.xml`.
//!
//! Parses only chunk headers, the first string pool and the first start element. Every offset and length is
//! checked against the chunk that holds it before use. Strings are decoded only when asked for and only up
//! to a length the caller gives, so a hostile file cannot make the reader allocate or decode more than a
//! few short strings, however many attributes it declares.

use super::{ApkInfo, AttributeProblem, MAX_PACKAGE_LEN, MAX_VERSION_NAME_LEN, ManifestError};

pub(in crate::apk) const RES_STRING_POOL_TYPE: u16 = 0x0001;
pub(in crate::apk) const RES_XML_TYPE: u16 = 0x0003;
pub(in crate::apk) const RES_XML_START_ELEMENT_TYPE: u16 = 0x0102;
pub(in crate::apk) const UTF8_FLAG: u32 = 1 << 8;
pub(in crate::apk) const NO_INDEX: u32 = u32::MAX;
pub(in crate::apk) const TYPE_INT_DEC: u8 = 0x10;
const TYPE_INT_HEX: u8 = 0x11;

const CHUNK_HEADER: usize = 8;
const STRING_POOL_HEADER: usize = 28;
/// `ResXMLTree_attrExt`: ns, name, attributeStart, attributeSize, attributeCount, id, class, style.
const ATTR_EXT: usize = 20;
/// `ResXMLTree_attribute`: ns, name, rawValue, then an 8-byte `Res_value`.
const ATTRIBUTE: usize = 20;

/// Longest attribute or element name compared; longer names cannot match and are never decoded.
const MAX_NAME_LEN: usize = 16;

const PACKAGE: &str = "package";
const VERSION_CODE: &str = "versionCode";
const VERSION_NAME: &str = "versionName";
const SPLIT: &str = "split";

pub(super) fn parse(data: &[u8]) -> Result<ApkInfo, ManifestError> {
    let truncated = ManifestError::Truncated { length: data.len() };
    let declared = u32_at(data, 4).ok_or(truncated.clone())? as usize;
    if declared > data.len() {
        return Err(truncated);
    }
    let file = Chunk::read(data, 0, data.len())?;
    if file.kind != RES_XML_TYPE {
        return Err(ManifestError::NotBinaryXml);
    }
    let mut pool = None;
    let mut offset = file.body;
    while offset < file.end {
        let chunk = Chunk::read(data, offset, file.end)?;
        match chunk.kind {
            RES_STRING_POOL_TYPE if pool.is_none() => {
                pool = Some(StringPool::read(data, &chunk)?);
            }
            RES_XML_START_ELEMENT_TYPE => {
                let pool = pool.as_ref().ok_or(ManifestError::NoStringPool)?;
                return manifest_element(data, &chunk, pool);
            }
            _ => {}
        }
        offset = chunk.end;
    }
    Err(ManifestError::NoElement)
}

/// A chunk whose header and body lie inside its parent. `body` is where the header ends.
struct Chunk {
    kind: u16,
    start: usize,
    body: usize,
    end: usize,
}

impl Chunk {
    fn read(data: &[u8], start: usize, parent_end: usize) -> Result<Self, ManifestError> {
        let bad = ManifestError::BadChunk { offset: start };
        let parent = data.get(..parent_end).ok_or(bad.clone())?;
        let kind = u16_at(parent, start).ok_or(bad.clone())?;
        let header_size = usize::from(u16_at(parent, start + 2).ok_or(bad.clone())?);
        let size = u32_at(parent, start + 4).ok_or(bad.clone())? as usize;
        if header_size < CHUNK_HEADER || size < header_size {
            return Err(bad);
        }
        let end = start
            .checked_add(size)
            .filter(|end| *end <= parent_end)
            .ok_or(bad)?;
        Ok(Self {
            kind,
            start,
            body: start + header_size,
            end,
        })
    }
}

/// `ResStringPool`: a header, `count` u32 offsets, then the strings.
pub(super) struct StringPool<'a> {
    /// The input up to the end of the pool's string data.
    strings: &'a [u8],
    count: u32,
    offsets: usize,
    strings_start: usize,
    utf8: bool,
}

impl<'a> StringPool<'a> {
    #[cfg(test)]
    pub(super) fn read_chunk(data: &'a [u8], offset: usize) -> Result<Self, ManifestError> {
        let chunk = Chunk::read(data, offset, data.len())?;
        Self::read(data, &chunk)
    }

    fn read(data: &'a [u8], chunk: &Chunk) -> Result<Self, ManifestError> {
        let bad = ManifestError::BadStringPool {
            offset: chunk.start,
        };
        if chunk.body - chunk.start < STRING_POOL_HEADER {
            return Err(bad);
        }
        let region = data.get(..chunk.end).ok_or(bad.clone())?;
        let field = |at: usize| u32_at(region, chunk.start + at).ok_or(bad.clone());
        let count = field(8)?;
        let style_count = field(12)?;
        let flags = field(16)?;
        let strings_start = chunk
            .start
            .checked_add(field(20)? as usize)
            .ok_or(bad.clone())?;
        let styles_start = field(24)? as usize;

        let offsets_end = (count as usize)
            .checked_mul(4)
            .and_then(|length| chunk.body.checked_add(length))
            .filter(|end| *end <= chunk.end)
            .ok_or(bad.clone())?;
        if count > 0 && (strings_start < offsets_end || strings_start > chunk.end) {
            return Err(bad);
        }
        let strings_end = if style_count > 0 && styles_start != 0 {
            let styles = chunk.start.checked_add(styles_start).ok_or(bad.clone())?;
            if styles < strings_start || styles > chunk.end {
                return Err(bad);
            }
            styles
        } else {
            chunk.end
        };
        Ok(Self {
            strings: region.get(..strings_end).ok_or(bad)?,
            count,
            offsets: chunk.body,
            strings_start,
            utf8: flags & UTF8_FLAG != 0,
        })
    }

    /// String `index`, or `None` when it is longer than `max` UTF-16 units (UTF-16 pools) or bytes (UTF-8
    /// pools). Such a string is neither checked further nor decoded.
    pub(super) fn string(&self, index: u32, max: usize) -> Result<Option<String>, ManifestError> {
        let bad = ManifestError::BadString { index };
        if index >= self.count {
            return Err(bad);
        }
        let entry = self.offsets + index as usize * 4;
        let offset = u32_at(self.strings, entry).ok_or(bad.clone())? as usize;
        let at = self
            .strings_start
            .checked_add(offset)
            .filter(|at| *at < self.strings.len())
            .ok_or(bad.clone())?;
        if self.utf8 {
            // The UTF-16 length comes first; the byte length that follows is the one needed here.
            let (_, at) = len8(self.strings, at).ok_or(bad.clone())?;
            let (length, at) = len8(self.strings, at).ok_or(bad.clone())?;
            if length > max {
                return Ok(None);
            }
            let bytes = slice(self.strings, at, length).ok_or(bad.clone())?;
            let text = std::str::from_utf8(bytes).map_err(|_| bad)?;
            Ok(Some(text.to_owned()))
        } else {
            let (length, at) = len16(self.strings, at).ok_or(bad.clone())?;
            if length > max {
                return Ok(None);
            }
            let bytes = slice(self.strings, at, length.checked_mul(2).ok_or(bad.clone())?)
                .ok_or(bad.clone())?;
            let units = bytes
                .as_chunks::<2>()
                .0
                .iter()
                .map(|pair| u16::from_le_bytes(*pair));
            char::decode_utf16(units)
                .collect::<Result<String, _>>()
                .map(Some)
                .map_err(|_| bad)
        }
    }
}

/// The raw string index and typed value of one attribute.
#[derive(Clone, Copy)]
struct RawAttribute {
    raw: u32,
    data_type: u8,
    data: u32,
}

fn manifest_element(
    data: &[u8],
    chunk: &Chunk,
    pool: &StringPool<'_>,
) -> Result<ApkInfo, ManifestError> {
    let bad = ManifestError::BadChunk {
        offset: chunk.start,
    };
    let region = data.get(..chunk.end).ok_or(bad.clone())?;
    let ext = chunk.body;
    if slice(region, ext, ATTR_EXT).is_none() {
        return Err(bad);
    }
    let name = u32_at(region, ext + 4).ok_or(bad.clone())?;
    let attribute_start = usize::from(u16_at(region, ext + 8).ok_or(bad.clone())?);
    let attribute_size = usize::from(u16_at(region, ext + 10).ok_or(bad.clone())?);
    let attribute_count = usize::from(u16_at(region, ext + 12).ok_or(bad.clone())?);
    if pool.string(name, MAX_NAME_LEN)?.as_deref() != Some("manifest") {
        return Err(ManifestError::NotManifest);
    }
    if attribute_size < ATTRIBUTE {
        return Err(bad);
    }

    const WANTED: [&str; 4] = [PACKAGE, VERSION_CODE, VERSION_NAME, SPLIT];
    let mut found: [Option<RawAttribute>; 4] = [None; 4];
    for index in 0..attribute_count {
        // At most 65535 * 65535 bytes past `ext`: no overflow on a 64-bit target.
        let at = ext + attribute_start + index * attribute_size;
        if slice(region, at, ATTRIBUTE).is_none() {
            return Err(bad);
        }
        let name_index = u32_at(region, at + 4).ok_or(bad.clone())?;
        let Some(name) = pool.string(name_index, MAX_NAME_LEN)? else {
            continue;
        };
        // Matched regardless of namespace, as upstream does.
        let Some(slot) = WANTED.iter().position(|wanted| *wanted == name) else {
            continue;
        };
        if found[slot].is_some() {
            return Err(attribute_error(WANTED[slot], AttributeProblem::Repeated));
        }
        found[slot] = Some(RawAttribute {
            raw: u32_at(region, at + 8).ok_or(bad.clone())?,
            data_type: *region.get(at + 15).ok_or(bad.clone())?,
            data: u32_at(region, at + 16).ok_or(bad.clone())?,
        });
    }
    let [package, version_code, version_name, split] = found;

    let package = string_value(PACKAGE, package, pool, MAX_PACKAGE_LEN, is_dotted_name)?
        .ok_or(attribute_error(PACKAGE, AttributeProblem::Missing))?;
    let version_code = match version_code {
        None => return Err(attribute_error(VERSION_CODE, AttributeProblem::Missing)),
        Some(value) if matches!(value.data_type, TYPE_INT_DEC | TYPE_INT_HEX) => value.data,
        Some(_) => {
            return Err(attribute_error(
                VERSION_CODE,
                AttributeProblem::NotAnInteger,
            ));
        }
    };
    let version_name = string_value(
        VERSION_NAME,
        version_name,
        pool,
        MAX_VERSION_NAME_LEN,
        is_version_name,
    )?;
    let split = string_value(SPLIT, split, pool, MAX_PACKAGE_LEN, is_dotted_name)?;
    Ok(ApkInfo {
        package,
        version_code,
        version_name,
        split,
    })
}

/// The raw string of an attribute, as upstream reads it (ADR-006). An attribute without one, such as a
/// resource reference or a typed-only string, is refused.
fn string_value(
    name: &'static str,
    attribute: Option<RawAttribute>,
    pool: &StringPool<'_>,
    max: usize,
    allowed: fn(&str) -> bool,
) -> Result<Option<String>, ManifestError> {
    let Some(attribute) = attribute else {
        return Ok(None);
    };
    if attribute.raw == NO_INDEX {
        return Err(attribute_error(name, AttributeProblem::NotAString));
    }
    match pool.string(attribute.raw, max)? {
        Some(value) if allowed(&value) => Ok(Some(value)),
        _ => Err(attribute_error(name, AttributeProblem::Refused)),
    }
}

fn attribute_error(name: &'static str, problem: AttributeProblem) -> ManifestError {
    ManifestError::Attribute { name, problem }
}

/// Whether `value` matches `^[A-Za-z0-9_]+(\.[A-Za-z0-9_]+)*$`.
///
/// Package and split names reach the terminal, the UI and file names, so anything else is refused here.
fn is_dotted_name(value: &str) -> bool {
    value.split('.').all(|part| {
        !part.is_empty()
            && part
                .bytes()
                .all(|byte| byte.is_ascii_alphanumeric() || byte == b'_')
    })
}

/// Whether `value` matches `^[0-9A-Za-z][0-9A-Za-z.+-]*$`, the rule the version list applies to names.
///
/// The version folder is named after versionName, so the name must stay a single safe path segment.
fn is_version_name(value: &str) -> bool {
    let Some((first, rest)) = value.as_bytes().split_first() else {
        return false;
    };
    first.is_ascii_alphanumeric()
        && rest
            .iter()
            .all(|byte| byte.is_ascii_alphanumeric() || matches!(byte, b'.' | b'-' | b'+'))
}

fn slice(data: &[u8], at: usize, length: usize) -> Option<&[u8]> {
    data.get(at..at.checked_add(length)?)
}

fn u16_at(data: &[u8], at: usize) -> Option<u16> {
    let bytes = slice(data, at, 2)?;
    Some(u16::from_le_bytes([bytes[0], bytes[1]]))
}

fn u32_at(data: &[u8], at: usize) -> Option<u32> {
    let bytes = slice(data, at, 4)?;
    Some(u32::from_le_bytes([bytes[0], bytes[1], bytes[2], bytes[3]]))
}

/// A UTF-8 pool length: one byte, or two when the high bit of the first is set. Returns the length and the
/// offset after it.
fn len8(data: &[u8], at: usize) -> Option<(usize, usize)> {
    let first = usize::from(*data.get(at)?);
    if first & 0x80 == 0 {
        return Some((first, at + 1));
    }
    let second = usize::from(*data.get(at + 1)?);
    Some((((first & 0x7f) << 8) | second, at + 2))
}

/// A UTF-16 pool length: one unit, or two when the high bit of the first is set.
fn len16(data: &[u8], at: usize) -> Option<(usize, usize)> {
    let first = usize::from(u16_at(data, at)?);
    if first & 0x8000 == 0 {
        return Some((first, at + 2));
    }
    let second = usize::from(u16_at(data, at + 2)?);
    Some((((first & 0x7fff) << 16) | second, at + 4))
}
