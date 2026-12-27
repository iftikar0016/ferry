//! The page's way to a carried machine: the same code that a worker reads bills and pieces with, for a browser.
//!
//! JavaScript hands bytes over through a buffer it asks for with [`room`], and finds answers at the address a call
//! returns; how long an answer is it asks with [`answered`]. One page has one machine, so there is one of everything.

use std::cell::RefCell;

use ferry_bill::channel::{Channel, FRESH, open_piece};
use ferry_bill::{Bill, Damaged, First, Front, Key, PIECE, Place, open_first};
use serde::Serialize;

#[derive(Default)]
struct Page {
    /// What JavaScript hands over.
    room: Vec<u8>,
    /// What it is answered.
    answer: Vec<u8>,
    key: Option<Key>,
    front: Option<Front>,
    first: Vec<First>,
    bill: Option<Bill>,
    /// The line of a visit, to the server the machine is from.
    line: Option<Channel>,
}

thread_local! {
    static PAGE: RefCell<Page> = RefCell::default();
}

/// What the page is told once the front of the bill is open.
#[derive(Serialize)]
struct Opened<'a> {
    /// Where in the bill the rest begins.
    size: usize,
    #[serde(flatten)]
    front: &'a Front,
}

impl Page {
    fn answers(&mut self, bytes: Vec<u8>) -> *const u8 {
        self.answer = bytes;
        self.answer.as_ptr()
    }

    fn fails(&mut self, why: &str) -> *const u8 {
        self.answer = why.as_bytes().to_vec();
        std::ptr::null()
    }

    fn unlock(&mut self, key: usize) -> *const u8 {
        let Some(key) = self
            .room
            .get(..key)
            .and_then(|key| std::str::from_utf8(key).ok())
            .and_then(Key::read)
        else {
            return self.fails("the key at the end of the link is not whole: was all of it copied?");
        };
        match Front::open(&key, &self.room[key.written().len()..]) {
            Ok(Some((front, size))) => {
                let said = serde_json::to_vec(&Opened { size, front: &front }).unwrap_or_default();
                (self.key, self.front) = (Some(key), Some(front));
                self.answers(said)
            }
            Ok(None) => self.answers(Vec::new()),
            Err(error) => self.fails(&error.to_string()),
        }
    }

    fn rest(&mut self) -> *const u8 {
        let (Some(key), Some(front)) = (&self.key, self.front.take()) else {
            return self.fails("the front of the bill is not open");
        };
        self.first = front.head.first.clone();
        match front.with(key, &self.room) {
            Ok(bill) => {
                self.bill = Some(bill);
                self.answers(vec![1])
            }
            Err(error) => self.fails(&error.to_string()),
        }
    }

    fn row(&self, part: usize, at: u32) -> Option<&ferry_bill::Row> {
        let rows = &self.bill.as_ref()?.parts.get(part)?.rows;
        rows.binary_search_by_key(&at, |row| row.at).ok().map(|found| &rows[found])
    }
}

/// Room for `size` bytes, which the next call reads.
#[unsafe(no_mangle)]
pub extern "C" fn room(size: usize) -> *mut u8 {
    PAGE.with_borrow_mut(|page| {
        page.room.clear();
        page.room.resize(size, 0);
        page.room.as_mut_ptr()
    })
}

/// How long the last answer is. After a call that returned null it is the reason, in words.
#[unsafe(no_mangle)]
pub extern "C" fn answered() -> usize {
    PAGE.with_borrow(|page| page.answer.len())
}

/// Where the last answer is.
#[unsafe(no_mangle)]
pub extern "C" fn answer() -> *const u8 {
    PAGE.with_borrow(|page| page.answer.as_ptr())
}

/// Opens the front of the bill whose first bytes are in the room, behind the link's key, which is `key` bytes long.
/// Answers what it says as JSON, or nothing when more of it has to come.
#[unsafe(no_mangle)]
pub extern "C" fn unlock(key: usize) -> *const u8 {
    PAGE.with_borrow_mut(|page| page.unlock(key))
}

/// Opens the rest of the bill, which is in the room.
#[unsafe(no_mangle)]
pub extern "C" fn rest() -> *const u8 {
    PAGE.with_borrow_mut(Page::rest)
}

/// Every piece of a part that is not zeros: for each, four numbers of 32 bits: which piece it is, its pack, where in the
/// pack it begins, and how long it is there.
#[unsafe(no_mangle)]
pub extern "C" fn pieces(part: usize) -> *const u8 {
    PAGE.with_borrow_mut(|page| {
        let Some(part) = page.bill.as_ref().and_then(|bill| bill.parts.get(part)) else {
            return page.fails("there is no such part");
        };
        let bytes = part
            .rows
            .iter()
            .flat_map(|row| {
                let Place { pack, from, len } = row.place;
                [row.at, pack, from, len]
            })
            .flat_map(u32::to_le_bytes)
            .collect();
        page.answers(bytes)
    })
}

/// Opens the sealed piece in the room, which has to be the one at `at` in `part`. Answers what it holds, or null when
/// it is damaged or another.
#[unsafe(no_mangle)]
pub extern "C" fn piece(part: usize, at: u32) -> *const u8 {
    PAGE.with_borrow_mut(|page| {
        let (Some(key), Some(row)) = (&page.key, page.row(part, at)) else {
            return page.fails("there is no such piece");
        };
        match key.piece(row.name, &page.room) {
            Ok(plain) => page.answers(plain),
            Err(error) => page.fails(&error.to_string()),
        }
    })
}

