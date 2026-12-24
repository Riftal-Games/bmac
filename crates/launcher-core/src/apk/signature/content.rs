//! What a signature covers: the file without its signing block, hashed in chunks.

use std::fs::File;
use std::io::{self, Read, Seek, SeekFrom};
use std::os::unix::fs::FileExt;

use sha2::{Digest, Sha256, Sha512};

use super::block::{self, Claim, Layout, Signer};
use super::{Fingerprint, SignatureError, certificate};

/// The entries, the central directory and the end record are each cut into chunks of this size, the last of each
/// shorter.
const CHUNK: u64 = 1 << 20;

/// In order of strength.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub(super) enum Hash {
    Sha256,
    Sha512,
}

impl Hash {
    /// The hash of `prefix`, `count` and `bytes`, the form of both a chunk's digest and the whole file's.
    fn of(self, prefix: u8, count: u64, bytes: &[u8]) -> Vec<u8> {
        fn hash<D: Digest>(header: [u8; 5], bytes: &[u8]) -> Vec<u8> {
            let hash = D::new().chain_update(header).chain_update(bytes);
            hash.finalize().to_vec()
        }
        // Chunks are small, and the four-byte sizes and offsets of a zip allow only some thousands of them.
        let [a, b, c, d] = (count as u32).to_le_bytes();
        let header = [prefix, a, b, c, d];
        match self {
            Self::Sha256 => hash::<Sha256>(header, bytes),
            Self::Sha512 => hash::<Sha512>(header, bytes),
        }
    }

    fn chunk(self, bytes: &[u8]) -> Vec<u8> {
        self.of(0xa5, bytes.len() as u64, bytes)
    }
}

/// A chunk of the signed zip.
#[derive(Clone, Copy)]
struct Chunk {
    index: usize,
    /// Its place in the signed zip.
    start: u64,
    len: u64,
    /// Its place in the file, or `None` for the end record, which the file does not hold as it was signed.
    in_file: Option<u64>,
}

impl Layout {
    /// The length of the signed zip.
    fn len(&self) -> u64 {
        self.entries + self.directory_len + self.end.len() as u64
    }

    /// The chunk that holds the byte at `position` of the signed zip, or `None` past its end.
    fn chunk_at(&self, position: u64) -> Option<Chunk> {
        let parts = [
            (self.entries, Some(0)),
            (self.directory_len, Some(self.directory_offset)),
            (self.end.len() as u64, None),
        ];
        let (mut index, mut part_start) = (0, 0);
        for (len, in_file) in parts {
            if position < part_start + len {
                let nth = (position - part_start) / CHUNK;
                let offset = nth * CHUNK;
                return Some(Chunk {
                    index: index + nth as usize,
                    start: part_start + offset,
                    len: CHUNK.min(len - offset),
                    in_file: in_file.map(|at: u64| at + offset),
                });
            }
            index += len.div_ceil(CHUNK) as usize;
            part_start += len;
        }
        None
    }

    /// Reads `chunk` into `bytes`, in place of what is there.
    fn read(&self, file: &File, chunk: Chunk, bytes: &mut Vec<u8>) -> io::Result<()> {
        bytes.clear();
        match chunk.in_file {
            Some(at) => {
                bytes.resize(chunk.len as usize, 0);
                file.read_exact_at(bytes, at)
            }
            None => {
                bytes.extend_from_slice(&self.end);
                Ok(())
            }
        }
    }

    /// The digests of all chunks, one after the other.
    fn digests(&self, file: &File, hash: Hash) -> Result<Digests, SignatureError> {
        let mut digests = Vec::new();
        let mut bytes = Vec::new();
        let mut position = 0;
        let mut count = 0;
        while let Some(chunk) = self.chunk_at(position) {
            self.read(file, chunk, &mut bytes)
                .map_err(SignatureError::Read)?;
            digests.extend(hash.chunk(&bytes));
            position = chunk.start + chunk.len;
            count += 1;
        }
        let whole = hash.of(0x5a, count, &digests);
        Ok(Digests {
            hash,
            chunks: digests,
            whole,
        })
    }
}

struct Digests {
    hash: Hash,
    chunks: Vec<u8>,
    /// The digest that is signed: of all the others.
    whole: Vec<u8>,
}

impl Digests {
    fn is_chunk(&self, chunk: Chunk, bytes: &[u8]) -> bool {
        let digest = self.hash.chunk(bytes);
        self.chunks.chunks_exact(digest.len()).nth(chunk.index) == Some(&digest)
    }
}

