//! The signing block: where it sits, and the signers in it.

use std::fs::File;
use std::os::unix::fs::FileExt;

use super::SignatureError;
use super::content::Hash;

const END_MAGIC: [u8; 4] = 0x0605_4b50_u32.to_le_bytes();
const END_LEN: usize = 22;
/// Where the end record holds the central directory's size, its offset, and the length of the comment that ends it.
const DIRECTORY_SIZE_AT: usize = 12;
const DIRECTORY_OFFSET_AT: usize = 16;
const COMMENT_LEN_AT: usize = 20;

const BLOCK_MAGIC: &[u8; 16] = b"APK Sig Block 42";
/// The size field and the magic that end the block. Its first field is the same size, which does not count that field.
const FOOTER_LEN: usize = 24;
/// Real blocks are some kilobytes, with Google Play's own data and padding in them.
const MAX_BLOCK: u64 = 4 << 20;

const V2_ID: u32 = 0x7109_871a;
const V3_ID: u32 = 0xf053_68c0;

/// As many as Android takes.
const MAX_SIGNERS: usize = 10;

/// Where the parts of a signed APK are.
pub(super) struct Layout {
    /// The entries' length. They start the file, and the signing block follows them.
    pub(super) entries: u64,
    pub(super) directory_offset: u64,
    pub(super) directory_len: u64,
    /// The end record as it was signed, with the central directory right after the entries.
    pub(super) end: Vec<u8>,
}

/// Finds the parts of the APK `file`, and returns its signing block's ID-value pairs with them.
///
/// There is one way to read a file here: the end record is the last one whose comment reaches the end of the file, the
/// central directory reaches from its offset to that record, and the signing block reaches to that offset.
pub(super) fn locate(file: &File) -> Result<(Layout, Vec<u8>), SignatureError> {
    let len = file.metadata().map_err(SignatureError::Read)?.len();
    let tail_len = len.min((END_LEN + usize::from(u16::MAX)) as u64);
    let tail = read(file, len - tail_len, tail_len)?;
    let end_at = (0..=tail.len().saturating_sub(END_LEN))
        .rev()
        .find(|&at| is_end_record(&tail[at..]))
        .ok_or(SignatureError::NotAnApk)?;
    let mut end = tail[end_at..].to_vec();
    let directory_len = u64::from(u32_at(&end, DIRECTORY_SIZE_AT));
    let directory_offset = u64::from(u32_at(&end, DIRECTORY_OFFSET_AT));
    if directory_offset + directory_len != len - end.len() as u64 {
        return Err(SignatureError::NotAnApk);
    }

    let Some(footer_at) = directory_offset.checked_sub(FOOTER_LEN as u64) else {
        return Err(SignatureError::NoSignature);
    };
    let footer = read(file, footer_at, FOOTER_LEN as u64)?;
    let (size, magic) = footer.split_at(8);
    if magic != BLOCK_MAGIC {
        return Err(SignatureError::NoSignature);
    }
    let block_size = Fields(size).u64()?;
    if !(FOOTER_LEN as u64..=MAX_BLOCK).contains(&block_size) {
        return Err(SignatureError::Malformed);
    }
    let entries = directory_offset
        .checked_sub(block_size + 8)
        .ok_or(SignatureError::Malformed)?;
    let mut pairs = read(file, entries, block_size + 8 - FOOTER_LEN as u64)?;
    if pairs[..8] != *size {
        return Err(SignatureError::Malformed);
    }
    pairs.drain(..8);

    let as_signed = u32::try_from(entries).map_err(|_| SignatureError::Malformed)?;
    end[DIRECTORY_OFFSET_AT..DIRECTORY_OFFSET_AT + 4].copy_from_slice(&as_signed.to_le_bytes());
    let layout = Layout {
        entries,
        directory_offset,
        directory_len,
        end,
    };
    Ok((layout, pairs))
}

fn read(file: &File, offset: u64, len: u64) -> Result<Vec<u8>, SignatureError> {
    let mut bytes = vec![0; len as usize];
    file.read_exact_at(&mut bytes, offset)
        .map_err(SignatureError::Read)?;
    Ok(bytes)
}

/// Whether `bytes`, which end where the file does, are an end record and its comment and nothing more.
fn is_end_record(bytes: &[u8]) -> bool {
    bytes.len() >= END_LEN
        && bytes.starts_with(&END_MAGIC)
        && usize::from(u16::from_le_bytes([
            bytes[COMMENT_LEN_AT],
            bytes[COMMENT_LEN_AT + 1],
        ])) == bytes.len() - END_LEN
}

fn u32_at(bytes: &[u8], at: usize) -> u32 {
    u32::from_le_bytes([bytes[at], bytes[at + 1], bytes[at + 2], bytes[at + 3]])
}

/// One signer of one scheme.
pub(super) struct Signer<'a> {
    /// What the signatures are over. The other fields but `signatures` and `public_key` are parts of it.
    pub(super) signed_data: &'a [u8],
    /// The first certificate in the list, which is the signer's own. The rest is its chain, which no scheme uses.
    pub(super) certificate: &'a [u8],
    digests: Vec<(u32, &'a [u8])>,
    signatures: Vec<(u32, &'a [u8])>,
    pub(super) public_key: &'a [u8],
}

/// A signature, and the digest of the file that belongs to it.
pub(super) struct Claim<'a> {
    pub(super) algorithm: Algorithm,
    pub(super) signature: &'a [u8],
    pub(super) digest: &'a [u8],
}

