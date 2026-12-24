use std::fs;
use std::io::{Read, Seek, SeekFrom, Write};
use std::path::PathBuf;
use std::sync::atomic::{AtomicU32, Ordering};

use super::*;
use crate::apk::fixture::signing::{
    content_digest, signed_data, signer as signer_block, signer_list, signing_block, with_block,
};
use crate::apk::fixture::{Encoding, KeyKind, Manifest, Scheme, Signer, zip};
use crate::apk::{MANIFEST_ENTRY, read_info_from};

/// A file that is removed when the test ends, passed or failed.
struct Temp(PathBuf);

impl Drop for Temp {
    fn drop(&mut self) {
        let _ = fs::remove_file(&self.0);
    }
}

impl Temp {
    fn new(bytes: &[u8]) -> Self {
        static COUNT: AtomicU32 = AtomicU32::new(0);
        let count = COUNT.fetch_add(1, Ordering::Relaxed);
        let name = format!("bmac-signature-{}-{count}", std::process::id());
        let path = std::env::temp_dir().join(name);
        let mut file = File::create_new(&path).unwrap();
        file.write_all(bytes).unwrap();
        Self(path)
    }

    fn open(&self, accepts: &dyn Fn(&Fingerprint) -> bool) -> Result<SignedApk, SignatureError> {
        SignedApk::open(File::open(&self.0).unwrap(), accepts)
    }
}

/// Opens an APK of `bytes` for the signer `pinned` alone.
fn open(bytes: &[u8], pinned: &Signer) -> Result<SignedApk, SignatureError> {
    Temp::new(bytes).open(&|signer| *signer == pinned.fingerprint())
}

fn refusal(bytes: &[u8], pinned: &Signer) -> SignatureError {
    let Err(error) = open(bytes, pinned) else {
        panic!("the APK was accepted");
    };
    error
}

macro_rules! assert_refused {
    ($bytes:expr, $pinned:expr, $error:pat) => {
        let error = refusal($bytes, $pinned);
        assert!(matches!(error, $error), "{error:?}");
    };
}

fn whole(mut apk: SignedApk) -> Vec<u8> {
    let mut bytes = Vec::new();
    apk.read_to_end(&mut bytes).unwrap();
    bytes
}

fn small_zip() -> Vec<u8> {
    let manifest = Manifest::base(Encoding::Utf8).to_axml();
    zip(&[(MANIFEST_ENTRY, &manifest), ("assets/a", b"one")])
}

/// Bytes that neither repeat nor compress.
fn noise(len: usize) -> Vec<u8> {
    let mut state = 0x9e37_79b9_7f4a_7c15_u64;
    let mut next = || {
        state ^= state << 13;
        state ^= state >> 7;
        state ^= state << 17;
        (state >> 32) as u8
    };
    (0..len).map(|_| next()).collect()
}

fn directory_at(unsigned: &[u8]) -> usize {
    let at = unsigned.len() - 6;
    u32::from_le_bytes(unsigned[at..at + 4].try_into().unwrap()) as usize
}

/// A signing block with one v2 signer whose parts a test chooses.
fn v2_block(signed: &[u8], signatures: &[(u32, Vec<u8>)], public_key: &[u8]) -> Vec<u8> {
    let signer = signer_block(Scheme::V2, signed, signatures, public_key);
    signing_block(&[(Scheme::V2.id(), signer_list(&[signer]))])
}

#[test]
fn an_apk_reads_as_the_zip_that_was_signed_with_every_algorithm_in_both_schemes() {
    let unsigned = zip(&[("one", &noise(3 * 1024 * 1024 + 5)), ("two", b"2")]);
    for (kind, algorithms) in [
        (KeyKind::P256, &[0x0201, 0x0202][..]),
        (KeyKind::Rsa2048, &[0x0101, 0x0102, 0x0103, 0x0104]),
    ] {
        let signer = Signer::new(kind);
        for scheme in [Scheme::V2, Scheme::V3] {
            for algorithm in algorithms {
                let signed = signer.sign_as(&unsigned, scheme, *algorithm);
                assert_ne!(signed, unsigned);
                let apk = open(&signed, &signer)
                    .unwrap_or_else(|error| panic!("{scheme:?} {algorithm:#06x}: {error:?}"));
                assert_eq!(apk.signer(), signer.fingerprint());
                assert!(whole(apk) == unsigned, "{scheme:?} {algorithm:#06x}");
            }
        }
    }
}

