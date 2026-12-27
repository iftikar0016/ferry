//! What a machine that is away has written to its disks, on this server's own disk before anybody hears of it.
//!
//! virtax keeps what a machine has flushed also when the power goes. So a visit has to as well: an answer that went out may say
//! that something is safe. Each round's writes to disks go here first, and are on the disk before they are laid into the copy
//! and before the round's answers go out. After a power cut the copy may hold some of a round and not the rest. Laid once more
//! from here, round after round, it is what the disks were at the end of the last round that is whole here.
//!
//! There are two files, which take turns. The older one is free again once all it says is on the disk in the copy itself.

use std::fs::File;
use std::os::unix::fs::FileExt as _;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex, PoisonError};

use anyhow::{Context as _, Result, ensure};
use sha1::{Digest as _, Sha1};

/// About how much a file takes before it is the other one's turn.
const TURN: u64 = 64 << 20;
/// Number, size and hash.
const HEAD: usize = 8 + 8 + 20;

fn path(folder: &Path, file: usize) -> PathBuf {
    folder.join(format!("log{file}"))
}

struct Turns {
    /// The next round's number here, which goes on over both files.
    next: u64,
    now: usize,
    at: u64,
}

pub struct Log {
    files: [File; 2],
    turns: Mutex<Turns>,
    /// Everything the file that is not written now says is on the disk in the copy.
    free: Arc<AtomicBool>,
}

impl Log {
    /// Begins a log in `folder`. Its files are written full of zeros, so that a round needs no new room on the disk, and is on
    /// it sooner.
    pub fn begins(folder: &Path) -> Result<Self> {
        let file = |number| -> Result<File> {
            let file = File::options().read(true).write(true).create(true).truncate(true).open(path(folder, number))?;
            let zeros = vec![0; 1 << 20];
            (0..TURN).step_by(zeros.len()).try_for_each(|at| file.write_all_at(&zeros, at))?;
            file.sync_all()?;
            Ok(file)
        };
        let files = [file(0)?, file(1)?];
        File::open(folder)?.sync_all()?;
        Ok(Self { files, turns: Mutex::new(Turns { next: 1, now: 0, at: 0 }), free: Arc::new(AtomicBool::new(true)) })
    }

    /// Writes this down for good. `copy` are the files it is laid into, right after this returns.
    pub fn keeps(&self, says: &[u8], copy: impl FnOnce() -> Result<Vec<File>>) -> Result<()> {
        let mut turns = self.turns.lock().unwrap_or_else(PoisonError::into_inner);
        if turns.at > TURN && self.free.swap(false, Ordering::AcqRel) {
            // All that the full file says is laid already. It is free again when that is on the disk as well.
            (turns.now, turns.at) = (1 - turns.now, 0);
            let (copy, free) = (copy()?, Arc::clone(&self.free));
            std::thread::spawn(move || {
                // One that cannot be written keeps the file from being used again, and the log grows.
                if copy.iter().all(|file| file.sync_data().is_ok()) {
                    free.store(true, Ordering::Release);
                }
            });
        }
        let mut one = Vec::with_capacity(HEAD + says.len());
        one.extend(turns.next.to_le_bytes());
        one.extend((says.len() as u64).to_le_bytes());
        one.extend(hash(turns.next, says));
        one.extend(says);
        let file = &self.files[turns.now];
        file.write_all_at(&one, turns.at)?;
        file.sync_data()?;
        turns.at += one.len() as u64;
        turns.next += 1;
        Ok(())
    }

    /// Hands on all that is whole in the log in `folder`, in its order, and answers how much that was.
    pub fn read(folder: &Path, mut take: impl FnMut(&[u8]) -> Result<()>) -> Result<u64> {
        let mut files = Vec::new();
        for number in 0..2 {
            let mut reads = Reads { file: File::open(path(folder, number)).context("the visit's log is gone")?, at: 0 };
            if let Some(first) = reads.next()? {
                files.push((first, reads));
            }
        }
        files.sort_by_key(|((number, _), _)| *number);
        let (mut last, mut count) = (None, 0);
        for (first, mut reads) in files {
            let mut one = Some(first);
            while let Some((number, says)) = one {
                // Behind the newest round of a file stands what is left of older ones.
                if last.is_some_and(|last| number != last + 1) {
                    break;
                }
                take(&says)?;
                (last, count) = (Some(number), count + 1);
                one = reads.next()?;
            }
        }
        Ok(count)
    }
}

