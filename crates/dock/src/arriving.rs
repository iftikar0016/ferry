//! Memory that is still arriving, shown as a file.
//!
//! virtax's kernel module can lay a machine's memory over any file and reads a page of it when the machine first touches
//! it. The file here is one of FUSE's: a page that has arrived is answered at once, from the worker's own region where
//! ferry lays everything; one that has not is fetched before the rest, and answered when it is there. Zeros are never
//! given out for a page that is missing.

use std::collections::VecDeque;
use std::ffi::CString;
use std::fs::{File, OpenOptions};
use std::io::{Read as _, Write as _};
use std::os::fd::AsRawFd as _;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Condvar, Mutex, MutexGuard, PoisonError};

use anyhow::{Context as _, Result, ensure};
use ferry_bill::PIECE;

use crate::memory::{Memory, PAGE};

const PAGES: u64 = (PIECE / PAGE) as u64;
/// The one file's name and number.
const NAME: &[u8] = b"memory";
const ROOT: u64 = 1;
const FILE: u64 = 2;

// What the kernel asks (`linux/fuse.h`).
const LOOKUP: u32 = 1;
const FORGET: u32 = 2;
const GETATTR: u32 = 3;
const OPEN: u32 = 14;
const READ: u32 = 15;
const RELEASE: u32 = 18;
const FLUSH: u32 = 25;
const INIT: u32 = 26;
const INTERRUPT: u32 = 36;
const BATCH_FORGET: u32 = 42;
const LSEEK: u32 = 46;

/// A read that waits for its pages.
struct Waiting {
    unique: u64,
    from: u64,
    size: usize,
}

#[derive(Default)]
struct State {
    /// Which pages are there, one bit for each.
    here: Vec<u64>,
    missing: u64,
    waiting: Vec<Waiting>,
    /// Pieces that something waits for, to be fetched before the rest.
    wanted: VecDeque<u32>,
    /// Nothing more comes: what waits is told so.
    given_up: bool,
}

/// The memory, how much of it is here, and who waits for the rest.
pub struct Arriving {
    memory: Memory,
    /// Pieces that hold something, in order. All others are zeros.
    named: Vec<u32>,
    state: Mutex<State>,
    wants: Condvar,
    kernel: Mutex<Option<File>>,
}

fn lock<T>(mutex: &Mutex<T>) -> MutexGuard<'_, T> {
    mutex.lock().unwrap_or_else(PoisonError::into_inner)
}

impl Arriving {
    /// `memory` with nothing of it here yet but its zeros: `named` are the pieces that hold something, in order.
    #[must_use]
    pub fn new(memory: Memory, named: Vec<u32>) -> Arc<Self> {
        let pages = memory.size() / PAGE as u64;
        let mut here = vec![u64::MAX; usize::try_from(pages.div_ceil(64)).unwrap_or(0)];
        let mut missing = 0;
        for piece in &named {
            let first = u64::from(*piece) * PAGES;
            for page in first..(first + PAGES).min(pages) {
                here[(page / 64) as usize] &= !(1 << (page % 64));
                missing += 1;
            }
        }
        let state = State { here, missing, ..State::default() };
        Arc::new(Self {
            memory,
            named,
            state: Mutex::new(state),
            wants: Condvar::new(),
            kernel: Mutex::default(),
        })
    }

    #[must_use]
    pub fn memory(&self) -> &Memory {
        &self.memory
    }

    /// Lays whole pages where they belong, and answers whoever waits for them.
    ///
    /// # Errors
    ///
    /// When the module refuses.
    pub fn lay(&self, from: u64, pages: &[u8]) -> Result<()> {
        self.memory.lay(from, pages)?;
        let ready = {
            let mut state = lock(&self.state);
            ensure!(!state.given_up, "nobody waits for this any more");
            let first = from / PAGE as u64;
            for page in first..first + (pages.len() / PAGE) as u64 {
                let (word, bit) = ((page / 64) as usize, 1 << (page % 64));
                if state.here[word] & bit == 0 {
                    state.here[word] |= bit;
                    state.missing -= 1;
                }
            }
            let state = &mut *state;
            let (ready, waiting) = std::mem::take(&mut state.waiting)
                .into_iter()
                .partition(|read| lacks(&state.here, read).is_none());
            state.waiting = waiting;
            ready
        };
        ready.iter().try_for_each(|read| self.give(read))
    }

    /// Whether all of it is here.
    #[must_use]
    pub fn is_whole(&self) -> bool {
        lock(&self.state).missing == 0
    }