#[test]
fn parts_of_whole_chunks_and_a_directory_of_several_are_hashed_part_by_part() {
    let signer = Signer::new(KeyKind::P256);
    let chunk = 1024 * 1024;
    // What deflate adds to noise depends on the length, so this closes in on entries of exactly two chunks.
    let mut len = 2 * chunk;
    let whole_chunks = loop {
        let unsigned = zip(&[("a", &noise(len))]);
        match directory_at(&unsigned) % chunk {
            0 => break unsigned,
            over => len -= over.min(chunk - over),
        }
    };

    let names: Vec<String> = (0..300).map(|n| format!("{n:0>5000}")).collect();
    let entries: Vec<(&str, &[u8])> = names.iter().map(|name| (&**name, &b""[..])).collect();
    let long_directory = zip(&entries);
    assert!(long_directory.len() - directory_at(&long_directory) > chunk);

    for unsigned in [whole_chunks, long_directory] {
        let apk = open(&signer.sign(&unsigned), &signer).unwrap();
        assert!(whole(apk) == unsigned);
    }
}

#[test]
fn reads_after_a_seek_give_the_signed_zips_bytes() {
    let signer = Signer::new(KeyKind::P256);
    let unsigned = zip(&[("a", &noise(2 * 1024 * 1024 + 77))]);
    let mut apk = open(&signer.sign(&unsigned), &signer).unwrap();
    let len = unsigned.len();
    assert_eq!(apk.seek(SeekFrom::End(0)).unwrap(), len as u64);
    for start in [len - 1, 0, len - 22, 1024 * 1024 - 3, len - 60, 7] {
        let mut bytes = vec![0; 40.min(len - start)];
        apk.seek(SeekFrom::End(start as i64 - len as i64)).unwrap();
        apk.read_exact(&mut bytes).unwrap();
        assert_eq!(bytes, unsigned[start..start + bytes.len()]);
        assert_eq!(apk.stream_position().unwrap(), (start + bytes.len()) as u64);
    }
    apk.seek(SeekFrom::Start(u64::MAX)).unwrap();
    assert_eq!(apk.read(&mut [0; 4]).unwrap(), 0);
    assert!(apk.seek(SeekFrom::Current(1)).is_err());
    assert!(apk.seek(SeekFrom::End(-(len as i64) - 1)).is_err());
}

/// The point of the check: whichever byte changes, the file is refused or reads as what was signed.
#[test]
fn a_file_with_any_one_byte_changed_is_refused_or_reads_the_same() {
    let unsigned = small_zip();
    let signer = Signer::new(KeyKind::P256);
    for scheme in [Scheme::V2, Scheme::V3] {
        let signed = signer.sign_as(&unsigned, scheme, 0x0201);
        let entries = directory_at(&unsigned);
        let block = entries..entries + (signed.len() - unsigned.len());
        assert_eq!(whole(open(&signed, &signer).unwrap()), unsigned);
        for at in 0..signed.len() {
            let mut changed = signed.clone();
            changed[at] ^= 0x01;
            match open(&changed, &signer) {
                Ok(apk) => {
                    assert!(block.contains(&at), "byte {at} is not in the block");
                    assert_eq!(whole(apk), unsigned, "byte {at}");
                }
                Err(SignatureError::Read(error)) => panic!("byte {at}: {error}"),
                Err(_) => {}
            }
        }
    }
}

#[test]
fn a_change_to_an_entry_the_directory_or_the_end_record_is_other_content() {
    let signer = Signer::new(KeyKind::P256);
    let unsigned = small_zip();
    let signed = signer.sign(&unsigned);
    let moved = signed.len() - unsigned.len();
    // An entry's data, a time in the directory, and the end record's count of entries.
    for at in [
        40,
        directory_at(&unsigned) + moved + 12,
        signed.len() - 22 + 10,
    ] {
        let mut changed = signed.clone();
        changed[at] ^= 0x01;
        assert_refused!(&changed, &signer, SignatureError::OtherContent);
    }
}

