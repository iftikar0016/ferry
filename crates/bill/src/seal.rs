//! Pressing and sealing pieces.

use std::fmt;

use base64::Engine as _;
use base64::engine::general_purpose::URL_SAFE_NO_PAD;
use chacha20poly1305::aead::AeadInPlace;
use chacha20poly1305::{KeyInit, Tag, XChaCha20Poly1305, XNonce};

const NONCE: usize = 24;
const TAG: usize = 16;

/// How a piece was pressed: the first byte of what is sealed.
const AS_IT_IS: u8 = 0;
const ZSTD: u8 = 1;

/// The secret of a link. Whoever has it can read the machine; whoever has not learns nothing but sizes.
#[derive(Clone)]
pub struct Key {
    secret: [u8; 32],
    names: [u8; 32],
    nonces: [u8; 32],
    cipher: XChaCha20Poly1305,
}

/// What a piece is found by: a hash of what it holds, made with the key, so that without the key nobody can tell
/// whether a machine holds a file they know.
#[derive(Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct Name(pub [u8; 16]);

/// A piece or a bill that was not sealed with this key, or was changed since.
#[derive(Clone, Debug, thiserror::Error, PartialEq, Eq)]
#[error("{0}")]
pub struct Damaged(pub &'static str);

impl Key {
    /// The key made of these bytes.
    #[must_use]
    pub fn new(secret: [u8; 32]) -> Self {
        let derived = |of| blake3::derive_key(of, &secret);
        Self {
            names: derived("ferry 2026-12-25 the names of pieces"),
            nonces: derived("ferry 2026-12-25 the nonces of pieces"),
            cipher: XChaCha20Poly1305::new(
                &derived("ferry 2026-12-25 the cipher of pieces").into(),
            ),
            secret,
        }
    }

    /// The key of one visit, of which both ends drew a part.
    #[must_use]
    pub fn of_visit(&self, fresh: &[u8]) -> Self {
        Self::new(blake3::derive_key("ferry 2026-12-27 the line of a visit", &[&self.secret[..], fresh].concat()))
    }

    /// A key nobody has yet.
    ///
    /// # Panics
    ///
    /// When the system has no random numbers to give.
    #[cfg(feature = "press")]
    #[must_use]
    pub fn fresh() -> Self {
        let mut secret = [0; 32];
        getrandom::fill(&mut secret).expect("the system gives random numbers");
        Self::new(secret)
    }

    /// The key a link ends in.
    #[must_use]
    pub fn read(text: &str) -> Option<Self> {
        let bytes = URL_SAFE_NO_PAD.decode(text).ok()?;
        Some(Self::new(bytes.try_into().ok()?))
    }

    /// The key as a link ends in it. This is the secret itself.
    #[must_use]
    pub fn written(&self) -> String {
        URL_SAFE_NO_PAD.encode(self.secret)
    }

    /// The name of the piece that holds `plain`.
    #[must_use]
    pub fn name(&self, plain: &[u8]) -> Name {
        let hash = blake3::keyed_hash(&self.names, plain);
        let mut name = [0; 16];
        name.copy_from_slice(&hash.as_bytes()[..16]);
        Name(name)
    }

    /// Seals `pressed`. The nonce is made of what is sealed, so the same bytes always seal to the same bytes, and two
    /// different ones never share a nonce.
    #[must_use]
    pub fn seal(&self, mut pressed: Vec<u8>) -> Vec<u8> {
        let hash = blake3::keyed_hash(&self.nonces, &pressed);
        let nonce = &hash.as_bytes()[..NONCE];
        let tag = self
            .cipher
            .encrypt_in_place_detached(XNonce::from_slice(nonce), b"", &mut pressed)
            .expect("a piece is far shorter than the cipher's limit");
        let mut sealed = Vec::with_capacity(NONCE + pressed.len() + TAG);
        sealed.extend_from_slice(nonce);
        sealed.append(&mut pressed);
        sealed.extend_from_slice(&tag);
        sealed
    }

    /// Opens what [`Key::seal`] sealed.
    ///
    /// # Errors
    ///
    /// When it was sealed with another key or changed since.
    pub fn open(&self, sealed: &[u8]) -> Result<Vec<u8>, Damaged> {
        if sealed.len() < NONCE + TAG {
            return Err(Damaged("it is too short to be a sealed piece"));
        }
        let (nonce, rest) = sealed.split_at(NONCE);
        let (body, tag) = rest.split_at(rest.len() - TAG);
        let mut body = body.to_vec();
        self.cipher
            .decrypt_in_place_detached(
                XNonce::from_slice(nonce),
                b"",
                &mut body,
                Tag::from_slice(tag),
            )
            .map_err(|_| Damaged("it was sealed with another key, or changed since"))?;
        Ok(body)
    }

    /// Opens and unpresses the piece `name`, and makes sure it is that very piece.
    ///
    /// # Errors
    ///
    /// When it is any other.
    pub fn piece(&self, name: Name, sealed: &[u8]) -> Result<Vec<u8>, Damaged> {
        let plain = unpress(&self.open(sealed)?, crate::PIECE)?;
        if self.name(&plain) != name {
            return Err(Damaged("it is a whole piece, but not the one the bill names"));
        }
        Ok(plain)
    }
}

impl fmt::Debug for Key {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("Key(…)")
    }
}

impl PartialEq for Key {
    fn eq(&self, other: &Self) -> bool {
        self.secret == other.secret
    }
}

impl Eq for Key {}

