//! Who signed an APK, by its APK Signature Scheme v2 or v3 signature, and what they signed.
//!
//! The formats: <https://source.android.com/docs/security/features/apksigning/v2> and its v3 page. A signed APK is
//! four parts: the zip's entries, a signing block, the zip's central directory and its end record. The signature covers
//! the other three whole, the end record as it was before the block went in. The block itself is not covered, so of a
//! file that passes, only the block can differ from what its signer made, and with it the central directory's offset in
//! the end record, which has to follow from the block's size.
//!
//! [`SignedApk`] reads as the three covered parts put together, which is the zip the signer signed, to the byte. A zip
//! reader given one cannot see the block, so nothing in it can make the reader see other entries than the signature is
//! about. Each part of the file is checked against its digest again when it is read, so a file that changes after the
//! check gives an error and never other bytes.
//!
//! One signature of an accepted certificate is enough, in whichever scheme it is. A v1 signature, which is on the
//! entries and not on the file, counts for nothing. A certificate's own chain, dates and names say nothing either: a
//! signer is known by the hash of its certificate alone. Proof of an older key, which v3 can carry, is not looked at, so
//! a file signed with a new key is that new signer's.
//!
//! APKs are untrusted input. Every length is checked against what is left of the part it is in, the signing block and
//! the end record are the only parts held in memory whole, and errors hold no text from the file.

mod block;
mod certificate;
mod content;
#[cfg(test)]
mod tests;

use std::fmt;
use std::fs::File;
use std::io;
use std::path::Path;

use sha2::{Digest, Sha256};

pub use content::SignedApk;

/// The SHA-256 of a signing certificate, which names a signer.
#[derive(Clone, Copy, PartialEq, Eq)]
pub struct Fingerprint([u8; 32]);

impl Fingerprint {
    /// Of a certificate in DER form.
    pub fn of(certificate: &[u8]) -> Self {
        Self(Sha256::digest(certificate).into())
    }

    /// From the 64 hexadecimal digits a fingerprint is shown as. A `const fn`, so a wrong constant does not compile.
    pub const fn from_hex(text: &str) -> Option<Self> {
        const fn digit(byte: u8) -> Option<u8> {
            match byte {
                b'0'..=b'9' => Some(byte - b'0'),
                b'a'..=b'f' => Some(byte - b'a' + 10),
                b'A'..=b'F' => Some(byte - b'A' + 10),
                _ => None,
            }
        }
        let text = text.as_bytes();
        let mut bytes = [0; 32];
        if text.len() != 2 * bytes.len() {
            return None;
        }
        let mut at = 0;
        while at < bytes.len() {
            let (Some(high), Some(low)) = (digit(text[2 * at]), digit(text[2 * at + 1])) else {
                return None;
            };
            bytes[at] = high << 4 | low;
            at += 1;
        }
        Some(Self(bytes))
    }
}

impl fmt::Display for Fingerprint {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        self.0.iter().try_for_each(|byte| write!(f, "{byte:02x}"))
    }
}

impl fmt::Debug for Fingerprint {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{self}")
    }
}

/// The certificate the APK at `path` is signed with: its v3 signature's, or its v2 signature's without a valid v3 one.
/// Reads the whole file.
pub fn signer(path: &Path) -> Result<Fingerprint, SignatureError> {
    let file = File::open(path).map_err(SignatureError::Read)?;
    Ok(SignedApk::open(file, &|_| true)?.signer())
}

/// Why a file is not an APK that an accepted certificate signed. Holds no text from the file.
#[derive(Debug)]
pub enum SignatureError {
    /// The file could not be read. It says nothing about the signature.
    Read(io::Error),
    /// The file has no zip end record, or the central directory does not reach from its offset to that record.
    NotAnApk,
    /// No v2 or v3 signature. An APK with a v1 signature only is one of these.
    NoSignature,
    /// The signing block or a signature in it does not have the form the schemes give it, or is beyond bmac's limits.
    Malformed,
    /// Signed, but not with a certificate that was asked for.
    OtherSigner,
    /// The certificate's signatures are all of kinds bmac cannot check.
    UnknownAlgorithm,
    /// The signature is not one the certificate's key made.
    WrongSignature,
    /// The signature is sound, but the file is not the one it was made for.
    OtherContent,
}

impl fmt::Display for SignatureError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(match self {
            Self::Read(error) => return write!(f, "could not read the APK: {error}"),
            Self::NotAnApk => "it has no sound zip end record",
            Self::NoSignature => "it has no v2 or v3 signature",
            Self::Malformed => "its signing block is malformed",
            Self::OtherSigner => "it is signed with another certificate",
            Self::UnknownAlgorithm => "its signature is of a kind bmac cannot check",
            Self::WrongSignature => "its signature was not made with its certificate's key",
            Self::OtherContent => "it has changed since it was signed",
        })
    }
}

impl std::error::Error for SignatureError {
    fn source(&self) -> Option<&(dyn std::error::Error + 'static)> {
        match self {
            Self::Read(error) => Some(error),
            _ => None,
        }
    }
}