#[test]
fn a_file_cut_anywhere_or_with_bytes_after_it_is_refused() {
    let signer = Signer::new(KeyKind::P256);
    let signed = signer.sign(&small_zip());
    assert!(open(&signed, &signer).is_ok());
    for len in 0..signed.len() {
        refusal(&signed[..len], &signer);
    }
    assert_refused!(
        &[&signed[..], b"x"].concat(),
        &signer,
        SignatureError::NotAnApk
    );
    assert_refused!(
        &[b"x", &signed[..]].concat(),
        &signer,
        SignatureError::NotAnApk
    );
}

#[test]
fn another_key_is_refused_whether_or_not_it_shows_the_pinned_certificate() {
    let unsigned = small_zip();
    let (pinned, other) = (Signer::new(KeyKind::P256), Signer::new(KeyKind::P256));
    assert_refused!(&other.sign(&unsigned), &pinned, SignatureError::OtherSigner);

    let algorithm = other.algorithm();
    let digests = [(algorithm, content_digest(&unsigned, algorithm))];
    let signed = signed_data(Scheme::V2, &digests, &[pinned.certificate()]);
    let signatures = [(algorithm, other.signature(algorithm, &signed))];
    for public_key in [other.public_key(), pinned.public_key()] {
        let block = v2_block(&signed, &signatures, public_key);
        assert_refused!(
            &with_block(&unsigned, &block),
            &pinned,
            SignatureError::WrongSignature
        );
    }

    // The pinned certificate is there, but only as part of the other signer's chain.
    let chain = [other.certificate(), pinned.certificate()];
    let signed = signed_data(Scheme::V2, &digests, &chain);
    let signatures = [(algorithm, other.signature(algorithm, &signed))];
    let block = v2_block(&signed, &signatures, other.public_key());
    assert_refused!(
        &with_block(&unsigned, &block),
        &pinned,
        SignatureError::OtherSigner
    );
}

#[test]
fn a_public_key_that_is_not_the_certificates_is_refused_beside_a_sound_signature() {
    let unsigned = small_zip();
    let (pinned, other) = (Signer::new(KeyKind::P256), Signer::new(KeyKind::P256));
    let algorithm = pinned.algorithm();
    let digests = [(algorithm, content_digest(&unsigned, algorithm))];
    let signed = signed_data(Scheme::V2, &digests, &[pinned.certificate()]);
    let signatures = [(algorithm, pinned.signature(algorithm, &signed))];
    let with_key = |key: &[u8]| with_block(&unsigned, &v2_block(&signed, &signatures, key));
    assert!(open(&with_key(pinned.public_key()), &pinned).is_ok());
    for key in [other.public_key(), b""] {
        assert_refused!(&with_key(key), &pinned, SignatureError::WrongSignature);
    }
}

/// A signature moved from an APK of the pinned signer to another file.
#[test]
fn a_genuine_signing_block_on_another_zip_is_refused() {
    let pinned = Signer::new(KeyKind::P256);
    let genuine = small_zip();
    let signed = pinned.sign(&genuine);
    let at = directory_at(&genuine);
    let block = &signed[at..at + signed.len() - genuine.len()];
    let other = zip(&[(MANIFEST_ENTRY, b"another"), ("assets/a", b"one")]);
    assert_refused!(
        &with_block(&other, block),
        &pinned,
        SignatureError::OtherContent
    );
}

#[test]
fn a_file_without_a_v2_or_v3_signature_has_none() {
    let signer = Signer::new(KeyKind::P256);
    let v1 = zip(&[
        (MANIFEST_ENTRY, b"x"),
        ("META-INF/MANIFEST.MF", b"Manifest-Version: 1.0\r\n"),
        ("META-INF/CERT.SF", b"Signature-Version: 1.0\r\n"),
        ("META-INF/CERT.RSA", signer.certificate()),
    ]);
    let unrelated = signing_block(&[(0x7777_7777, vec![1, 2, 3])]);
    let empty_block = signing_block(&[]);
    let no_signers = signing_block(&[(Scheme::V2.id(), signer_list(&[]))]);
    for bytes in [
        v1.clone(),
        zip(&[]),
        with_block(&v1, &unrelated),
        with_block(&v1, &empty_block),
        with_block(&v1, &no_signers),
    ] {
        assert_refused!(&bytes, &signer, SignatureError::NoSignature);
    }
    for bytes in [
        &b""[..],
        b"PK",
        b"not an APK, but longer than an end record is",
    ] {
        assert_refused!(bytes, &signer, SignatureError::NotAnApk);
    }
}