    /// The next piece something waits for; none once all is here or given up.
    #[must_use]
    pub fn wanted(&self) -> Option<u32> {
        let mut state = lock(&self.state);
        loop {
            if state.given_up || state.missing == 0 {
                return None;
            }
            if let Some(piece) = state.wanted.pop_front() {
                return Some(piece);
            }
            state = self
                .wants
                .wait_timeout(state, std::time::Duration::from_millis(200))
                .map_or_else(|poisoned| poisoned.into_inner().0, |woken| woken.0);
        }
    }

    /// Lets what the machine waits for go first, for a while.
    pub fn let_pass(&self) {
        for _ in 0..100 {
            {
                let state = lock(&self.state);
                if state.waiting.is_empty() || state.given_up {
                    return;
                }
            }
            std::thread::sleep(std::time::Duration::from_millis(5));
        }
    }

    /// Nothing more comes. Everything that waits gets an error, never zeros. The machine must be ended before.
    pub fn give_up(&self) {
        let waiting = {
            let mut state = lock(&self.state);
            state.given_up = true;
            std::mem::take(&mut state.waiting)
        };
        self.wants.notify_all();
        for read in waiting {
            let _ = self.answer(read.unique, -libc::EIO, &[]);
        }
    }

    fn give(&self, read: &Waiting) -> Result<()> {
        let mut bytes = vec![0; read.size];
        match self.memory.read(read.from, &mut bytes) {
            Ok(()) => self.answer(read.unique, 0, &bytes),
            Err(_) => self.answer(read.unique, -libc::EIO, &[]),
        }
    }

    fn answer(&self, unique: u64, error: i32, bytes: &[u8]) -> Result<()> {
        let mut answer = Vec::with_capacity(16 + bytes.len());
        answer.extend_from_slice(&u32::try_from(16 + bytes.len())?.to_le_bytes());
        answer.extend_from_slice(&error.to_le_bytes());
        answer.extend_from_slice(&unique.to_le_bytes());
        answer.extend_from_slice(bytes);
        let kernel = lock(&self.kernel).as_ref().map(File::try_clone).transpose()?;
        match kernel.context("the file is not shown")?.write_all(&answer) {
            // Whoever asked is gone.
            Err(error) if error.raw_os_error() == Some(libc::ENOENT) => Ok(()),
            other => other.context("the kernel does not take an answer"),
        }
    }

    fn read(&self, read: Waiting) -> Result<()> {
        {
            let mut state = lock(&self.state);
            if let Some(piece) = lacks(&state.here, &read) {
                if state.given_up {
                    drop(state);
                    return self.answer(read.unique, -libc::EIO, &[]);
                }
                if !state.wanted.contains(&piece) {
                    state.wanted.push_back(piece);
                }
                state.waiting.push(read);
                drop(state);
                self.wants.notify_one();
                return Ok(());
            }
        }
        self.give(&read)
    }

    /// Where the next piece that holds something begins, or the next that holds nothing.
    fn seek(&self, from: u64, holds: bool) -> Option<u64> {
        let size = self.memory.size();
        if from >= size {
            return None;
        }
        let piece = u32::try_from(from / PIECE as u64).ok()?;
        let at = self.named.partition_point(|named| *named < piece);
        if holds {
            let next = *self.named.get(at)?;
            return Some(from.max(u64::from(next) * PIECE as u64));
        }
        let mut next = piece;
        for named in &self.named[at..] {
            if *named != next {
                break;
            }
            next += 1;
        }
        Some(if next == piece { from } else { (u64::from(next) * PIECE as u64).min(size) })
    }

    fn attributes(&self, number: u64) -> Vec<u8> {
        let (size, mode, links) = match number {
            ROOT => (0, libc::S_IFDIR | 0o500, 2u32),
            _ => (self.memory.size(), libc::S_IFREG | 0o400, 1),
        };
        let mut told = Vec::with_capacity(88);
        for long in [number, size, size / 512, 0, 0, 0] {
            told.extend_from_slice(&u64::to_le_bytes(long));
        }
        for short in [0, 0, 0, mode, links, 0, 0, 0, PAGE as u32, 0] {
            told.extend_from_slice(&u32::to_le_bytes(short));
        }
        told
    }

    /// Answers what the kernel asks until the file is not shown any more.
    fn serve(&self, mut kernel: File) {
        let mut asked = vec![0; 1 << 20];
        loop {
            let size = match kernel.read(&mut asked) {
                Ok(size) if size >= 40 => size,
                Err(error) if matches!(error.raw_os_error(), Some(libc::EINTR | libc::ENOENT | libc::EAGAIN)) => continue,
                _ => return,
            };
            if self.one(&asked[..size]).is_err() {
                return;
            }
        }
    }