impl fmt::Debug for Name {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        self.0.iter().try_for_each(|byte| write!(f, "{byte:02x}"))
    }
}

/// Presses `plain`, or leaves it as it is when pressing gains nothing.
#[cfg(feature = "press")]
#[must_use]
pub fn press(plain: &[u8]) -> Vec<u8> {
    press_at(plain, 3)
}

/// Presses harder, and more slowly: for what many will wait for.
#[cfg(feature = "press")]
#[must_use]
pub fn press_hard(plain: &[u8]) -> Vec<u8> {
    press_at(plain, 12)
}

#[cfg(feature = "press")]
fn press_at(plain: &[u8], level: i32) -> Vec<u8> {
    let mut pressed = vec![ZSTD];
    match zstd::bulk::compress(plain, level) {
        Ok(small) if small.len() < plain.len() => pressed.extend_from_slice(&small),
        _ => {
            pressed[0] = AS_IT_IS;
            pressed.extend_from_slice(plain);
        }
    }
    pressed
}

/// What [`press`] pressed, which is `most` bytes at most.
///
/// # Errors
///
/// When it is something else, or longer.
pub fn unpress(pressed: &[u8], most: usize) -> Result<Vec<u8>, Damaged> {
    match pressed.split_first() {
        Some((&AS_IT_IS, plain)) if plain.len() <= most => Ok(plain.to_vec()),
        Some((&AS_IT_IS, _)) => Err(Damaged("it holds more than it may")),
        #[cfg(feature = "press")]
        Some((&ZSTD, small)) => {
            zstd::bulk::decompress(small, most).map_err(|_| Damaged("it cannot be unpressed"))
        }
        #[cfg(not(feature = "press"))]
        Some((&ZSTD, small)) => without_c(small, most),
        _ => Err(Damaged("it was pressed in a way this ferry does not know")),
    }
}

/// Unpresses without any C code, as a browser does.
#[cfg_attr(feature = "press", allow(dead_code))]
fn without_c(small: &[u8], most: usize) -> Result<Vec<u8>, Damaged> {
    use ruzstd::io::Read as _;
    let bad = |_| Damaged("it cannot be unpressed");
    let mut stream = ruzstd::decoding::StreamingDecoder::new(small).map_err(|_| bad(()))?;
    let mut plain = Vec::new();
    let mut part = [0; 16 * 1024];
    loop {
        match stream.read(&mut part) {
            Ok(0) => return Ok(plain),
            Ok(read) if plain.len() + read > most => {
                return Err(Damaged("it holds more than it may"));
            }
            Ok(read) => plain.extend_from_slice(&part[..read]),
            Err(_) => return Err(bad(())),
        }
    }
}

#[cfg(all(test, feature = "press"))]
mod tests {
    use super::*;

    fn text() -> Vec<u8> {
        b"a running machine becomes a link. ".repeat(900)
    }

    #[test]
    fn a_piece_comes_back_as_it_was_and_only_with_its_key() {
        let key = Key::fresh();
        for plain in [Vec::new(), vec![7; 1], text(), (0..=255).cycle().take(crate::PIECE).collect()] {
            let sealed = key.seal(press(&plain));
            assert_eq!(key.piece(key.name(&plain), &sealed).unwrap(), plain);
            assert!(Key::fresh().piece(key.name(&plain), &sealed).is_err());
            let pressed = press(&plain);
            if pressed[0] == ZSTD {
                assert_eq!(without_c(&pressed[1..], crate::PIECE).unwrap(), plain);
            }
        }
    }

    #[test]
    fn every_changed_byte_is_noticed() {
        let key = Key::new([3; 32]);
        let plain = text();
        let sealed = key.seal(press(&plain));
        for at in 0..sealed.len() {
            let mut changed = sealed.clone();
            changed[at] ^= 1;
            assert!(key.piece(key.name(&plain), &changed).is_err(), "byte {at}");
        }
        assert!(key.piece(key.name(b"another"), &sealed).is_err());
    }

    #[test]
    fn the_same_piece_has_the_same_name_under_one_key_alone() {
        let (one, other) = (Key::new([1; 32]), Key::new([2; 32]));
        assert_eq!(one.name(b"x"), one.name(b"x"));
        assert_ne!(one.name(b"x"), other.name(b"x"));
        assert_ne!(one.name(b"x"), one.name(b"y"));
        assert_eq!(one.seal(press(&text())), one.seal(press(&text())));
    }

    #[test]
    fn a_piece_longer_than_it_may_be_is_refused() {
        assert!(unpress(&press(&vec![0; 100_000]), crate::PIECE).is_err());
        assert!(unpress(&press(&vec![0; crate::PIECE]), crate::PIECE).is_ok());
        assert!(without_c(&press(&vec![0; 100_000])[1..], crate::PIECE).is_err());
        // One that was not pressed, since that would gain nothing, is held to the same.
        assert!(unpress(&[&[AS_IT_IS][..], &[1; 11]].concat(), 10).is_err());
        assert!(unpress(&[&[AS_IT_IS][..], &[1; 10]].concat(), 10).is_ok());
        assert!(unpress(&[9, 1, 2], 10).is_err());
        assert!(unpress(&[], 10).is_err());
    }

    #[test]
    fn a_key_is_read_back_as_it_was_written_and_never_shown() {
        let key = Key::fresh();
        assert_eq!(Key::read(&key.written()), Some(key.clone()));
        assert_eq!(key.written().len(), 43);
        assert_eq!(Key::read("short"), None);
        assert_eq!(format!("{key:?}"), "Key(…)");
    }
}
