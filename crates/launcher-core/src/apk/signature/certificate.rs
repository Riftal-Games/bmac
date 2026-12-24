//! A signature checked with a certificate's key, by macOS.

use security_framework::certificate::SecCertificate;
use security_framework::key::Algorithm as SecAlgorithm;
use security_framework::os::macos::certificate::SecCertificateExt;

use super::SignatureError;
use super::block::{Algorithm, Claim, Signer};

/// Refuses a signature that the key in the signer's certificate did not make over its signed data, and a signer whose
/// public key is not that key. The key that checks the signature is always the certificate's.
pub(super) fn check(signer: &Signer<'_>, claim: &Claim<'_>) -> Result<(), SignatureError> {
    let named = public_key_info(signer.certificate).ok_or(SignatureError::Malformed)?;
    if named != signer.public_key {
        return Err(SignatureError::WrongSignature);
    }
    // The extension's `public_key`, as the type's own panics for a key of a kind macOS does not know. This one also reads
    // the key only: it does not matter whether macOS trusts the certificate.
    let key = SecCertificate::from_der(signer.certificate)
        .and_then(|certificate| SecCertificateExt::public_key(&certificate))
        .map_err(|_| SignatureError::Malformed)?;
    let algorithm = match claim.algorithm {
        Algorithm::RsaPssSha256 => SecAlgorithm::RSASignatureMessagePSSSHA256,
        Algorithm::RsaPssSha512 => SecAlgorithm::RSASignatureMessagePSSSHA512,
        Algorithm::RsaPkcs1Sha256 => SecAlgorithm::RSASignatureMessagePKCS1v15SHA256,
        Algorithm::RsaPkcs1Sha512 => SecAlgorithm::RSASignatureMessagePKCS1v15SHA512,
        Algorithm::EcdsaSha256 => SecAlgorithm::ECDSASignatureMessageX962SHA256,
        Algorithm::EcdsaSha512 => SecAlgorithm::ECDSASignatureMessageX962SHA512,
    };
    // An error is how macOS says that the signature is wrong, or that the key is not one for the algorithm.
    match key.verify_signature(algorithm, signer.signed_data, claim.signature) {
        Ok(true) => Ok(()),
        Ok(false) | Err(_) => Err(SignatureError::WrongSignature),
    }
}

const SEQUENCE: u8 = 0x30;
/// The tag of a certificate's version, which a certificate of the first version does not have.
const VERSION: u8 = 0xa0;

/// The SubjectPublicKeyInfo in a DER certificate, tag and length included.
fn public_key_info(certificate: &[u8]) -> Option<&[u8]> {
    let mut fields = element(element(certificate)?.contents)?.contents;
    if fields.first() == Some(&VERSION) {
        fields = element(fields)?.rest;
    }
    // Serial number, signature algorithm, issuer, validity and subject.
    for _ in 0..5 {
        fields = element(fields)?.rest;
    }
    let info = element(fields)?;
    (info.whole.first() == Some(&SEQUENCE)).then_some(info.whole)
}

/// A DER element, and what follows it.
struct Element<'a> {
    whole: &'a [u8],
    contents: &'a [u8],
    rest: &'a [u8],
}

/// Splits the element off the start of `bytes`. Lengths of up to three bytes are far more than a certificate needs.
fn element(bytes: &[u8]) -> Option<Element<'_>> {
    let (header, len) = match *bytes.get(1)? {
        short @ 0..=0x7f => (2, usize::from(short)),
        long @ 0x81..=0x83 => {
            let header = 2 + usize::from(long - 0x80);
            let len = bytes.get(2..header)?;
            let len = len
                .iter()
                .fold(0, |len, byte| len << 8 | usize::from(*byte));
            (header, len)
        }
        _ => return None,
    };
    let (whole, rest) = bytes.split_at_checked(header + len)?;
    Some(Element {
        whole,
        contents: &whole[header..],
        rest,
    })
}
