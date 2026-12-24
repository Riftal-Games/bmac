//! Signs synthetic APKs with keys made on the spot, so that no key is in the repo. The keys live in memory only and are
//! never put in a keychain.
//!
//! Written from the schemes' description and not from `apk::signature`, and split into steps so that a test can get one
//! of them wrong.

#[cfg(debug_assertions)]
use std::sync::OnceLock;

use security_framework::key::{Algorithm, GenerateKeyOptions, KeyType, SecKey};
use sha2::{Digest, Sha256, Sha512};

use super::{END_OF_CENTRAL_DIRECTORY, put_u32, u32_at};
use crate::apk::signature::Fingerprint;

const CHUNK: usize = 1024 * 1024;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum KeyKind {
    P256,
    Rsa2048,
}

/// An APK Signature Scheme.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Scheme {
    V2,
    V3,
}

impl Scheme {
    pub fn id(self) -> u32 {
        match self {
            Self::V2 => 0x7109_871a,
            Self::V3 => 0xf053_68c0,
        }
    }

    /// The Android versions a signer is for: from 9 up, or nothing where the scheme does not say.
    fn sdk_range(self) -> Vec<u8> {
        let mut range = Vec::new();
        if self == Self::V3 {
            put_u32(&mut range, 28);
            put_u32(&mut range, i32::MAX as u32);
        }
        range
    }
}

/// The signer that APK imports of this process trust from the first call on, beside Minecraft's own. Debug builds only,
/// and only where something calls this: a binary that was built with the fixtures does not trust it by itself.
#[cfg(debug_assertions)]
pub fn trusted_signer() -> &'static Signer {
    TRUSTED.get_or_init(|| Signer::new(KeyKind::P256))
}

#[cfg(debug_assertions)]
static TRUSTED: OnceLock<Signer> = OnceLock::new();

#[cfg(debug_assertions)]
pub(crate) fn trusted_signers_certificate() -> Option<Fingerprint> {
    TRUSTED.get().map(Signer::fingerprint)
}

/// A key, and a certificate for it that names no one.
pub struct Signer {
    kind: KeyKind,
    key: SecKey,
    public_key: Vec<u8>,
    certificate: Vec<u8>,
}

impl Signer {
    /// Makes a key. Two calls never give the same one.
    pub fn new(kind: KeyKind) -> Self {
        let (key_type, bits) = match kind {
            KeyKind::P256 => (KeyType::ec_sec_prime_random(), 256),
            KeyKind::Rsa2048 => (KeyType::rsa(), 2048),
        };
        let mut options = GenerateKeyOptions::default();
        let options = options.set_key_type(key_type).set_size_in_bits(bits);
        let key = SecKey::new(options).expect("make a test key");
        let public = key.public_key().expect("a test key has a public one");
        let public = public
            .external_representation()
            .expect("a test key can be read");
        let public_key = public_key_info(kind, &public);
        let certificate = certificate(kind, &key, &public_key);
        Self {
            kind,
            key,
            public_key,
            certificate,
        }
    }

    /// In DER form.
    pub fn certificate(&self) -> &[u8] {
        &self.certificate
    }

    /// The SubjectPublicKeyInfo of its key.
    pub fn public_key(&self) -> &[u8] {
        &self.public_key
    }

    pub fn fingerprint(&self) -> Fingerprint {
        Fingerprint::of(&self.certificate)
    }

    /// `zip` with a v2 signature. Panics if it is not a zip as [`zip`](super::zip) makes them, without a comment.
    pub fn sign(&self, zip: &[u8]) -> Vec<u8> {
        self.sign_as(zip, Scheme::V2, self.algorithm())
    }

    /// The algorithm [`Signer::sign`] uses.
    pub fn algorithm(&self) -> u32 {
        match self.kind {
            KeyKind::P256 => 0x0201,
            KeyKind::Rsa2048 => 0x0103,
        }
    }

    pub fn sign_as(&self, zip: &[u8], scheme: Scheme, algorithm: u32) -> Vec<u8> {
        let digests = [(algorithm, content_digest(zip, algorithm))];
        let signed_data = signed_data(scheme, &digests, &[&self.certificate]);
        let signature = self.signature(algorithm, &signed_data);
        let signer = signer(
            scheme,
            &signed_data,
            &[(algorithm, signature)],
            &self.public_key,
        );
        let block = signing_block(&[(scheme.id(), signer_list(&[signer]))]);
        with_block(zip, &block)
    }