/// Opens the file in the room, which has to be number `which` of those with the pages the machine needs first. Answers
/// how many there are, then for each its part and which page of it, all as numbers of 32 bits, then what each holds.
#[unsafe(no_mangle)]
pub extern "C" fn first(which: usize) -> *const u8 {
    PAGE.with_borrow_mut(|page| {
        let named = page.front.as_ref().map_or(&page.first, |front| &front.head.first).get(which);
        let (Some(key), Some(first)) = (&page.key, named) else {
            return page.fails("the bill names no such file");
        };
        match open_first(key, &first.name, &page.room) {
            Ok(bytes) => page.answers(bytes),
            Err(error) => page.fails(&error.to_string()),
        }
    })
}

/// The largest message on a visit's line: a round in which much was written.
const MOST: usize = 256 << 20;

impl Page {
    fn line(&mut self, key: usize) -> *const u8 {
        let secret = self.room.get(..key).and_then(|key| std::str::from_utf8(key).ok()).and_then(Key::read);
        let fresh = |at: usize| self.room.get(at..at + FRESH).and_then(|bytes| <[u8; FRESH]>::try_from(bytes).ok());
        let (Some(secret), Some(server), Some(tab)) = (secret, fresh(key), fresh(key + FRESH)) else {
            return self.fails("the key at the end of the link is not whole: was all of it copied?");
        };
        self.line = Some(Channel::new(&secret, server, tab, false));
        self.answers(vec![1])
    }

    fn with_line(&mut self, does: impl FnOnce(&mut Channel, &[u8]) -> Result<Vec<u8>, Damaged>) -> *const u8 {
        let done = match &mut self.line {
            Some(line) => does(line, &self.room).map_err(|error| error.to_string()),
            None => Err("there is no line".to_owned()),
        };
        match done {
            Ok(bytes) => self.answers(bytes),
            Err(why) => self.fails(&why),
        }
    }
}

/// Begins the line of a visit. In the room are the link's key, which is `key` bytes long, and the random bytes of the server
/// and of this tab.
#[unsafe(no_mangle)]
pub extern "C" fn line(key: usize) -> *const u8 {
    PAGE.with_borrow_mut(|page| page.line(key))
}

/// Seals what is in the room, to be sent next.
#[unsafe(no_mangle)]
pub extern "C" fn line_seal() -> *const u8 {
    PAGE.with_borrow_mut(|page| page.with_line(|line, says| Ok(line.seal(says))))
}

/// Opens what is in the room, which came next.
#[unsafe(no_mangle)]
pub extern "C" fn line_open() -> *const u8 {
    PAGE.with_borrow_mut(|page| page.with_line(|line, sealed| line.open(sealed, MOST)))
}

/// Opens the piece `at` of the machine's part `part`, which is in the room.
#[unsafe(no_mangle)]
pub extern "C" fn line_piece(part: u32, at: u32) -> *const u8 {
    let number = u64::from(part) << 32 | u64::from(at);
    PAGE.with_borrow_mut(|page| page.with_line(|line, sealed| open_piece(line.key(), number, sealed, PIECE)))
}

#[cfg(test)]
mod tests {
    use super::*;
    use ferry_bill::{Head, Machine, PackRef, PartKind, Row};

    fn hand(bytes: &[u8]) {
        let at = room(bytes.len());
        // SAFETY: `room` has just made this much room there.
        unsafe { std::slice::from_raw_parts_mut(at, bytes.len()) }.copy_from_slice(bytes);
    }

    fn answered_with(at: *const u8) -> Result<Vec<u8>, String> {
        let bytes = PAGE.with_borrow(|page| page.answer.clone());
        if at.is_null() { Err(String::from_utf8(bytes).unwrap()) } else { Ok(bytes) }
    }

    #[test]
    fn a_page_opens_a_bill_and_its_pieces_and_says_why_it_cannot() {
        let key = Key::new([9; 32]);
        let plain = b"a piece as it is".to_vec();
        let sealed = key.seal([&[0], &plain[..]].concat());
        let place = Place { pack: 0, from: 3, len: sealed.len() as u32 };
        let bill = Bill {
            head: Head {
                machine: Machine { name: "shop".into(), ..Machine::default() },
                packs: vec![PackRef { digest: "aa".into(), size: 100 }],
                ..Head::default()
            },
            parts: vec![ferry_bill::Part {
                kind: PartKind::Memory,
                name: String::new(),
                size: 1 << 20,
                rows: vec![Row { at: 5, name: key.name(&plain), place }],
            }],
        };
        let kept = bill.seal_with(&key, |plain| [&[0], plain].concat());

        hand(&[key.written().as_bytes(), &kept[..50]].concat());
        assert_eq!(answered_with(unlock(43)).unwrap(), b"");
        hand(&[key.written().as_bytes(), &kept].concat());
        let said = String::from_utf8(answered_with(unlock(43)).unwrap()).unwrap();
        assert!(said.contains("shop"));
        let size = 4 + u32::from_le_bytes(kept[..4].try_into().unwrap()) as usize;
        assert!(said.contains(&format!("\"size\":{size}")));
        hand(&kept[size..]);
        answered_with(rest()).unwrap();
        assert_eq!(answered_with(pieces(0)).unwrap().len(), 16);
        hand(&sealed);
        assert_eq!(answered_with(piece(0, 5)).unwrap(), plain);
        hand(&sealed);
        assert!(answered_with(piece(0, 6)).is_err());
        let mut changed = sealed;
        changed[30] ^= 1;
        hand(&changed);
        assert!(answered_with(piece(0, 5)).unwrap_err().contains("changed since"));

        hand(&[Key::new([8; 32]).written().as_bytes(), &kept].concat());
        assert!(answered_with(unlock(43)).unwrap_err().contains("another key"));
        hand(b"short");
        assert!(answered_with(unlock(43)).unwrap_err().contains("not whole"));
    }
}