    fn one(&self, asked: &[u8]) -> Result<()> {
        let short = |at: usize| asked.get(at..at + 4).map_or(0, |bytes| u32::from_le_bytes([bytes[0], bytes[1], bytes[2], bytes[3]]));
        let long = |at: usize| u64::from(short(at)) | u64::from(short(at + 4)) << 32;
        let (what, unique, number) = (short(4), long(8), long(16));
        const LASTS: u64 = 3600;
        match what {
            INIT => {
                let mut told = Vec::new();
                for value in [7, 31, 0, 0] {
                    told.extend_from_slice(&u32::to_le_bytes(value));
                }
                told.extend_from_slice(&64u16.to_le_bytes());
                told.extend_from_slice(&48u16.to_le_bytes());
                told.extend_from_slice(&(PAGE as u32).to_le_bytes());
                told.extend_from_slice(&1u32.to_le_bytes());
                told.resize(64, 0);
                self.answer(unique, 0, &told)
            }
            LOOKUP if number == ROOT && asked[40..].split(|byte| *byte == 0).next() == Some(NAME) => {
                let mut told = Vec::new();
                for value in [FILE, 0, LASTS, LASTS, 0] {
                    told.extend_from_slice(&u64::to_le_bytes(value));
                }
                told.extend_from_slice(&self.attributes(FILE));
                self.answer(unique, 0, &told)
            }
            LOOKUP => self.answer(unique, -libc::ENOENT, &[]),
            GETATTR => {
                let mut told = LASTS.to_le_bytes().to_vec();
                told.extend_from_slice(&[0; 8]);
                told.extend_from_slice(&self.attributes(number));
                self.answer(unique, 0, &told)
            }
            // Read past the page cache, since the module keeps what it read itself, and closed without asking.
            OPEN => self.answer(unique, 0, &[0, 0, 0, 0, 0, 0, 0, 0, 1 | 1 << 5, 0, 0, 0, 0, 0, 0, 0]),
            READ => {
                let (from, size) = (long(48), short(56) as usize);
                let left = self.memory.size().saturating_sub(from);
                let size = size.min(usize::try_from(left)?);
                if !from.is_multiple_of(PAGE as u64) || !size.is_multiple_of(PAGE) {
                    return self.answer(unique, -libc::EINVAL, &[]);
                }
                self.read(Waiting { unique, from, size })
            }
            LSEEK => match self.seek(long(48), short(56) == 3) {
                Some(at) => self.answer(unique, 0, &at.to_le_bytes()),
                None => self.answer(unique, -libc::ENXIO, &[]),
            },
            RELEASE | FLUSH => self.answer(unique, 0, &[]),
            FORGET | BATCH_FORGET | INTERRUPT => Ok(()),
            _ => self.answer(unique, -libc::ENOSYS, &[]),
        }
    }
}

/// The first piece of what `read` wants that is not here.
fn lacks(here: &[u64], read: &Waiting) -> Option<u32> {
    let first = read.from / PAGE as u64;
    (first..first + (read.size / PAGE) as u64)
        .find(|page| here.get((page / 64) as usize).is_none_or(|word| word & (1 << (page % 64)) == 0))
        .and_then(|page| u32::try_from(page / PAGES).ok())
}

/// The file, for as long as this lives.
pub struct Shown {
    folder: PathBuf,
    arriving: Arc<Arriving>,
}

impl Shown {
    /// Shows `arriving` as a file in `folder`, which is made for it.
    ///
    /// # Errors
    ///
    /// When the kernel has no FUSE, or refuses it.
    pub fn new(arriving: &Arc<Arriving>, folder: &Path) -> Result<Self> {
        mend();
        let kernel = OpenOptions::new()
            .read(true)
            .write(true)
            .open("/dev/fuse")
            .context("this server's kernel has no FUSE, and a machine starts early only with it")?;
        std::fs::create_dir_all(folder)?;
        let at = CString::new(folder.as_os_str().as_encoded_bytes())?;
        let how = CString::new(format!("fd={},rootmode=40000,user_id=0,group_id=0", kernel.as_raw_fd()))?;
        // SAFETY: all of them are strings that end in a zero and outlive the call.
        let mounted = unsafe {
            let flags = libc::MS_NOSUID | libc::MS_NODEV | libc::MS_NOEXEC;
            libc::mount(c"ferry".as_ptr(), at.as_ptr(), c"fuse".as_ptr(), flags, how.as_ptr().cast())
        };
        ensure!(mounted == 0, "the kernel does not show a file of ferry's: {}", std::io::Error::last_os_error());
        *lock(&arriving.kernel) = Some(kernel.try_clone()?);
        for _ in 0..2 {
            let (arriving, kernel) = (Arc::clone(arriving), kernel.try_clone()?);
            std::thread::spawn(move || arriving.serve(kernel));
        }
        Ok(Self { folder: folder.to_owned(), arriving: Arc::clone(arriving) })
    }