fn hash(number: u64, says: &[u8]) -> [u8; 20] {
    Sha1::new().chain_update(number.to_le_bytes()).chain_update(says).finalize().into()
}

struct Reads {
    file: File,
    at: u64,
}

impl Reads {
    /// The next round, if it is whole.
    fn next(&mut self) -> Result<Option<(u64, Vec<u8>)>> {
        let (mut head, size) = ([0; HEAD], self.file.metadata()?.len());
        if self.at + HEAD as u64 > size {
            return Ok(None);
        }
        self.file.read_exact_at(&mut head, self.at)?;
        let number = u64::from_le_bytes(head[..8].try_into()?);
        let long = u64::from_le_bytes(head[8..16].try_into()?);
        if number == 0 || long > size - self.at - HEAD as u64 {
            return Ok(None);
        }
        let mut says = vec![0; usize::try_from(long)?];
        self.file.read_exact_at(&mut says, self.at + HEAD as u64)?;
        self.at += HEAD as u64 + long;
        Ok((hash(number, &says) == head[16..]).then_some((number, says)))
    }
}

/// What a round writes to disks: which disk, which block, and all of it.
pub fn blocks(says: &[u8], size: usize, mut take: impl FnMut(usize, u64, &[u8]) -> Result<()>) -> Result<()> {
    ensure!(says.len() % (8 + size) == 0, "the visit's log is damaged");
    for one in says.chunks(8 + size) {
        let word = |at: usize| u32::from_le_bytes([one[at], one[at + 1], one[at + 2], one[at + 3]]);
        take(word(0) as usize, word(4).into(), &one[8..])?;
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn all(folder: &Path) -> Vec<Vec<u8>> {
        let mut found = Vec::new();
        Log::read(folder, |says| Ok(found.push(says.to_vec()))).unwrap();
        found
    }

    #[test]
    fn what_is_whole_comes_again_in_its_order_and_nothing_after_a_cut() {
        let folder = tempfile::tempdir().unwrap();
        let log = Log::begins(folder.path()).unwrap();
        assert!(all(folder.path()).is_empty());
        for says in [&b"one"[..], b"", b"three"] {
            log.keeps(says, || Ok(Vec::new())).unwrap();
        }
        assert_eq!(all(folder.path()), [&b"one"[..], b"", b"three"]);
        // The power went while the second was written: its head is there, and not all of the rest.
        log.files[0].write_all_at(&[1], (HEAD + 3 + 16) as u64).unwrap();
        assert_eq!(all(folder.path()), [b"one"]);
    }

    #[test]
    fn the_files_take_turns_and_what_is_left_of_older_rounds_does_not_count() {
        let folder = tempfile::tempdir().unwrap();
        let log = Log::begins(folder.path()).unwrap();
        let large = |number: u8| vec![number; 40 << 20];
        let mut kept = 0;
        for number in 1..=9 {
            while !log.free.load(Ordering::Acquire) {
                std::thread::yield_now();
            }
            log.keeps(&large(number), || Ok(Vec::new())).unwrap();
            let found: Vec<u8> = all(folder.path()).iter().map(|says| says[0]).collect();
            // Always the newest ones, without a gap, and never fewer than have not been laid for good.
            assert_eq!(found, (number + 1 - found.len() as u8..=number).collect::<Vec<_>>());
            assert!(found.len() >= usize::from(number.min(2)));
            kept = kept.max(found.len());
        }
        assert!(kept <= 4);
        // While the copy is not on the disk, the file that says so is not used again.
        log.free.store(false, Ordering::Release);
        let before = all(folder.path()).len();
        log.keeps(&large(10), || panic!("it is not its turn")).unwrap();
        log.keeps(&large(11), || panic!("it is not its turn")).unwrap();
        assert_eq!(all(folder.path()).len(), before + 2);
    }
}
