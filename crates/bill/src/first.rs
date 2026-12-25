//! What a machine needs first: single pages of its parts, all in one small file.
//!
//! A machine that goes on touches only a little of what it holds, scattered over all of it. Fetched piece by piece, that
//! little takes hundreds of requests, one after another, and sixteen times too much each time. So these pages are kept
//! once more, side by side: as bytes, their number, then for each its part and its place there, then what they hold.

use crate::seal::{Damaged, Key, unpress};

/// The pages this file is made of.
pub const PAGE: usize = 4096;
/// A file of more pages than this is refused, so that a damaged number never asks for all memory there is.
const MOST: usize = 1 << 16;

/// Page `at` of the part `part`, by its position in the bill.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct PageAt {
    /// The part.
    pub part: u32,
    /// Which of its pages, counted from 0.
    pub at: u32,
}

/// The pages and what they hold, as they are sealed.
#[must_use]
pub fn first_to_bytes(pages: &[(PageAt, &[u8])]) -> Vec<u8> {
    let mut bytes = Vec::with_capacity(4 + pages.len() * (8 + PAGE));
    bytes.extend_from_slice(&u32::try_from(pages.len()).unwrap_or(u32::MAX).to_le_bytes());
    for (page, _) in pages {
        bytes.extend_from_slice(&page.part.to_le_bytes());
        bytes.extend_from_slice(&page.at.to_le_bytes());
    }
    for (_, holds) in pages {
        bytes.extend_from_slice(holds);
        bytes.resize(bytes.len() + PAGE - holds.len().min(PAGE), 0);
    }
    bytes
}

/// Opens such a file, and makes sure it is the one the bill names, and as long as it says.
///
/// # Errors
///
/// When it is another one, or damaged.
pub fn open_first(key: &Key, name: &str, sealed: &[u8]) -> Result<Vec<u8>, Damaged> {
    let bytes = unpress(&key.open(sealed)?, 4 + MOST * (8 + PAGE))?;
    if format!("{:?}", key.name(&bytes)) != name {
        return Err(Damaged("it is not the start the bill names"));
    }
    let count = bytes.first_chunk::<4>().map(|count| u32::from_le_bytes(*count) as usize);
    match count {
        Some(count) if bytes.len() == 4 + count * (8 + PAGE) => Ok(bytes),
        _ => Err(Damaged("it is shorter or longer than it says")),
    }
}

#[cfg(all(test, feature = "press"))]
mod tests {
    use super::*;
    use crate::press;

    #[test]
    fn a_start_opens_with_its_key_and_name_alone() {
        let key = Key::new([1; 32]);
        let (one, two) = (vec![7; PAGE], vec![8; 100]);
        let bytes = first_to_bytes(&[(PageAt { part: 2, at: 9 }, &one), (PageAt { part: 3, at: 0 }, &two)]);
        let name = format!("{:?}", key.name(&bytes));
        let sealed = key.seal(press(&bytes));
        let opened = open_first(&key, &name, &sealed).unwrap();
        assert_eq!(opened, bytes);
        assert_eq!(opened.len(), 4 + 2 * (8 + PAGE));
        assert_eq!(opened[4 + 16 + PAGE + 99], 8);
        assert_eq!(opened[4 + 16 + PAGE + 100], 0);
        assert!(open_first(&key, "00", &sealed).is_err());
        assert!(open_first(&Key::new([2; 32]), &name, &sealed).is_err());
    }
}
