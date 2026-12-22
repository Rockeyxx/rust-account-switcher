//! A stream that is encrypted in pieces of 1 MB, so that a large login needs little RAM.
//!
//! Every piece knows its place and whether it is the last one. So a piece that was changed, moved
//! or cut off shows when the stream is read.

use std::io::{self, Read, Write};

use aead_stream::{DecryptorBE32, EncryptorBE32};
use aes_gcm::Aes256Gcm;

const PIECE: usize = 1 << 20;
/// AES-GCM adds 16 bytes to each piece, which prove that it was not changed.
const SEALED_PIECE: usize = PIECE + 16;

/// The key of one file, and the random start of its counter.
pub struct Secret {
    pub key: [u8; 32],
    pub nonce: [u8; 7],
}

pub struct Sealer<W> {
    to: W,
    cipher: EncryptorBE32<Aes256Gcm>,
    about: Vec<u8>,
    piece: Vec<u8>,
}

impl<W: Write> Sealer<W> {
    /// `about` is not stored. The same text is needed to read the stream again.
    pub fn new(to: W, secret: &Secret, about: &[u8]) -> Self {
        Self {
            to,
            cipher: EncryptorBE32::new(&secret.key.into(), &secret.nonce.into()),
            about: about.into(),
            piece: Vec::with_capacity(SEALED_PIECE),
        }
    }

    /// Writes the last piece. Without this call, the stream cannot be read.
    pub fn finish(mut self) -> io::Result<W> {
        self.cipher
            .encrypt_last_in_place(&self.about, &mut self.piece)
            .map_err(|_| io::Error::other("cannot be encrypted"))?;
        self.to.write_all(&self.piece)?;
        Ok(self.to)
    }
}

impl<W: Write> Write for Sealer<W> {
    fn write(&mut self, data: &[u8]) -> io::Result<usize> {
        // A full piece waits until more follows, because it could be the last one.
        if self.piece.len() == PIECE && !data.is_empty() {
            self.cipher
                .encrypt_next_in_place(&self.about, &mut self.piece)
                .map_err(|_| io::Error::other("cannot be encrypted"))?;
            self.to.write_all(&self.piece)?;
            self.piece.clear();
        }
        let count = data.len().min(PIECE - self.piece.len());
        self.piece.extend_from_slice(&data[..count]);
        Ok(count)
    }

    fn flush(&mut self) -> io::Result<()> {
        self.to.flush()
    }
}

pub struct Opener<R> {
    from: R,
    /// Nothing after the last piece.
    cipher: Option<DecryptorBE32<Aes256Gcm>>,
    about: Vec<u8>,
    piece: Vec<u8>,
    read: usize,
    next: Vec<u8>,
}

impl<R: Read> Opener<R> {
    pub fn new(mut from: R, secret: &Secret, about: &[u8]) -> io::Result<Self> {
        let next = read_piece(&mut from)?;
        Ok(Self {
            from,
            cipher: Some(DecryptorBE32::new(&secret.key.into(), &secret.nonce.into())),
            about: about.into(),
            piece: Vec::new(),
            read: 0,
            next,
        })
    }

    fn open_next(&mut self) -> io::Result<()> {
        let Some(mut cipher) = self.cipher.take() else {
            return Ok(());
        };
        let after = read_piece(&mut self.from)?;
        self.piece = std::mem::replace(&mut self.next, after);
        self.read = 0;
        let opened = if self.next.is_empty() {
            cipher.decrypt_last_in_place(&self.about, &mut self.piece)
        } else {
            let opened = cipher.decrypt_next_in_place(&self.about, &mut self.piece);
            self.cipher = Some(cipher);
            opened
        };
        opened.map_err(|_| {
            self.cipher = None;
            self.piece.clear();
            io::Error::new(io::ErrorKind::InvalidData, "damaged")
        })
    }
}

fn read_piece(from: &mut impl Read) -> io::Result<Vec<u8>> {
    let mut piece = Vec::new();
    from.take(SEALED_PIECE as u64).read_to_end(&mut piece)?;
    Ok(piece)
}

impl<R: Read> Read for Opener<R> {
    fn read(&mut self, buffer: &mut [u8]) -> io::Result<usize> {
        if self.read == self.piece.len() {
            self.open_next()?;
        }
        let left = &self.piece[self.read..];
        let count = left.len().min(buffer.len());
        buffer[..count].copy_from_slice(&left[..count]);
        self.read += count;
        Ok(count)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const SECRET: Secret = Secret {
        key: [7; 32],
        nonce: [9; 7],
    };

    fn sealed(plain: &[u8]) -> Vec<u8> {
        let mut sealer = Sealer::new(Vec::new(), &SECRET, b"about");
        for part in plain.chunks(300_000) {
            sealer.write_all(part).unwrap();
        }
        sealer.finish().unwrap()
    }

    fn opened(sealed: &[u8], secret: &Secret, about: &[u8]) -> io::Result<Vec<u8>> {
        let mut plain = Vec::new();
        Opener::new(sealed, secret, about)?.read_to_end(&mut plain)?;
        Ok(plain)
    }

    fn text(length: usize) -> Vec<u8> {
        (0..length).map(|i| (i % 251) as u8).collect()
    }

    #[test]
    fn every_length_comes_back() {
        for length in [0, 1, PIECE - 1, PIECE, PIECE + 1, 2 * PIECE, 2 * PIECE + 5] {
            let plain = text(length);
            let sealed = sealed(&plain);
            let pieces = length.div_ceil(PIECE).max(1);
            assert_eq!(sealed.len(), length + 16 * pieces, "{length}");
            assert!(
                opened(&sealed, &SECRET, b"about").unwrap() == plain,
                "{length}"
            );
        }
    }

    #[test]
    fn any_change_shows() {
        let good = sealed(&text(2 * PIECE + 5));
        let damaged = |change: &dyn Fn(&mut Vec<u8>)| {
            let mut bytes = good.clone();
            change(&mut bytes);
            let error = opened(&bytes, &SECRET, b"about").unwrap_err();
            assert_eq!(error.kind(), io::ErrorKind::InvalidData);
        };
        damaged(&|b| b[0] ^= 1);
        damaged(&|b| b[PIECE + 20] ^= 1);
        damaged(&|b| *b.last_mut().unwrap() ^= 1);
        // Cut in a piece, and exactly between two.
        damaged(&|b| b.truncate(b.len() - 1));
        damaged(&|b| b.truncate(2 * SEALED_PIECE));
        damaged(&|b| b.truncate(SEALED_PIECE));
        damaged(&|b| b.clear());
        damaged(&|b| b.push(0));
        // Two pieces in the wrong order.
        damaged(&|b| b[..2 * SEALED_PIECE].rotate_left(SEALED_PIECE));
    }

    #[test]
    fn another_key_or_another_account_does_not_open_it() {
        let sealed = sealed(b"coyote");
        let other_key = Secret {
            key: [8; 32],
            ..SECRET
        };
        assert!(opened(&sealed, &other_key, b"about").is_err());
        assert!(opened(&sealed, &SECRET, b"other").is_err());
    }
}