#[test]
fn block_and_field_lengths_that_do_not_fit_are_refused() {
    let signer = Signer::new(KeyKind::P256);
    let unsigned = small_zip();
    let good = signer.sign(&unsigned);
    let at = directory_at(&unsigned);
    let block = good[at..at + good.len() - unsigned.len()].to_vec();
    let end = block.len();
    let set = |offset: usize, value: &[u8]| {
        let mut block = block.clone();
        block[offset..offset + value.len()].copy_from_slice(value);
        with_block(&unsigned, &block)
    };
    let sized = |size: u64| {
        let mut block = block.clone();
        block[..8].copy_from_slice(&size.to_le_bytes());
        block[end - 24..end - 16].copy_from_slice(&size.to_le_bytes());
        with_block(&unsigned, &block)
    };
    let size = end as u64 - 8;
    assert!(open(&sized(size), &signer).is_ok());
    let large_pair = signing_block(&[(0x7777_7777, vec![0; 4 << 20])]);
    let mut cases = vec![
        ("first size only", set(0, &(size - 8).to_le_bytes())),
        ("last size only", set(end - 24, &(size - 8).to_le_bytes())),
        ("beyond the limit", with_block(&unsigned, &large_pair)),
        ("eleven signers", {
            let digests = [(0x0201, content_digest(&unsigned, 0x0201))];
            let signed = signed_data(Scheme::V2, &digests, &[signer.certificate()]);
            let signatures = [(0x0201, signer.signature(0x0201, &signed))];
            let one = signer_block(Scheme::V2, &signed, &signatures, signer.public_key());
            let list = signer_list(&vec![one; 11]);
            with_block(&unsigned, &signing_block(&[(Scheme::V2.id(), list)]))
        }),
    ];
    for size in [
        0,
        8,
        23,
        size - 1,
        size + 1,
        1 << 40,
        u64::MAX,
        u64::MAX - 7,
    ] {
        cases.push(("both sizes", sized(size)));
    }
    // The pair's length, then the lengths of the signer list, the signer, the signed data and the digests.
    for len in [0, 3, size, u64::MAX] {
        cases.push(("pair", set(8, &len.to_le_bytes())));
    }
    for offset in [20, 24, 28, 32, 36] {
        for len in [size as u32, u32::MAX] {
            cases.push(("field", set(offset, &len.to_le_bytes())));
        }
    }
    for (case, bytes) in cases {
        let error = refusal(&bytes, &signer);
        assert!(
            matches!(error, SignatureError::Malformed),
            "{case}: {error:?}"
        );
    }
}

/// An APK with `certificate` in place of `signer`'s own, and with the public key that is at the same place in it. All else
/// is as it should be: `signer` signs for it.
fn with_certificate(unsigned: &[u8], signer: &Signer, certificate: &[u8]) -> Vec<u8> {
    let key = signer.public_key();
    let mut places = signer.certificate().windows(key.len());
    let at = places.position(|bytes| bytes == key).unwrap();
    let algorithm = signer.algorithm();
    let digests = [(algorithm, content_digest(unsigned, algorithm))];
    let signed = signed_data(Scheme::V2, &digests, &[certificate]);
    let signatures = [(algorithm, signer.signature(algorithm, &signed))];
    let block = v2_block(&signed, &signatures, &certificate[at..at + key.len()]);
    with_block(unsigned, &block)
}

/// macOS reads such a certificate and then has no key to give for it.
#[test]
fn a_certificate_with_a_key_of_an_unknown_kind_is_refused() {
    let unsigned = small_zip();
    for (kind, id) in [
        (
            KeyKind::Rsa2048,
            &b"\x2a\x86\x48\x86\xf7\x0d\x01\x01\x01"[..],
        ),
        (KeyKind::P256, b"\x2a\x86\x48\xce\x3d\x02\x01"),
    ] {
        let signer = Signer::new(kind);
        let mut certificate = signer.certificate().to_vec();
        let mut places = certificate.windows(id.len());
        let at = places.position(|bytes| bytes == id).unwrap();
        certificate[at + id.len() - 1] = 0x7f;
        let bytes = with_certificate(&unsigned, &signer, &certificate);
        let refused = Temp::new(&bytes).open(&|_| true).map(|_| ());
        assert!(
            matches!(refused, Err(SignatureError::Malformed)),
            "{kind:?}: {refused:?}"
        );
    }
}

