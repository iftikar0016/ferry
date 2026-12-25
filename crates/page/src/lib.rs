//! The page's way to a carried machine: the same code that a worker reads bills and pieces with, for a browser.
//!
//! JavaScript hands bytes over through a buffer it asks for with [`room`], and finds answers at the address a call
//! returns; how long an answer is it asks with [`answered`]. One page has one machine, so there is one of everything.

use std::cell::RefCell;

use ferry_bill::{Bill, Head, Key, PartKind, Place, open_first};
use serde::Serialize;

#[derive(Default)]
struct Page {
    /// What JavaScript hands over.
    room: Vec<u8>,
    /// What it is answered.
    answer: Vec<u8>,
    key: Option<Key>,
    bill: Option<Bill>,
}

thread_local! {
    static PAGE: RefCell<Page> = RefCell::default();
}

/// What the page is told of a machine once its bill is open.
#[derive(Serialize)]
struct Said<'a> {
    head: &'a Head,
    parts: Vec<Part<'a>>,
}

#[derive(Serialize)]
struct Part<'a> {
    kind: PartKind,
    name: &'a str,
    size: u64,
    pieces: usize,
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
        match Bill::open(&key, &self.room[key.written().len()..]) {
            Ok(bill) => {
                let said = Said {
                    head: &bill.head,
                    parts: bill
                        .parts
                        .iter()
                        .map(|part| Part {
                            kind: part.kind,
                            name: &part.name,
                            size: part.size,
                            pieces: part.rows.len(),
                        })
                        .collect(),
                };
                let said = serde_json::to_vec(&said).unwrap_or_default();
                (self.key, self.bill) = (Some(key), Some(bill));
                self.answers(said)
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

/// Opens the bill in the room, which begins with the link's key, `key` bytes long. Answers what it says, as JSON.
#[unsafe(no_mangle)]
pub extern "C" fn unlock(key: usize) -> *const u8 {
    PAGE.with_borrow_mut(|page| page.unlock(key))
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

/// Opens the file in the room, which has to be the one with the pages the machine needs first. Answers how many there
/// are, then for each its part and which page of it, all as numbers of 32 bits, then what each holds.
#[unsafe(no_mangle)]
pub extern "C" fn first() -> *const u8 {
    PAGE.with_borrow_mut(|page| {
        let first = page.bill.as_ref().and_then(|bill| bill.head.first.as_ref());
        let (Some(key), Some(first)) = (&page.key, first) else {
            return page.fails("the bill names no such file");
        };
        match open_first(key, &first.name, &page.room) {
            Ok(bytes) => page.answers(bytes),
            Err(error) => page.fails(&error.to_string()),
        }
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use ferry_bill::{Machine, PackRef, Row};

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
        let sealed_bill = key.seal([&[0], &bill.to_bytes()[..]].concat());

        hand(&[key.written().as_bytes(), &sealed_bill].concat());
        let said = answered_with(unlock(43)).unwrap();
        assert!(String::from_utf8(said).unwrap().contains("shop"));
        assert_eq!(answered_with(pieces(0)).unwrap().len(), 16);
        hand(&sealed);
        assert_eq!(answered_with(piece(0, 5)).unwrap(), plain);
        hand(&sealed);
        assert!(answered_with(piece(0, 6)).is_err());
        let mut changed = sealed;
        changed[30] ^= 1;
        hand(&changed);
        assert!(answered_with(piece(0, 5)).unwrap_err().contains("changed since"));

        hand(&[Key::new([8; 32]).written().as_bytes(), &sealed_bill].concat());
        assert!(answered_with(unlock(43)).unwrap_err().contains("another key"));
        hand(b"short");
        assert!(answered_with(unlock(43)).unwrap_err().contains("not whole"));
    }
}