/// An APK with a signature that holds, open for reading. It reads as the zip that was signed, without the signing block.
/// What it gives was checked against the signature as it was read, whatever else writes to the file meanwhile.
pub struct SignedApk {
    file: File,
    layout: Layout,
    digests: Digests,
    signer: Fingerprint,
    position: u64,
    /// The chunk read last, which `bytes` holds.
    loaded: Option<Chunk>,
    bytes: Vec<u8>,
    changed: bool,
}

impl SignedApk {
    /// Checks the APK in `file`, reading it whole at most once for each of the two hashes the schemes use. Signers whose
    /// certificate `accepts` refuses are passed over before anything of theirs is checked. The first signer that is left
    /// and whose signature holds is the APK's.
    pub fn open(
        file: File,
        accepts: &dyn Fn(&Fingerprint) -> bool,
    ) -> Result<Self, SignatureError> {
        let (layout, pairs) = block::locate(&file)?;
        let mut hashed: Vec<Digests> = Vec::new();
        let mut refused = None;
        for signer in block::signers(&pairs)? {
            let claim = match checked_claim(&signer, accepts) {
                Ok(claim) => claim,
                Err(error) => {
                    refused.get_or_insert(error);
                    continue;
                }
            };
            let hash = claim.algorithm.hash();
            let known = hashed.iter().position(|digests| digests.hash == hash);
            let at = match known {
                Some(at) => at,
                None => {
                    hashed.push(layout.digests(&file, hash)?);
                    hashed.len() - 1
                }
            };
            if hashed[at].whole == claim.digest {
                return Ok(Self {
                    signer: Fingerprint::of(signer.certificate),
                    digests: hashed.swap_remove(at),
                    file,
                    layout,
                    position: 0,
                    loaded: None,
                    bytes: Vec::new(),
                    changed: false,
                });
            }
            refused.get_or_insert(SignatureError::OtherContent);
        }
        Err(refused.unwrap_or(SignatureError::NoSignature))
    }

    /// The certificate it is signed with.
    pub fn signer(&self) -> Fingerprint {
        self.signer
    }

    /// Whether a read has failed because the file is no longer the one that was checked.
    pub fn has_changed(&self) -> bool {
        self.changed
    }

    /// Reads `chunk` once more and compares it with what was signed.
    fn load(&mut self, chunk: Chunk) -> io::Result<()> {
        self.loaded = None;
        let read = self.layout.read(&self.file, chunk, &mut self.bytes);
        if let Err(error) = read {
            self.changed |= error.kind() == io::ErrorKind::UnexpectedEof;
            return Err(error);
        }
        if !self.digests.is_chunk(chunk, &self.bytes) {
            self.changed = true;
            return Err(io::Error::new(
                io::ErrorKind::InvalidData,
                "the APK changed after its signature was checked",
            ));
        }
        self.loaded = Some(chunk);
        Ok(())
    }
}

/// The signature of `signer` to compare the file with, once it is known to be from an accepted certificate's key.
fn checked_claim<'a>(
    signer: &Signer<'a>,
    accepts: &dyn Fn(&Fingerprint) -> bool,
) -> Result<Claim<'a>, SignatureError> {
    if !accepts(&Fingerprint::of(signer.certificate)) {
        return Err(SignatureError::OtherSigner);
    }
    let claim = signer.claim()?;
    certificate::check(signer, &claim)?;
    Ok(claim)
}

impl Read for SignedApk {
    fn read(&mut self, buf: &mut [u8]) -> io::Result<usize> {
        let Some(chunk) = self.layout.chunk_at(self.position) else {
            return Ok(0);
        };
        if self.loaded.map(|loaded| loaded.index) != Some(chunk.index) {
            self.load(chunk)?;
        }
        let read = (&self.bytes[(self.position - chunk.start) as usize..]).read(buf)?;
        self.position += read as u64;
        Ok(read)
    }
}

impl Seek for SignedApk {
    fn seek(&mut self, to: SeekFrom) -> io::Result<u64> {
        let position = match to {
            SeekFrom::Start(at) => Some(at),
            SeekFrom::Current(by) => self.position.checked_add_signed(by),
            SeekFrom::End(by) => self.layout.len().checked_add_signed(by),
        };
        self.position = position.ok_or(io::ErrorKind::InvalidInput)?;
        Ok(self.position)
    }
}
