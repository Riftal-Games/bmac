//! Synthetic APKs for tests: a tiny binary manifest for a made-up, non-game package, zipped, and helpers that
//! build zips with chosen entries or damage their headers in ways a zip writer refuses to.
//!
//! Test code only, behind the `fixtures` feature. Nothing here comes from a real APK. The manifest uses the
//! chunk layout Android's build tools write (string pool, resource map, namespace, `<manifest>`, end chunks),
//! and `tests/apk_info.rs` checks it against a third-party reader so that bmac's reader and writer cannot
//! agree on a wrong format.

pub(super) mod signing;

use std::io::{Cursor, Write};

use zip::write::SimpleFileOptions;
use zip::{CompressionMethod, ZipWriter};

#[cfg(debug_assertions)]
pub use signing::trusted_signer;
#[cfg(debug_assertions)]
pub(crate) use signing::trusted_signers_certificate;
pub use signing::{KeyKind, Scheme, Signer};

use super::MANIFEST_ENTRY;
use super::manifest::axml::{
    NO_INDEX, RES_STRING_POOL_TYPE, RES_XML_START_ELEMENT_TYPE, RES_XML_TYPE, TYPE_INT_DEC,
    UTF8_FLAG,
};

const RES_XML_START_NAMESPACE_TYPE: u16 = 0x0100;
const RES_XML_END_NAMESPACE_TYPE: u16 = 0x0101;
const RES_XML_END_ELEMENT_TYPE: u16 = 0x0103;
const RES_XML_RESOURCE_MAP_TYPE: u16 = 0x0180;
const TYPE_REFERENCE: u8 = 0x01;
const TYPE_STRING: u8 = 0x03;

const ANDROID_PREFIX: &str = "android";
const ANDROID_URI: &str = "http://schemas.android.com/apk/res/android";