impl<'a> Signer<'a> {
    /// The signature to check: the strongest that bmac can.
    ///
    /// The digests are signed and the list of signatures is not, so both have to name the same algorithms. A signature
    /// of an algorithm bmac does not know can therefore stand beside the one it checks, and can neither have been taken
    /// out nor put in.
    pub(super) fn claim(&self) -> Result<Claim<'a>, SignatureError> {
        let ids = |list: &[(u32, &[u8])]| list.iter().map(|(id, _)| *id).collect::<Vec<_>>();
        if ids(&self.digests) != ids(&self.signatures) {
            return Err(SignatureError::Malformed);
        }
        self.signatures
            .iter()
            .zip(&self.digests)
            .filter_map(|((id, signature), (_, digest))| {
                Some(Claim {
                    algorithm: Algorithm::from_id(*id)?,
                    signature,
                    digest,
                })
            })
            .max_by_key(|claim| claim.algorithm.hash())
            .ok_or(SignatureError::UnknownAlgorithm)
    }
}

/// The signature algorithms bmac checks. DSA (0x0301) is not one, nor are those with an fs-verity digest (0x0421, 0x0423,
/// 0x0425), which signing tools add beside one of these.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum Algorithm {
    RsaPssSha256,
    RsaPssSha512,
    RsaPkcs1Sha256,
    RsaPkcs1Sha512,
    EcdsaSha256,
    EcdsaSha512,
}

impl Algorithm {
    fn from_id(id: u32) -> Option<Self> {
        Some(match id {
            0x0101 => Self::RsaPssSha256,
            0x0102 => Self::RsaPssSha512,
            0x0103 => Self::RsaPkcs1Sha256,
            0x0104 => Self::RsaPkcs1Sha512,
            0x0201 => Self::EcdsaSha256,
            0x0202 => Self::EcdsaSha512,
            _ => return None,
        })
    }

    pub(super) fn hash(self) -> Hash {
        match self {
            Self::RsaPssSha256 | Self::RsaPkcs1Sha256 | Self::EcdsaSha256 => Hash::Sha256,
            Self::RsaPssSha512 | Self::RsaPkcs1Sha512 | Self::EcdsaSha512 => Hash::Sha512,
        }
    }
}

/// The signers in a signing block's ID-value `pairs`, those of scheme v3 first. Pairs with other IDs are skipped, as
/// the schemes ask for, and so is any after the first with one ID.
pub(super) fn signers(pairs: &[u8]) -> Result<Vec<Signer<'_>>, SignatureError> {
    let (mut v2, mut v3) = (None, None);
    let mut pairs = Fields(pairs);
    while !pairs.is_empty() {
        let len = usize::try_from(pairs.u64()?).map_err(|_| SignatureError::Malformed)?;
        let mut pair = Fields(pairs.take(len)?);
        match pair.u32()? {
            V2_ID => _ = v2.get_or_insert(pair.0),
            V3_ID => _ = v3.get_or_insert(pair.0),
            _ => {}
        }
    }
    let mut found = Vec::new();
    for (scheme, is_v3) in [(v3, true), (v2, false)] {
        let Some(scheme) = scheme else {
            continue;
        };
        let mut signers = Fields(Fields(scheme).prefixed()?);
        let before = found.len();
        while !signers.is_empty() {
            if found.len() - before == MAX_SIGNERS {
                return Err(SignatureError::Malformed);
            }
            found.push(signer(signers.prefixed()?, is_v3)?);
        }
    }
    Ok(found)
}

/// Bytes after a structure's last field are left alone, as Android does: its own signing tool leaves four in `signed
/// data`.
fn signer(bytes: &[u8], is_v3: bool) -> Result<Signer<'_>, SignatureError> {
    let mut signer = Fields(bytes);
    let signed_data = signer.prefixed()?;
    let mut signed = Fields(signed_data);
    let digests = algorithm_list(signed.prefixed()?)?;
    let certificate = Fields(signed.prefixed()?).prefixed()?;
    if is_v3 {
        // The Android versions the signer is for, which stand in the signed data and once more outside it.
        let range = signed.take(8)?;
        if signer.take(8)? != range {
            return Err(SignatureError::Malformed);
        }
    }
    let signatures = algorithm_list(signer.prefixed()?)?;
    let public_key = signer.prefixed()?;
    Ok(Signer {
        signed_data,
        certificate,
        digests,
        signatures,
        public_key,
    })
}

/// A list of an algorithm's ID and a value each.
fn algorithm_list(bytes: &[u8]) -> Result<Vec<(u32, &[u8])>, SignatureError> {
    let mut list = Vec::new();
    let mut items = Fields(bytes);
    while !items.is_empty() {
        let mut item = Fields(items.prefixed()?);
        list.push((item.u32()?, item.prefixed()?));
    }
    Ok(list)
}

/// The bytes left of a structure. Every read is checked against them.
struct Fields<'a>(&'a [u8]);

impl<'a> Fields<'a> {
    fn is_empty(&self) -> bool {
        self.0.is_empty()
    }

    fn take(&mut self, len: usize) -> Result<&'a [u8], SignatureError> {
        let (taken, rest) = self
            .0
            .split_at_checked(len)
            .ok_or(SignatureError::Malformed)?;
        self.0 = rest;
        Ok(taken)
    }

    fn array<const N: usize>(&mut self) -> Result<[u8; N], SignatureError> {
        let bytes = self.take(N)?;
        bytes.try_into().map_err(|_| SignatureError::Malformed)
    }

    fn u32(&mut self) -> Result<u32, SignatureError> {
        self.array().map(u32::from_le_bytes)
    }

    fn u64(&mut self) -> Result<u64, SignatureError> {
        self.array().map(u64::from_le_bytes)
    }

    /// A field with its length before it.
    fn prefixed(&mut self) -> Result<&'a [u8], SignatureError> {
        let len = usize::try_from(self.u32()?).map_err(|_| SignatureError::Malformed)?;
        self.take(len)
    }
}