    /// The signature of `algorithm`, an ID from the schemes, over `data`.
    pub fn signature(&self, algorithm: u32, data: &[u8]) -> Vec<u8> {
        let algorithm = match algorithm {
            0x0101 => Algorithm::RSASignatureMessagePSSSHA256,
            0x0102 => Algorithm::RSASignatureMessagePSSSHA512,
            0x0103 => Algorithm::RSASignatureMessagePKCS1v15SHA256,
            0x0104 => Algorithm::RSASignatureMessagePKCS1v15SHA512,
            0x0201 => Algorithm::ECDSASignatureMessageX962SHA256,
            0x0202 => Algorithm::ECDSASignatureMessageX962SHA512,
            _ => panic!("the fixtures do not sign with algorithm {algorithm:#06x}"),
        };
        self.key
            .create_signature(algorithm, data)
            .expect("sign with a test key")
    }
}

/// The digest of an unsigned `zip` that the signatures of `algorithm` are about.
pub fn content_digest(zip: &[u8], algorithm: u32) -> Vec<u8> {
    let hash = |prefix: u8, count: usize, bytes: &[u8]| {
        let mut data = vec![prefix];
        put_u32(&mut data, u32::try_from(count).expect("fits in u32"));
        data.extend_from_slice(bytes);
        match algorithm & 0xff {
            // Both SHA-512 algorithms of RSA have an even ID, and so has ECDSA's.
            2 | 4 => Sha512::digest(data).to_vec(),
            _ => Sha256::digest(data).to_vec(),
        }
    };
    let (directory, end) = directory_and_end(zip);
    let chunks: Vec<Vec<u8>> = [&zip[..directory], &zip[directory..end], &zip[end..]]
        .iter()
        .flat_map(|part| part.chunks(CHUNK))
        .map(|chunk| hash(0xa5, chunk.len(), chunk))
        .collect();
    hash(0x5a, chunks.len(), &chunks.concat())
}

pub fn signed_data(scheme: Scheme, digests: &[(u32, Vec<u8>)], certificates: &[&[u8]]) -> Vec<u8> {
    let certificates: Vec<u8> = certificates.iter().flat_map(|der| prefixed(der)).collect();
    let no_attributes = prefixed(&[]);
    [
        algorithm_list(digests),
        prefixed(&certificates),
        scheme.sdk_range(),
        no_attributes,
    ]
    .concat()
}

pub fn signer(
    scheme: Scheme,
    signed_data: &[u8],
    signatures: &[(u32, Vec<u8>)],
    public_key: &[u8],
) -> Vec<u8> {
    [
        prefixed(signed_data),
        scheme.sdk_range(),
        algorithm_list(signatures),
        prefixed(public_key),
    ]
    .concat()
}

/// The value of a scheme's ID in the signing block.
pub fn signer_list(signers: &[Vec<u8>]) -> Vec<u8> {
    let signers: Vec<u8> = signers.iter().flat_map(|signer| prefixed(signer)).collect();
    prefixed(&signers)
}

/// A whole signing block with these IDs and values.
pub fn signing_block(pairs: &[(u32, Vec<u8>)]) -> Vec<u8> {
    let mut body = Vec::new();
    for (id, value) in pairs {
        body.extend((value.len() as u64 + 4).to_le_bytes());
        put_u32(&mut body, *id);
        body.extend(value);
    }
    let size = (body.len() as u64 + 24).to_le_bytes();
    [&size[..], &body, &size, b"APK Sig Block 42"].concat()
}

/// `zip` with `block` before its central directory, whose offset in the end record moves with it.
pub fn with_block(zip: &[u8], block: &[u8]) -> Vec<u8> {
    let (directory, end) = directory_and_end(zip);
    let mut signed = [&zip[..directory], block, &zip[directory..]].concat();
    let moved = u32::try_from(directory + block.len()).expect("fits in u32");
    super::set_u32(&mut signed, end + block.len() + 16, moved);
    signed
}

/// Where the central directory and the end record of `zip` start.
fn directory_and_end(zip: &[u8]) -> (usize, usize) {
    let end = zip.len().checked_sub(22).expect("a zip to sign");
    assert_eq!(u32_at(zip, end), END_OF_CENTRAL_DIRECTORY, "a zip to sign");
    (u32_at(zip, end + 16) as usize, end)
}

