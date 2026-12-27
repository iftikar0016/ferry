//! A visit's line: what the old server and the tab say to each other. Whoever reads the line on the way learns nothing but
//! sizes and times. A message that was changed, left out, doubled, or that belongs to another visit is not opened.

use crate::seal::{Damaged, Key};

/// The random bytes each end begins with, in the clear.
pub const FRESH: usize = 16;
const HEAD: usize = 1 + 1 + 8 + 4;

/// One end of a line.
pub struct Channel {
    key: Key,
    server: bool,
    said: u64,
    heard: u64,
}

impl Channel {
    /// The line between a server and a tab that both have `secret`, and that began with these bytes of each.
    #[must_use]
    pub fn new(secret: &Key, server: [u8; FRESH], tab: [u8; FRESH], is_server: bool) -> Self {
        Self { key: secret.of_visit(&[server, tab].concat()), server: is_server, said: 0, heard: 0 }
    }

    /// The key of this visit alone, for what does not come in turn.
    #[must_use]
    pub fn key(&self) -> &Key {
        &self.key
    }

    /// The next message.
    #[must_use]
    pub fn seal(&mut self, says: &[u8]) -> Vec<u8> {
        self.said += 1;
        let mut plain = head(self.server, self.said, says);
        press(&mut plain, says);
        self.key.seal(plain)
    }

    /// Opens the next message, of at most `most` bytes.
    ///
    /// # Errors
    ///
    /// When it is not the next one the other end sealed.
    pub fn open(&mut self, sealed: &[u8], most: usize) -> Result<Vec<u8>, Damaged> {
        let plain = self.key.open(sealed)?;
        let wanted = head(!self.server, self.heard + 1, &[]);
        if plain.len() < HEAD || plain[0] != wanted[0] || plain[2..10] != wanted[2..10] {
            return Err(Damaged("a message is missing, or came twice"));
        }
        let says = unpress(&plain, most)?;
        self.heard += 1;
        Ok(says)
    }
}

fn head(server: bool, number: u64, says: &[u8]) -> Vec<u8> {
    let mut plain = Vec::with_capacity(HEAD + says.len());
    plain.extend([u8::from(server), 0]);
    plain.extend(number.to_le_bytes());
    plain
}

/// Puts `says` behind the head, pressed when that makes it smaller.
fn press(plain: &mut Vec<u8>, says: &[u8]) {
    plain.extend((says.len() as u32).to_le_bytes());
    let pressed = lz4_flex::block::compress(says);
    let smaller = pressed.len() < says.len();
    plain[1] = smaller.into();
    plain.extend_from_slice(if smaller { &pressed } else { says });
}

fn unpress(plain: &[u8], most: usize) -> Result<Vec<u8>, Damaged> {
    let size = u32::from_le_bytes([plain[10], plain[11], plain[12], plain[13]]) as usize;
    if size > most {
        return Err(Damaged("a message is larger than it may be"));
    }
    let says = match plain[1] {
        0 => plain[HEAD..].to_vec(),
        _ => lz4_flex::block::decompress(&plain[HEAD..], size).map_err(|_| Damaged("a message does not unpress"))?,
    };
    if says.len() == size { Ok(says) } else { Err(Damaged("a message is not as long as it says")) }
}

/// Seals a part of the machine that is asked for by its number. It says which one it is.
#[must_use]
pub fn seal_piece(key: &Key, number: u64, holds: &[u8]) -> Vec<u8> {
    let mut plain = head(true, number, holds);
    plain[0] = 2;
    press(&mut plain, holds);
    key.seal(plain)
}

/// Opens the part `number`.
///
/// # Errors
///
/// When it is another one, or was sealed for another visit.
pub fn open_piece(key: &Key, number: u64, sealed: &[u8], most: usize) -> Result<Vec<u8>, Damaged> {
    let plain = key.open(sealed)?;
    if plain.len() < HEAD || plain[0] != 2 || plain[2..10] != number.to_le_bytes() {
        return Err(Damaged("it is another part of the machine than was asked for"));
    }
    unpress(&plain, most)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn both() -> (Channel, Channel) {
        let secret = Key::new([7; 32]);
        (Channel::new(&secret, [1; 16], [2; 16], true), Channel::new(&secret, [1; 16], [2; 16], false))
    }

    #[test]
    fn what_is_said_comes_as_it_was_and_in_turn() {
        let (mut server, mut tab) = both();
        let long: Vec<u8> = (0..100_000u32).map(|n| (n / 700) as u8).collect();
        let first = server.seal(&long);
        assert!(first.len() < 5000);
        assert_eq!(tab.open(&first, long.len()).unwrap(), long);
        assert_eq!(tab.open(&server.seal(b"x"), 10).unwrap(), b"x");
        assert_eq!(server.open(&tab.seal(b""), 10).unwrap(), b"");
    }

    #[test]
    fn nothing_is_opened_twice_or_out_of_turn_or_by_the_end_that_said_it() {
        let (mut server, mut tab) = both();
        let (one, two) = (server.seal(b"one"), server.seal(b"two"));
        assert!(tab.open(&two, 10).is_err(), "one was left out");
        assert_eq!(tab.open(&one, 10).unwrap(), b"one");
        assert!(tab.open(&one, 10).is_err(), "it came twice");
        assert!(server.open(&one, 10).is_err(), "it came back");
        assert!(tab.open(&two, 2).is_err(), "larger than it may be");
        assert_eq!(tab.open(&two, 10).unwrap(), b"two");
    }

    #[test]
    fn another_visit_with_the_same_link_is_another_line() {
        let (mut server, _) = both();
        let mut later = Channel::new(&Key::new([7; 32]), [1; 16], [3; 16], false);
        assert!(later.open(&server.seal(b"x"), 10).is_err());
    }

    #[test]
    fn a_part_is_the_one_that_was_asked_for() {
        let key = Key::new([9; 32]);
        let sealed = seal_piece(&key, 5, &[0; 65536]);
        assert!(sealed.len() < 500);
        assert_eq!(open_piece(&key, 5, &sealed, 65536).unwrap(), [0; 65536]);
        assert!(open_piece(&key, 6, &sealed, 65536).is_err());
        assert!(open_piece(&Key::new([8; 32]), 5, &sealed, 65536).is_err());
    }
}
