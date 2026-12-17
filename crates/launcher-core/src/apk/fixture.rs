//! Synthetic APKs for tests: a tiny binary manifest for a made-up, non-game package, zipped.
//!
//! Test code only, behind the `fixtures` feature. Nothing here comes from a real APK. The manifest uses the
//! chunk layout Android's build tools write (string pool, resource map, namespace, `<manifest>`, end chunks),
//! and `tests/apk_info.rs` checks it against a third-party reader so that bmac's reader and writer cannot
//! agree on a wrong format.

use std::io::{Cursor, Write};

use zip::write::SimpleFileOptions;
use zip::{CompressionMethod, ZipWriter};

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