fn algorithm_list(items: &[(u32, Vec<u8>)]) -> Vec<u8> {
    let mut list = Vec::new();
    for (algorithm, value) in items {
        let mut item = Vec::new();
        put_u32(&mut item, *algorithm);
        item.extend(prefixed(value));
        list.extend(prefixed(&item));
    }
    prefixed(&list)
}

fn prefixed(bytes: &[u8]) -> Vec<u8> {
    let mut out = Vec::new();
    put_u32(&mut out, u32::try_from(bytes.len()).expect("fits in u32"));
    out.extend_from_slice(bytes);
    out
}

const NULL: [u8; 2] = [0x05, 0x00];
/// rsaEncryption, sha256WithRSAEncryption, id-ecPublicKey, prime256v1, ecdsa-with-SHA256 and commonName.
const RSA: &[u8] = &[0x2a, 0x86, 0x48, 0x86, 0xf7, 0x0d, 0x01, 0x01, 0x01];
const SHA256_WITH_RSA: &[u8] = &[0x2a, 0x86, 0x48, 0x86, 0xf7, 0x0d, 0x01, 0x01, 0x0b];
const EC: &[u8] = &[0x2a, 0x86, 0x48, 0xce, 0x3d, 0x02, 0x01];
const P256: &[u8] = &[0x2a, 0x86, 0x48, 0xce, 0x3d, 0x03, 0x01, 0x07];
const ECDSA_WITH_SHA256: &[u8] = &[0x2a, 0x86, 0x48, 0xce, 0x3d, 0x04, 0x03, 0x02];
const COMMON_NAME: &[u8] = &[0x55, 0x04, 0x03];

fn der(tag: u8, contents: &[&[u8]]) -> Vec<u8> {
    let contents = contents.concat();
    let len = u16::try_from(contents.len()).expect("a small certificate");
    let mut out = vec![tag];
    // macOS refuses a certificate with a length that is written longer than it has to be.
    match len {
        0..=0x7f => out.push(len as u8),
        0x80..=0xff => out.extend([0x81, len as u8]),
        _ => {
            out.push(0x82);
            out.extend(len.to_be_bytes());
        }
    }
    out.extend(contents);
    out
}

fn sequence(contents: &[&[u8]]) -> Vec<u8> {
    der(0x30, contents)
}

fn oid(id: &[u8]) -> Vec<u8> {
    der(0x06, &[id])
}

/// A bit string of whole bytes.
fn bits(bytes: &[u8]) -> Vec<u8> {
    der(0x03, &[&[0], bytes])
}

fn public_key_info(kind: KeyKind, key: &[u8]) -> Vec<u8> {
    let algorithm = match kind {
        KeyKind::P256 => sequence(&[&oid(EC), &oid(P256)]),
        KeyKind::Rsa2048 => sequence(&[&oid(RSA), &NULL]),
    };
    sequence(&[&algorithm, &bits(key)])
}

/// A certificate `key` signs for itself, as those of apps are.
fn certificate(kind: KeyKind, key: &SecKey, public_key_info: &[u8]) -> Vec<u8> {
    let (algorithm, sign_with) = match kind {
        KeyKind::P256 => (
            sequence(&[&oid(ECDSA_WITH_SHA256)]),
            Algorithm::ECDSASignatureMessageX962SHA256,
        ),
        KeyKind::Rsa2048 => (
            sequence(&[&oid(SHA256_WITH_RSA), &NULL]),
            Algorithm::RSASignatureMessagePKCS1v15SHA256,
        ),
    };
    let text = der(0x0c, &[b"bmac test signer"]);
    let name = sequence(&[&der(0x31, &[&sequence(&[&oid(COMMON_NAME), &text])])]);
    let from = der(0x17, &[b"200101000000Z"]);
    let to = der(0x17, &[b"491231235959Z"]);
    let version = der(0xa0, &[&der(0x02, &[&[2]])]);
    let serial = der(0x02, &[&[1]]);
    let to_sign = sequence(&[
        &version,
        &serial,
        &algorithm,
        &name,
        &sequence(&[&from, &to]),
        &name,
        public_key_info,
    ]);
    let signature = key
        .create_signature(sign_with, &to_sign)
        .expect("sign a test certificate");
    sequence(&[&to_sign, &algorithm, &bits(&signature)])
}