/// A package name that no real app uses.
pub const PACKAGE: &str = "org.example.bmacfixture";
pub const VERSION_CODE: u32 = 1_000_001;
pub const VERSION_NAME: &str = "1.0.1";
pub const SPLIT: &str = "config.arm64_v8a";

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Encoding {
    Utf8,
    Utf16,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Value {
    /// A typed decimal integer with no raw string, as the build tools write `android:versionCode`.
    Int(u32),
    /// A raw string, also stored as a typed string value.
    Str(String),
    /// A resource reference such as `@string/name`, with no raw string.
    Reference(u32),
    /// A typed string value with no raw string.
    TypedOnly(String),
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Attribute {
    pub name: String,
    /// Whether the attribute is in the `android:` namespace.
    pub android: bool,
    pub value: Value,
}

/// A binary `AndroidManifest.xml` with one element and its attributes.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Manifest {
    pub element: String,
    pub encoding: Encoding,
    pub attributes: Vec<Attribute>,
}

impl Manifest {
    /// A base APK's manifest: package, versionCode, versionName, no split.
    pub fn base(encoding: Encoding) -> Self {
        Self {
            element: "manifest".to_owned(),
            encoding,
            attributes: Vec::new(),
        }
        .with("package", false, Value::Str(PACKAGE.to_owned()))
        .with("versionCode", true, Value::Int(VERSION_CODE))
        .with("versionName", true, Value::Str(VERSION_NAME.to_owned()))
    }

    /// A split APK's manifest: package, versionCode and split, no versionName.
    pub fn split(encoding: Encoding, split: &str) -> Self {
        Self::base(encoding).without("versionName").with(
            "split",
            false,
            Value::Str(split.to_owned()),
        )
    }

    /// Sets an attribute, replacing one of the same name.
    pub fn with(mut self, name: &str, android: bool, value: Value) -> Self {
        self = self.without(name);
        self.attributes.push(Attribute {
            name: name.to_owned(),
            android,
            value,
        });
        self
    }

    /// Adds an attribute even when one of the same name exists.
    pub fn with_repeated(mut self, name: &str, android: bool, value: Value) -> Self {
        self.attributes.push(Attribute {
            name: name.to_owned(),
            android,
            value,
        });
        self
    }

    pub fn without(mut self, name: &str) -> Self {
        self.attributes.retain(|attribute| attribute.name != name);
        self
    }

    pub fn element(mut self, element: &str) -> Self {
        self.element = element.to_owned();
        self
    }

    /// The binary XML bytes.
    pub fn to_axml(&self) -> Vec<u8> {
        let mut pool = Pool::default();

        // The build tools put the names of attributes that have resource ids first, in id order, so that the
        // resource map lines up with the start of the string pool.
        let mut ordered: Vec<&Attribute> = self.attributes.iter().collect();
        ordered.sort_by_key(|attribute| {
            (
                resource_id(attribute).is_none(),
                resource_id(attribute),
                attribute.name.clone(),
            )
        });
        let resource_ids: Vec<u32> = ordered.iter().filter_map(|a| resource_id(a)).collect();
        for attribute in ordered.iter().take(resource_ids.len()) {
            pool.intern(&attribute.name);
        }
        let namespace = self
            .attributes
            .iter()
            .any(|attribute| attribute.android)
            .then(|| (pool.intern(ANDROID_PREFIX), pool.intern(ANDROID_URI)));
        let element = pool.intern(&self.element);

        let mut records = Vec::new();
        for attribute in &ordered {
            let name = pool.intern(&attribute.name);
            let ns = match namespace {
                Some((_, uri)) if attribute.android => uri,
                _ => NO_INDEX,
            };
            let (raw, data_type, data) = match &attribute.value {
                Value::Int(value) => (NO_INDEX, TYPE_INT_DEC, *value),
                Value::Str(text) => {
                    let index = pool.intern(text);
                    (index, TYPE_STRING, index)
                }
                Value::Reference(id) => (NO_INDEX, TYPE_REFERENCE, *id),
                Value::TypedOnly(text) => (NO_INDEX, TYPE_STRING, pool.intern(text)),
            };
            put_u32(&mut records, ns);
            put_u32(&mut records, name);
            put_u32(&mut records, raw);
            // Res_value: size, res0, dataType, data.
            put_u16(&mut records, 8);
            records.push(0);
            records.push(data_type);
            put_u32(&mut records, data);
        }

        let mut body = pool.chunk(self.encoding);
        if !resource_ids.is_empty() {
            let mut ids = Vec::new();
            for id in &resource_ids {
                put_u32(&mut ids, *id);
            }
            body.extend(chunk(RES_XML_RESOURCE_MAP_TYPE, &[], &ids));
        }
        if let Some((prefix, uri)) = namespace {
            body.extend(node(RES_XML_START_NAMESPACE_TYPE, 1, &[prefix, uri], &[]));
        }
        let count = u16::try_from(ordered.len()).expect("fixture attribute count fits in u16");
        let mut ext = Vec::new();
        put_u32(&mut ext, NO_INDEX);
        put_u32(&mut ext, element);
        // attributeStart and attributeSize, both 20; then attributeCount; idIndex, classIndex, styleIndex.
        put_u16(&mut ext, 20);
        put_u16(&mut ext, 20);
        put_u16(&mut ext, count);
        put_u16(&mut ext, 0);
        put_u16(&mut ext, 0);
        put_u16(&mut ext, 0);
        ext.extend(records);
        body.extend(node(RES_XML_START_ELEMENT_TYPE, 2, &[], &ext));
        body.extend(node(RES_XML_END_ELEMENT_TYPE, 2, &[NO_INDEX, element], &[]));
        if let Some((prefix, uri)) = namespace {
            body.extend(node(RES_XML_END_NAMESPACE_TYPE, 2, &[prefix, uri], &[]));
        }
        chunk(RES_XML_TYPE, &[], &body)
    }

    /// A zip holding only this manifest, as an APK would.
    pub fn to_apk(&self) -> Vec<u8> {
        zip(&[(MANIFEST_ENTRY, &self.to_axml())])
    }
}

/// A zip with the given entries, deflated, in the given order.
pub fn zip(entries: &[(&str, &[u8])]) -> Vec<u8> {
    let mut writer = ZipWriter::new(Cursor::new(Vec::new()));
    let options = SimpleFileOptions::default().compression_method(CompressionMethod::Deflated);
    for (name, bytes) in entries {
        writer
            .start_file(*name, options)
            .expect("start an in-memory zip entry");
        writer
            .write_all(bytes)
            .expect("write an in-memory zip entry");
    }
    writer
        .finish()
        .expect("finish an in-memory zip")
        .into_inner()
}

/// One entry of a fixture zip made by [`zip_entries`].
#[derive(Debug, Clone, Copy)]
pub enum Entry<'a> {
    /// A deflated regular file.
    File(&'a str, &'a [u8]),
    /// A directory entry. The name should end with `/`.
    Dir(&'a str),
    /// A symlink entry: Unix mode `S_IFLNK`, with the target stored as the entry's data.
    Symlink(&'a str, &'a str),
}

/// A zip with the given entries, in the given order.
pub fn zip_entries(entries: &[Entry<'_>]) -> Vec<u8> {
    let mut writer = ZipWriter::new(Cursor::new(Vec::new()));
    let options = SimpleFileOptions::default().compression_method(CompressionMethod::Deflated);
    for entry in entries {
        match entry {
            Entry::File(name, bytes) => {
                writer
                    .start_file(*name, options)
                    .expect("start an in-memory zip entry");
                writer
                    .write_all(bytes)
                    .expect("write an in-memory zip entry");
            }
            Entry::Dir(name) => writer
                .add_directory(*name, options)
                .expect("add an in-memory zip directory"),
            Entry::Symlink(name, target) => writer
                .add_symlink(*name, *target, options)
                .expect("add an in-memory zip symlink"),
        }
    }
    writer
        .finish()
        .expect("finish an in-memory zip")
        .into_inner()
}

/// A change to one entry's headers that a zip writer would refuse to make.
#[derive(Debug, Clone, Copy)]
pub enum Patch<'a> {
    /// Gives the entry another name of the same length, any bytes, in both the local and the central header.
    Rename(&'a [u8]),
    /// Sets the uncompressed size both headers declare, leaving the data as it is.
    DeclaredSize(u32),
    /// Sets the Unix mode, file type bits included, and marks the entry as made on Unix.
    UnixMode(u32),
    /// Sets the compression method in both headers, leaving the data as it is.
    Method(u16),
    /// Sets the general-purpose flag that marks the entry as encrypted.
    Encrypted,
}

const LOCAL_HEADER: u32 = 0x0403_4b50;
const CENTRAL_HEADER: u32 = 0x0201_4b50;
const END_OF_CENTRAL_DIRECTORY: u32 = 0x0605_4b50;

/// Applies `patch` to every entry named `name` in a zip made by [`zip`] or [`zip_entries`] (no zip64, no data
/// descriptors, no archive comment). Panics if no entry has that name.
pub fn patch_entry(zip: &mut [u8], name: &str, patch: Patch<'_>) {
    let end = zip.len() - 22;
    assert_eq!(
        u32_at(zip, end),
        END_OF_CENTRAL_DIRECTORY,
        "fixture zip has a comment"
    );
    let count = usize::from(u16_at(zip, end + 10));
    let mut central = u32_at(zip, end + 16) as usize;
    let mut found = false;
    for _ in 0..count {
        assert_eq!(u32_at(zip, central), CENTRAL_HEADER);
        let name_len = usize::from(u16_at(zip, central + 28));
        let extra_len = usize::from(u16_at(zip, central + 30));
        let comment_len = usize::from(u16_at(zip, central + 32));
        let local = u32_at(zip, central + 42) as usize;
        assert_eq!(u32_at(zip, local), LOCAL_HEADER);
        let local_name_len = usize::from(u16_at(zip, local + 26));
        if &zip[central + 46..central + 46 + name_len] == name.as_bytes() {
            found = true;
            match patch {
                Patch::Rename(to) => {
                    assert_eq!(to.len(), name.len(), "a rename keeps the name length");
                    assert_eq!(local_name_len, name_len);
                    zip[central + 46..central + 46 + name_len].copy_from_slice(to);
                    zip[local + 30..local + 30 + name_len].copy_from_slice(to);
                }
                Patch::DeclaredSize(size) => {
                    set_u32(zip, central + 24, size);
                    set_u32(zip, local + 22, size);
                }
                Patch::UnixMode(mode) => {
                    // The high byte of "version made by" is the host system; 3 is Unix.
                    zip[central + 5] = 3;
                    set_u32(zip, central + 38, mode << 16);
                }
                Patch::Method(method) => {
                    set_u16(zip, central + 10, method);
                    set_u16(zip, local + 8, method);
                }
                Patch::Encrypted => {
                    zip[central + 8] |= 1;
                    zip[local + 6] |= 1;
                }
            }
        }
        central += 46 + name_len + extra_len + comment_len;
    }
    assert!(found, "no fixture entry named {name:?}");
}

fn u16_at(data: &[u8], at: usize) -> u16 {
    u16::from_le_bytes([data[at], data[at + 1]])
}

fn u32_at(data: &[u8], at: usize) -> u32 {
    u32::from_le_bytes([data[at], data[at + 1], data[at + 2], data[at + 3]])
}

fn set_u16(data: &mut [u8], at: usize, value: u16) {
    data[at..at + 2].copy_from_slice(&value.to_le_bytes());
}

fn set_u32(data: &mut [u8], at: usize, value: u32) {
    data[at..at + 4].copy_from_slice(&value.to_le_bytes());
}

/// Ids from Android's public `android.R.attr` table.
fn resource_id(attribute: &Attribute) -> Option<u32> {
    match (attribute.android, attribute.name.as_str()) {
        (true, "versionCode") => Some(0x0101_021b),
        (true, "versionName") => Some(0x0101_021c),
        _ => None,
    }
}

#[derive(Default)]
struct Pool {
    strings: Vec<String>,
}

impl Pool {
    fn intern(&mut self, text: &str) -> u32 {
        let index = match self.strings.iter().position(|s| s == text) {
            Some(index) => index,
            None => {
                self.strings.push(text.to_owned());
                self.strings.len() - 1
            }
        };
        u32::try_from(index).expect("fixture string count fits in u32")
    }

    fn chunk(&self, encoding: Encoding) -> Vec<u8> {
        string_pool(&self.strings, encoding)
    }
}

/// A string pool chunk with no styles.
pub(super) fn string_pool(strings: &[String], encoding: Encoding) -> Vec<u8> {
    let mut offsets = Vec::new();
    let mut data = Vec::new();
    for text in strings {
        put_u32(
            &mut offsets,
            u32::try_from(data.len()).expect("fixture pool fits in u32"),
        );
        match encoding {
            Encoding::Utf16 => {
                let units: Vec<u16> = text.encode_utf16().collect();
                put_len16(&mut data, units.len());
                for unit in units {
                    put_u16(&mut data, unit);
                }
                put_u16(&mut data, 0);
            }
            Encoding::Utf8 => {
                put_len8(&mut data, text.encode_utf16().count());
                put_len8(&mut data, text.len());
                data.extend_from_slice(text.as_bytes());
                data.push(0);
            }
        }
    }
    while data.len() % 4 != 0 {
        data.push(0);
    }
    let count = u32::try_from(strings.len()).expect("fixture string count fits in u32");
    let flags = match encoding {
        Encoding::Utf8 => UTF8_FLAG,
        Encoding::Utf16 => 0,
    };
    let mut header = Vec::new();
    put_u32(&mut header, count);
    put_u32(&mut header, 0);
    put_u32(&mut header, flags);
    put_u32(&mut header, 28 + 4 * count);
    put_u32(&mut header, 0);
    offsets.extend(data);
    chunk(RES_STRING_POOL_TYPE, &header, &offsets)
}

/// A chunk whose header is the 8-byte base plus `header`, followed by `body`.
fn chunk(kind: u16, header: &[u8], body: &[u8]) -> Vec<u8> {
    let header_size = 8 + header.len();
    let size = header_size + body.len();
    let mut out = Vec::with_capacity(size);
    put_u16(&mut out, kind);
    put_u16(
        &mut out,
        u16::try_from(header_size).expect("fixture header fits in u16"),
    );
    put_u32(
        &mut out,
        u32::try_from(size).expect("fixture chunk fits in u32"),
    );
    out.extend_from_slice(header);
    out.extend_from_slice(body);
    out
}

/// An XML tree node: a 16-byte header (line number, no comment), the given u32 fields, then `rest`.
fn node(kind: u16, line: u32, fields: &[u32], rest: &[u8]) -> Vec<u8> {
    let mut header = Vec::new();
    put_u32(&mut header, line);
    put_u32(&mut header, NO_INDEX);
    let mut body = Vec::new();
    for field in fields {
        put_u32(&mut body, *field);
    }
    body.extend_from_slice(rest);
    chunk(kind, &header, &body)
}

fn put_u16(out: &mut Vec<u8>, value: u16) {
    out.extend_from_slice(&value.to_le_bytes());
}

fn put_u32(out: &mut Vec<u8>, value: u32) {
    out.extend_from_slice(&value.to_le_bytes());
}

/// A UTF-16 pool length: one unit, or two with the high bit set when it does not fit in 15 bits.
fn put_len16(out: &mut Vec<u8>, len: usize) {
    let len = u32::try_from(len).expect("fixture string fits in u32");
    if len > 0x7fff {
        put_u16(out, 0x8000 | (len >> 16) as u16);
        put_u16(out, (len & 0xffff) as u16);
    } else {
        put_u16(out, len as u16);
    }
}

/// A UTF-8 pool length: one byte, or two with the high bit set when it does not fit in 7 bits.
fn put_len8(out: &mut Vec<u8>, len: usize) {
    assert!(len <= 0x7fff, "fixture UTF-8 string too long");
    if len > 0x7f {
        out.push(0x80 | (len >> 8) as u8);
        out.push((len & 0xff) as u8);
    } else {
        out.push(len as u8);
    }
}