    #[must_use]
    pub fn file(&self) -> PathBuf {
        self.folder.join("memory")
    }
}

/// Takes away what a ferry that was killed left in `/run`.
fn mend() {
    let left = std::fs::read_dir("/run").into_iter().flatten().flatten().filter(|entry| {
        let name = entry.file_name();
        let of = name.to_str().and_then(|name| name.strip_prefix("ferry-")).and_then(|pid| pid.parse::<u32>().ok());
        of.is_some_and(|pid| !Path::new(&format!("/proc/{pid}")).exists())
    });
    for entry in left {
        if let Ok(at) = CString::new(entry.path().as_os_str().as_encoded_bytes()) {
            // SAFETY: a string that ends in a zero and outlives the call.
            unsafe { libc::umount2(at.as_ptr(), libc::MNT_DETACH) };
        }
        let _ = std::fs::remove_dir(entry.path());
    }
}

impl Drop for Shown {
    fn drop(&mut self) {
        self.arriving.give_up();
        if let Ok(at) = CString::new(self.folder.as_os_str().as_encoded_bytes()) {
            // SAFETY: a string that ends in a zero and outlives the call.
            // By force: whatever still waits for an answer gets an error.
            unsafe {
                libc::umount2(at.as_ptr(), libc::MNT_FORCE);
                libc::umount2(at.as_ptr(), libc::MNT_DETACH);
            }
        }
        *lock(&self.arriving.kernel) = None;
        let _ = std::fs::remove_dir(&self.folder);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::os::unix::net::UnixStream;

    /// Two pieces of memory, of which the second holds something that has not arrived, and the kernel's end of the line.
    fn arriving() -> (Arc<Arriving>, UnixStream) {
        let (ours, kernel) = UnixStream::pair().unwrap();
        kernel.set_nonblocking(true).unwrap();
        let arriving = Arriving::new(Memory::of_nothing(2 * PIECE as u64), vec![1]);
        *lock(&arriving.kernel) = Some(File::from(std::os::fd::OwnedFd::from(ours)));
        (arriving, kernel)
    }

    /// The error in the one answer the kernel got, and how many bytes came with it.
    fn told(mut kernel: &UnixStream) -> Option<(i32, usize)> {
        let mut answer = vec![0; 1 << 20];
        let size = kernel.read(&mut answer).ok()?;
        Some((i32::from_le_bytes(answer[4..8].try_into().unwrap()), size - 16))
    }

    #[test]
    fn a_page_that_is_missing_is_waited_for_and_asked_for_first() {
        let (arriving, kernel) = arriving();
        arriving.read(Waiting { unique: 7, from: PIECE as u64, size: PAGE }).unwrap();
        assert_eq!(told(&kernel), None, "it was answered before it was there");
        assert_eq!(arriving.wanted(), Some(1));
    }

    #[test]
    fn who_waits_for_what_never_comes_gets_an_error_and_no_bytes() {
        let (arriving, kernel) = arriving();
        arriving.read(Waiting { unique: 7, from: PIECE as u64, size: PAGE }).unwrap();
        arriving.give_up();
        assert_eq!(told(&kernel), Some((-libc::EIO, 0)));
        arriving.read(Waiting { unique: 8, from: PIECE as u64, size: PAGE }).unwrap();
        assert_eq!(told(&kernel), Some((-libc::EIO, 0)), "nor does who asks later");
    }

    #[test]
    fn memory_is_whole_when_its_last_page_is_there_and_not_before() {
        let (arriving, _kernel) = arriving();
        assert!(!arriving.is_whole());
        arriving.lay(PIECE as u64, &vec![0; PIECE - PAGE]).unwrap();
        assert!(!arriving.is_whole());
        arriving.lay((2 * PIECE - PAGE) as u64, &[0; PAGE]).unwrap();
        assert!(arriving.is_whole());
    }
}