#[test]
fn no_signing_block_makes_the_reader_panic() {
    let signer = Signer::new(KeyKind::P256);
    let unsigned = small_zip();
    let noise = noise(64 * 1024);
    for (n, seed) in noise.chunks(32).enumerate() {
        for id in [Scheme::V2.id(), Scheme::V3.id()] {
            let mut value = signer_list(&[seed.to_vec(), seed[..n % 32].to_vec()]);
            // Small lengths, so that more than the outermost ones fit.
            for length in value[8..].chunks_mut(4) {
                length[0] %= 24;
                length[1..].fill(0);
            }
            let bytes = with_block(&unsigned, &signing_block(&[(id, value)]));
            let _ = Temp::new(&bytes).open(&|_| true).map(|_| panic!());
        }
    }
    // Certificates that are none, signed for with a key of their own.
    for certificate in [
        &b""[..],
        b"\x30",
        b"\x30\x84\xff\xff\xff\xff",
        &noise[..200],
    ] {
        let signed = signed_data(Scheme::V2, &[(0x0201, vec![])], &[certificate]);
        let signatures = [(0x0201, signer.signature(0x0201, &signed))];
        let bytes = with_block(
            &unsigned,
            &v2_block(&signed, &signatures, signer.public_key()),
        );
        let refused = Temp::new(&bytes).open(&|_| true).map(|_| ());
        assert!(matches!(refused, Err(SignatureError::Malformed)));
    }
    // Sound blocks with one byte changed. The certificates are signed for again, or the changed ones would be refused
    // before macOS is asked for their keys.
    for kind in [KeyKind::P256, KeyKind::Rsa2048] {
        let signer = Signer::new(kind);
        let signed = signer.sign(&unsigned);
        let block =
            directory_at(&unsigned)..directory_at(&unsigned) + signed.len() - unsigned.len();
        for mask in [0x01, 0xff] {
            for at in block.clone() {
                let mut changed = signed.clone();
                changed[at] ^= mask;
                let _ = Temp::new(&changed).open(&|_| true);
            }
            for at in 0..signer.certificate().len() {
                let mut certificate = signer.certificate().to_vec();
                certificate[at] ^= mask;
                let bytes = with_certificate(&unsigned, &signer, &certificate);
                if let Ok(apk) = Temp::new(&bytes).open(&|_| true) {
                    assert_eq!(apk.signer(), Fingerprint::of(&certificate));
                }
            }
        }
    }
}

#[test]
fn an_unknown_algorithm_is_refused_alone_and_passed_over_beside_a_known_one() {
    let signer = Signer::new(KeyKind::P256);
    let unsigned = small_zip();
    let digest = content_digest(&unsigned, 0x0201);
    let apk = |digests: &[u32], signatures: &[u32]| {
        let digests: Vec<_> = digests.iter().map(|id| (*id, digest.clone())).collect();
        let signed = signed_data(Scheme::V2, &digests, &[signer.certificate()]);
        let signature = signer.signature(0x0201, &signed);
        let signatures: Vec<_> = signatures
            .iter()
            .map(|id| (*id, signature.clone()))
            .collect();
        with_block(
            &unsigned,
            &v2_block(&signed, &signatures, signer.public_key()),
        )
    };
    for unknown in [0x0301, 0x0421, 0x0423, 0x0425, 0, 0x0105, u32::MAX] {
        assert_refused!(
            &apk(&[unknown], &[unknown]),
            &signer,
            SignatureError::UnknownAlgorithm
        );
        assert!(open(&apk(&[unknown, 0x0201], &[unknown, 0x0201]), &signer).is_ok());
        // Left out of, or put in, the list that is not signed.
        assert_refused!(
            &apk(&[unknown, 0x0201], &[0x0201]),
            &signer,
            SignatureError::Malformed
        );
        assert_refused!(
            &apk(&[0x0201], &[0x0201, unknown]),
            &signer,
            SignatureError::Malformed
        );
    }
    assert_refused!(&apk(&[], &[]), &signer, SignatureError::UnknownAlgorithm);
    // The stronger of two is the one that counts, and the key made no signature of that kind.
    assert_refused!(
        &apk(&[0x0201, 0x0202], &[0x0201, 0x0202]),
        &signer,
        SignatureError::WrongSignature
    );
    // An algorithm for another kind of key.
    assert_refused!(
        &apk(&[0x0103], &[0x0103]),
        &signer,
        SignatureError::WrongSignature
    );
}

#[test]
fn a_v3_signer_whose_android_versions_were_changed_outside_the_signed_data_is_refused() {
    let signer = Signer::new(KeyKind::P256);
    let unsigned = small_zip();
    let signed = signer.sign_as(&unsigned, Scheme::V3, 0x0201);
    let range = [28_u32.to_le_bytes(), (i32::MAX as u32).to_le_bytes()].concat();
    let outside = signed.windows(8).rposition(|at| at == range).unwrap();
    let mut changed = signed.clone();
    changed[outside] = 27;
    assert_refused!(&changed, &signer, SignatureError::Malformed);
}

#[test]
fn one_signature_of_the_pinned_key_is_enough_and_v3_names_the_signer_before_v2() {
    let unsigned = small_zip();
    let (old, new) = (Signer::new(KeyKind::P256), Signer::new(KeyKind::Rsa2048));
    let value = |signer: &Signer, scheme| {
        let algorithm = signer.algorithm();
        let digests = [(algorithm, content_digest(&unsigned, algorithm))];
        let signed = signed_data(scheme, &digests, &[signer.certificate()]);
        let signatures = [(algorithm, signer.signature(algorithm, &signed))];
        signer_block(scheme, &signed, &signatures, signer.public_key())
    };
    let both_schemes = with_block(
        &unsigned,
        &signing_block(&[
            (Scheme::V2.id(), signer_list(&[value(&old, Scheme::V2)])),
            (Scheme::V3.id(), signer_list(&[value(&new, Scheme::V3)])),
        ]),
    );
    let two_signers = [value(&new, Scheme::V2), value(&old, Scheme::V2)];
    let two_signers = with_block(
        &unsigned,
        &signing_block(&[(Scheme::V2.id(), signer_list(&two_signers))]),
    );
    for bytes in [both_schemes, two_signers] {
        for signer in [&old, &new] {
            let apk = open(&bytes, signer).unwrap();
            assert_eq!(apk.signer(), signer.fingerprint());
        }
        assert_eq!(
            super::signer(&Temp::new(&bytes).0).unwrap(),
            new.fingerprint()
        );
        assert_refused!(
            &bytes,
            &Signer::new(KeyKind::P256),
            SignatureError::OtherSigner
        );
    }
}

/// The one part of a genuine file that anyone can change, filled with what a zip reader looks for.
#[test]
fn nothing_in_the_signing_block_reaches_a_zip_reader() {
    let signer = Signer::new(KeyKind::P256);
    let genuine = small_zip();
    let signed = signer.sign(&genuine);
    let at = directory_at(&genuine);
    let pairs = &signed[at + 8..at + signed.len() - genuine.len() - 24];
    let genuine_value = pairs[12..].to_vec();
    let evil = Manifest::base(Encoding::Utf8).with(
        "package",
        false,
        crate::apk::fixture::Value::Str("org.example.evil".to_owned()),
    );
    let evil = zip(&[
        (MANIFEST_ENTRY, &evil.to_axml()),
        ("lib/arm64-v8a/evil", b"evil"),
    ]);
    for pairs in [
        vec![
            (0x7777_7777, evil.clone()),
            (Scheme::V2.id(), genuine_value.clone()),
        ],
        vec![
            (Scheme::V2.id(), genuine_value.clone()),
            (0x7777_7777, evil.repeat(3)),
        ],
    ] {
        let bytes = with_block(&genuine, &signing_block(&pairs));
        let mut apk = open(&bytes, &signer).unwrap();
        assert_eq!(
            read_info_from(&mut apk).unwrap(),
            read_info_from(std::io::Cursor::new(&genuine)).unwrap()
        );
        apk.rewind().unwrap();
        assert_eq!(whole(apk), genuine);
    }
}

#[test]
fn the_end_record_is_the_last_one_that_ends_the_file() {
    let signer = Signer::new(KeyKind::P256);
    let genuine = small_zip();
    let signed = signer.sign(&genuine);
    // A second end record, in the comment of the first or after it.
    let own_end = signed[signed.len() - 22..].to_vec();
    let mut commented = [&signed[..], &own_end].concat();
    refusal(&commented, &signer);
    let comment_len = commented.len() - 22 - 2;
    commented[comment_len..comment_len + 2].copy_from_slice(&22_u16.to_le_bytes());
    refusal(&commented, &signer);
}

#[test]
fn a_file_that_changes_after_the_check_gives_an_error_and_no_other_bytes() {
    let signer = Signer::new(KeyKind::P256);
    let chunk = 1024 * 1024;
    let unsigned = zip(&[("a", &noise(3 * chunk))]);
    let signed = signer.sign(&unsigned);
    let accepts = |_: &Fingerprint| true;

    let temp = Temp::new(&signed);
    let mut apk = temp.open(&accepts).unwrap();
    let file = File::options().write(true).open(&temp.0).unwrap();
    std::os::unix::fs::FileExt::write_all_at(&file, b"evil", chunk as u64 + 9).unwrap();
    let mut first = vec![0; chunk];
    apk.read_exact(&mut first).unwrap();
    assert!(first == unsigned[..chunk] && !apk.has_changed());
    let error = apk.read(&mut [0; 16]).unwrap_err();
    assert_eq!(
        error.to_string(),
        "the APK changed after its signature was checked"
    );
    assert!(apk.has_changed());

    let temp = Temp::new(&signed);
    let mut apk = temp.open(&accepts).unwrap();
    let file = File::options().write(true).open(&temp.0).unwrap();
    file.set_len(10).unwrap();
    assert!(apk.read_to_end(&mut Vec::new()).is_err());
    assert!(apk.has_changed());

    // The open file is the one that was checked, whatever its path leads to later.
    let temp = Temp::new(&signed);
    let apk = temp.open(&accepts).unwrap();
    fs::remove_file(&temp.0).unwrap();
    fs::write(&temp.0, b"evil").unwrap();
    assert!(whole(apk) == unsigned);
}

#[test]
fn a_fingerprint_is_read_from_the_digits_it_is_shown_as() {
    let fingerprint = Fingerprint::of(b"abc");
    let text = fingerprint.to_string();
    assert_eq!(
        text,
        "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad"
    );
    assert_eq!(Fingerprint::from_hex(&text), Some(fingerprint));
    assert_eq!(
        Fingerprint::from_hex(&text.to_uppercase()),
        Some(fingerprint)
    );
    for wrong in ["", &text[1..], &format!("{text}0"), &text.replace('b', "g")] {
        assert_eq!(Fingerprint::from_hex(wrong), None);
    }
}

#[test]
fn errors_hold_no_text_from_the_file() {
    let signer = Signer::new(KeyKind::P256);
    let mut signed = signer.sign(&zip(&[("secret-name", b"secret-data")]));
    signed[31] ^= 1;
    let error = refusal(&signed, &signer);
    assert_eq!(error.to_string(), "it has changed since it was signed");
    assert_eq!(format!("{error:?}"), "OtherContent");
}

/// Prints how long the check takes. Run by hand, in a release build.
#[test]
#[ignore = "writes a file of 700 MB; run by hand"]
fn time_the_check_on_a_large_apk() {
    let signer = Signer::new(KeyKind::Rsa2048);
    for algorithm in [0x0103, 0x0104] {
        let library = noise(700 * 1000 * 1000);
        let signed = signer.sign_as(&zip(&[("lib", &library)]), Scheme::V2, algorithm);
        drop(library);
        let temp = Temp::new(&signed);
        let start = std::time::Instant::now();
        let mut apk = temp.open(&|_| true).unwrap();
        let checked = start.elapsed();
        std::io::copy(&mut apk, &mut std::io::sink()).unwrap();
        println!(
            "{algorithm:#06x}: {} bytes checked in {checked:?}, read again in {:?}",
            signed.len(),
            start.elapsed() - checked
        );
    }
}
