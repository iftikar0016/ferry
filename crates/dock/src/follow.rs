//! What a running machine writes to its disks, read along as it writes.
//!
//! Virtax's storage server keeps a disk in layers. What is written goes into the newest one, whose file is a log: each
//! batch of writes is added at its end with a number and checksums, and nothing in it is ever written over. The format is
//! virtax's own (`worker/storage/src/engine/format.rs`), given out under the MIT licence. Ferry only reads these files.
//! A capture ends the newest layer and begins another, which is called after the disk and that moment. So what is written
//! after a capture is all in the layer that begins with it, and in those that later captures begin. A layer that nobody has
//! written to is not replaced by a capture: then all of it was written after.
//!
//! A log is made of parts. virtax removes one as soon as everything in it has been written over, and with a database that writes
//! the same places again and again that takes seconds. So each part is opened as soon as it is there: what is open can be read
//! to its end, also when it was removed since, however long the reading was held up. That begins before the capture: until the
//! copies are made of which the capture is a part, a fast server may have filled several parts.

use std::collections::{BTreeMap, HashMap, HashSet};
use std::ffi::CString;
use std::fs::{self, File};
use std::io::{ErrorKind, Read as _};
use std::os::fd::{AsRawFd as _, FromRawFd as _};
use std::os::unix::ffi::OsStrExt as _;
use std::os::unix::fs::FileExt as _;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex, PoisonError};
use std::time::{Duration, Instant};

use anyhow::{Context as _, Result, bail, ensure};

/// Where a worker's storage server keeps the layers of its disks.
pub const LAYERS: &str = "/var/lib/virtax/storage/layers";

const BLOCK: u64 = 4096;
const SECTOR: u64 = 512;
const VERSION: u16 = 1;
const ENTRIES: usize = 32;
const ENTRY: usize = 24;
/// What is said when something of a log cannot be read any more. The move is given up then, and the machine stays.
const GONE: &str = "a part of a disk's log was gone before it was read; try again";
/// How long something that comes later may be there before what comes first.
const JUST_NOW: Duration = Duration::from_millis(200);

/// One write, in the order the machine made them.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Written<'a> {
    /// These bytes from there on.
    Bytes(u64, &'a [u8]),
    /// So many zeros from there on, or as much that the machine gave up.
    Zeros(u64, u64),
}

/// How often new parts of a log are looked for.
const LOOKS: Duration = Duration::from_millis(50);

/// The parts of a disk's logs that were not read yet, each open.
struct Held {
    root: PathBuf,
    disk: String,
    /// By when the layer was made, and by the part's number.
    files: Mutex<BTreeMap<(u128, u64), File>>,
    /// Everything before this has been read.
    from: Mutex<(u128, u64)>,
    over: AtomicBool,
}

impl Held {
    /// Opens the parts of the layers from `number` on.
    fn begins(root: &Path, disk: &str, number: u128) -> Arc<Self> {
        let held = Arc::new(Self {
            root: root.to_owned(),
            disk: disk.to_owned(),
            files: Mutex::default(),
            from: Mutex::new((number, 0)),
            over: AtomicBool::new(false),
        });
        held.look();
        std::thread::spawn({
            let held = Arc::clone(&held);
            move || {
                while !held.over.load(Ordering::Acquire) {
                    std::thread::sleep(LOOKS);
                    held.look();
                }
            }
        });
        held
    }

    /// Opens what is new. What cannot be opened is looked for again the next time, and missed only when it is read.
    fn look(&self) {
        let from = *self.from.lock().unwrap_or_else(PoisonError::into_inner);
        for number in layers(&folders(&self.root).unwrap_or_default(), &self.disk).into_iter().filter(|number| *number >= from.0) {
            let folder = self.root.join(escaped(&format!("{}.{number:x}", self.disk)));
            let parts = fs::read_dir(&folder).into_iter().flatten().flatten();
            for part in parts.filter_map(|entry| entry.file_name().to_str()?.parse::<u64>().ok()) {
                let mut files = self.files.lock().unwrap_or_else(PoisonError::into_inner);
                if (number, part) >= from
                    && !files.contains_key(&(number, part))
                    && let Ok(file) = File::open(folder.join(part.to_string()))
                {
                    files.insert((number, part), file);
                }
            }
        }
    }

    fn part(&self, number: u128, part: u64) -> Option<File> {
        self.files.lock().unwrap_or_else(PoisonError::into_inner).get(&(number, part))?.try_clone().ok()
    }

    fn has_read(&self, number: u128, part: u64) {
        *self.from.lock().unwrap_or_else(PoisonError::into_inner) = (number, part);
        self.files.lock().unwrap_or_else(PoisonError::into_inner).retain(|which, _| *which >= (number, part));
    }
}

/// Follows one disk.
pub struct Follow {
    held: Option<Arc<Held>>,
    root: PathBuf,
    disk: String,
    log: Option<Log>,
    /// Layers of a name of their own that one of them may be this disk's, as long as it has none that is called after it.
    nameless: Vec<Log>,
    /// What begins in the folders of its layers since [`Follow::watches`].
    begun: Option<Begun>,
}

/// What begins in some folders, as the kernel tells it: also what is gone again by the time somebody asks.
struct Begun(File);

impl Begun {
    fn within<'a>(folders: impl IntoIterator<Item = &'a Path>) -> Result<Self> {
        // SAFETY: a plain system call, and a descriptor that nobody else has.
        let begun = unsafe {
            let made = libc::inotify_init1(libc::IN_CLOEXEC | libc::IN_NONBLOCK);
            ensure!(made >= 0, "the kernel watches no folder: {}", std::io::Error::last_os_error());
            Self(File::from_raw_fd(made))
        };
        for folder in folders {
            let path = CString::new(folder.as_os_str().as_bytes())?;
            // SAFETY: a plain system call, and the path outlives it.
            let watched = unsafe { libc::inotify_add_watch(begun.0.as_raw_fd(), path.as_ptr(), libc::IN_CREATE | libc::IN_MOVED_TO) };
            ensure!(watched >= 0, "the kernel does not watch {}: {}", folder.display(), std::io::Error::last_os_error());
        }
        Ok(begun)
    }

    /// Whether a part of a log is among it, or may be.
    fn a_part(&mut self) -> bool {
        const HEAD: usize = 16;
        let mut said = [0; 4096];
        loop {
            let size = match self.0.read(&mut said) {
                Ok(size) if size > 0 => size,
                Err(error) if error.kind() == ErrorKind::Interrupted => continue,
                Err(error) if error.kind() == ErrorKind::WouldBlock => return false,
                _ => return true,
            };
            let mut from = 0;
            while from + HEAD <= size {
                let ends = (from + HEAD + half(&said, from + 12) as usize).min(size);
                let name = said[from + HEAD..ends].split(|byte| *byte == 0).next().unwrap_or_default();
                let is_a_part = std::str::from_utf8(name).is_ok_and(|name| name.parse::<u64>().is_ok());
                if is_a_part || half(&said, from + 4) & libc::IN_Q_OVERFLOW != 0 {
                    return true;
                }
                from = ends;
            }
        }
    }
}

/// The layers a worker had at one moment, and what came to the logs of some disks since, kept open.
pub struct Before {
    root: PathBuf,
    names: HashSet<String>,
    held: Mutex<HashMap<String, Arc<Held>>>,
}

impl Drop for Before {
    fn drop(&mut self) {
        // Of disks that nobody follows.
        for held in self.held.get_mut().unwrap_or_else(PoisonError::into_inner).values() {
            held.over.store(true, Ordering::Release);
        }
    }
}

impl Before {
    /// Looks at them now, before a capture after which `disks` are followed.
    ///
    /// # Errors
    ///
    /// When virtax keeps its disks in a way ferry does not know.
    pub fn look<'a>(disks: impl IntoIterator<Item = &'a str>) -> Result<Self> {
        Self::within(Path::new(LAYERS), disks)
    }

    fn within<'a>(root: &Path, disks: impl IntoIterator<Item = &'a str>) -> Result<Self> {
        let names: HashSet<String> = folders(root)?.into_iter().collect();
        let begins = |disk: &str| {
            // The newest layer is followed only when nobody has written to it. Then it has one part at the most, and one with
            // many is not opened for nothing.
            let from = layers(&names, disk).pop().map_or(0, |last| {
                let parts = fs::read_dir(root.join(escaped(&format!("{disk}.{last:x}")))).into_iter().flatten().flatten();
                let parts = parts.filter(|entry| entry.file_name().to_str().is_some_and(|name| name.parse::<u64>().is_ok())).count();
                last + u128::from(parts > 1)
            });
            (disk.to_owned(), Held::begins(root, disk, from))
        };
        let held = Mutex::new(disks.into_iter().map(begins).collect());
        Ok(Self { root: root.to_owned(), names, held })
    }
}

fn folders(root: &Path) -> Result<Vec<String>> {
    let entries = fs::read_dir(root)
        .with_context(|| format!("this virtax keeps its disks in a way ferry does not know: no {}", root.display()))?;
    Ok(entries.flatten().filter_map(|entry| entry.file_name().into_string().ok()).collect())
}

struct Log {
    number: u128,
    folder: PathBuf,
    tag: u64,
    segment: u64,
    at: u64,
    sequence: u64,
    files: BTreeMap<u64, File>,
    held: Option<Arc<Held>>,
}

fn word(block: &[u8], at: usize) -> u64 {
    block.get(at..at + 8).map_or(0, |bytes| u64::from_le_bytes(bytes.try_into().unwrap_or_default()))
}

fn half(block: &[u8], at: usize) -> u32 {
    block.get(at..at + 4).map_or(0, |bytes| u32::from_le_bytes(bytes.try_into().unwrap_or_default()))
}

fn tag(name: &str) -> u64 {
    name.bytes().fold(0xcbf2_9ce4_8422_2325, |hash, byte| (hash ^ u64::from(byte)).wrapping_mul(0x0100_0000_01b3))
}

/// Whether the last four bytes are the checksum of all before them.
fn is_whole(record: &[u8]) -> bool {
    record.len().checked_sub(4).is_some_and(|end| crc32c::crc32c(&record[..end]) == half(record, end))
}

fn is_a(block: &[u8], magic: &[u8; 4]) -> bool {
    is_whole(block) && block.starts_with(magic) && block[4..6] == VERSION.to_le_bytes()
}

/// The name of the folder of the layer `name`.
fn escaped(name: &str) -> String {
    name.bytes()
        .map(|byte| match byte {
            b'a'..=b'z' | b'A'..=b'Z' | b'0'..=b'9' | b'-' | b'_' => char::from(byte).to_string(),
            other => format!("%{other:02x}"),
        })
        .collect()
}

/// When the layers in `names` that are called after `disk` were made, from the oldest.
fn layers<'a>(names: impl IntoIterator<Item = &'a String>, disk: &str) -> Vec<u128> {
    let begins = escaped(&format!("{disk}."));
    let made = |name: &String| u128::from_str_radix(name.strip_prefix(&begins)?, 16).ok();
    let mut numbers: Vec<u128> = names.into_iter().filter_map(made).collect();
    numbers.sort_unstable();
    numbers
}

impl Drop for Follow {
    fn drop(&mut self) {
        if let Some(held) = &self.held {
            held.over.store(true, Ordering::Release);
        }
    }
}

impl Follow {
    /// Follows `disk` from the first capture after `before` was looked at: what [`Follow::more`] gives is everything that is
    /// written after that capture, and nothing that was written earlier. The capture has to be done.
    ///
    /// # Errors
    ///
    /// When virtax keeps its disks in a way ferry does not know.
    pub fn since_the_capture(disk: &str, before: &Before) -> Result<Self> {
        let names = folders(&before.root)?;
        let new = layers(names.iter().filter(|name| !before.names.contains(*name)), disk);
        // The first that is new, or else the last that was there: nobody had written to it when the capture came.
        let number = new.first().copied().or_else(|| layers(&names, disk).pop());
        let mut nameless = Vec::new();
        let kept = before.held.lock().unwrap_or_else(PoisonError::into_inner).remove(disk);
        let held = match (number, kept) {
            (Some(number), Some(held)) => {
                // What came before that is not needed.
                held.has_read(number, 0);
                Some(held)
            }
            (Some(number), None) => Some(Held::begins(&before.root, disk, number)),
            (None, kept) => {
                kept.inspect(|held| held.over.store(true, Ordering::Release));
                None
            }
        };
        let log = match number {
            Some(number) => {
                let name = format!("{disk}.{number:x}");
                Some(Log::open(&before.root, &name, number, held.clone())?.context("the disk's log is not there yet")?)
            }
            None => {
                for name in names.iter().filter(|name| name.starts_with("lyr_")) {
                    let ended = before.root.join(name).join("frozen").exists();
                    if let Some(mut log) = Log::open(&before.root, name, 0, None)?
                        && !ended
                        && log.batch(BLOCK)?.is_none()
                    {
                        nameless.push(log);
                    }
                }
                ensure!(!nameless.is_empty(), "virtax keeps the disk {disk} in a way ferry does not know");
                None
            }
        };
        Ok(Self { held, root: before.root.clone(), disk: disk.to_owned(), log, nameless, begun: None })
    }

    /// Follows `disk` from now on: what [`Follow::more`] gives is everything that is written after this was called.
    ///
    /// # Errors
    ///
    /// When virtax keeps its disks in a way ferry does not know.
    pub fn from_now(disk: &str) -> Result<Self> {
        Self::from_now_within(Path::new(LAYERS), disk)
    }

    fn from_now_within(root: &Path, disk: &str) -> Result<Self> {
        // Without a capture this is the newest layer that was written to.
        let mut follow = Self::since_the_capture(disk, &Before::within(root, [disk])?)?;
        if let Some(log) = &mut follow.log {
            log.goes_to_the_last_part()?;
        }
        follow.more(|_| Ok(()))?;
        Ok(follow)
    }

    /// Hands everything that was written since the last call to `take`, and answers how many bytes that was. Once the
    /// machine is held still and its state is saved, nothing is left after one more call.
    ///
    /// # Errors
    ///
    /// When `take` fails or the log cannot be read.
    pub fn more(&mut self, mut take: impl FnMut(Written<'_>) -> Result<()>) -> Result<u64> {
        let mut bytes = 0;
        // Nothing was ever written to this disk. Once something is, nobody can say whether it was to this one.
        let named = !layers(&folders(&self.root)?, &self.disk).is_empty();
        let Some(log) = &mut self.log else {
            for log in &mut self.nameless {
                ensure!(!named && log.batch(BLOCK)?.is_none(), "the disk {} was never written to before now; try again", self.disk);
            }
            return Ok(0);
        };
        loop {
            // Looked for before the log is read: a layer gets no more writes once a newer one has got its first, so then
            // all of it is read. That there is a newer one alone says nothing: it is made while the older is written to.
            let newer = log.newer(&self.root, &self.disk)?;
            bytes += log.more(&mut take)?;
            // Where a layer that was ended has its end is written down: all up to there has to have been read.
            ensure!(newer.is_none() || log.ended().is_none_or(|end| log.at >= end), "{GONE} ({})", log.stands());
            if let Some(held) = &self.held {
                held.has_read(log.number, log.at / log.segment);
            }
            match newer {
                Some(newer) => *log = newer,
                None => return Ok(bytes),
            }
        }
    }
}

impl Follow {
    /// Has [`Follow::wrote_at_last`] know of everything that is written after the next call of [`Follow::more`].
    ///
    /// # Errors
    ///
    /// When the kernel does not watch its folders.
    pub fn watches(&mut self) -> Result<()> {
        let from = self.log.as_ref().map_or(0, |log| log.number);
        let named = layers(&folders(&self.root)?, &self.disk).into_iter().filter(|number| *number >= from);
        let named: Vec<PathBuf> = named.map(|number| self.root.join(escaped(&format!("{}.{number:x}", self.disk)))).collect();
        let nameless = self.nameless.iter().map(|log| log.folder.as_path());
        self.begun = Some(Begun::within(named.iter().map(PathBuf::as_path).chain(nameless))?);
        Ok(())
    }

    /// Whether anything was written since the last call of [`Follow::more`], asked when the machine is stopped. virtax has
    /// taken its logs away from here by then. What was open can be read all the same, and a part that was begun later was told
    /// by the kernel. What nobody can say counts as written.
    pub fn wrote_at_last(&mut self) -> bool {
        let Some(begun) = &mut self.begun else { return true };
        let newer = |held: &Arc<Held>, than: u128| held.files.lock().unwrap_or_else(PoisonError::into_inner).keys().any(|(number, _)| *number > than);
        begun.a_part()
            || self.log.as_ref().is_some_and(|log| self.held.as_ref().is_some_and(|held| newer(held, log.number)))
            || self.log.as_mut().is_some_and(|log| !matches!(log.next(), Ok(None)))
            || self.nameless.iter_mut().any(|log| !matches!(log.batch(BLOCK), Ok(None)))
    }
}

impl Log {
    /// The next layer that anything was written to.
    fn newer(&self, root: &Path, disk: &str) -> Result<Option<Self>> {
        let written = |numbers: &[u128]| -> Result<Option<Self>> {
            for number in numbers {
                if let Some(mut log) = Self::open(root, &format!("{disk}.{number:x}"), *number, self.held.clone())?
                    && log.batch(BLOCK)?.is_some()
                {
                    return Ok(Some(log));
                }
            }
            Ok(None)
        };
        let numbers: Vec<u128> = layers(&folders(root)?, disk).into_iter().filter(|number| *number > self.number).collect();
        // Looked at twice: one that had nothing at the first look may have been written to and followed by the next since.
        match written(&numbers)? {
            None => Ok(None),
            Some(_) => written(&numbers),
        }
    }

    /// The log of the layer `name`, made at `number`; none when the storage server is still making it.
    fn open(root: &Path, name: &str, number: u128, held: Option<Arc<Held>>) -> Result<Option<Self>> {
        let folder = root.join(escaped(name));
        let record = match fs::read(folder.join("layer")) {
            Err(error) if error.kind() == ErrorKind::NotFound => return Ok(None),
            record => record?,
        };
        ensure!(
            is_a(&record, b"VXLL") && record.get(32..32 + name.len()) == Some(name.as_bytes()),
            "virtax keeps the layer {name} in a way ferry does not know"
        );
        let segment = word(&record, 8);
        ensure!(segment > BLOCK && segment.is_multiple_of(BLOCK), "a log in parts of {segment} bytes");
        Ok(Some(Self { number, folder, tag: tag(name), segment, at: BLOCK, sequence: 0, files: BTreeMap::new(), held }))
    }

    /// Where the reading stands and what is there, for whoever wants to know why something was gone.
    fn stands(&self) -> String {
        let from = fs::read(self.folder.join("layer")).ok().map(|record| word(&record, 24));
        let mut parts: Vec<u64> = fs::read_dir(&self.folder)
            .map(|all| all.flatten().filter_map(|entry| entry.file_name().to_str()?.parse().ok()).collect())
            .unwrap_or_default();
        parts.sort_unstable();
        format!(
            "batch {} at {} in parts of {}; the log begins at {from:?}, ends at {:?}, and has the parts {:?} to {:?}",
            self.sequence,
            self.at,
            self.segment,
            self.ended(),
            parts.first(),
            parts.last()
        )
    }

    /// Where the layer was ended, if it was and that is written down.
    fn ended(&self) -> Option<u64> {
        let record = fs::read(self.folder.join("frozen")).ok()?;
        (record.len() == 28 && is_whole(&record) && word(&record, 8) == self.tag).then(|| word(&record, 16))
    }

    /// Has the reading go on where the last part that holds anything begins. What came before may be gone already.
    fn goes_to_the_last_part(&mut self) -> Result<()> {
        let mut parts: Vec<u64> = fs::read_dir(&self.folder)?.flatten().filter_map(|entry| entry.file_name().to_str()?.parse().ok()).collect();
        parts.sort_unstable();
        for part in parts.into_iter().rev() {
            let (at, mut head) = (part * self.segment + BLOCK, vec![0; BLOCK as usize]);
            if self.read(at, &mut head)? && is_a(&head, b"VXLB") && word(&head, 8) == self.tag {
                (self.at, self.sequence) = (at, word(&head, 16));
                break;
            }
        }
        Ok(())
    }

    /// Whether something that comes next in the log was there and is not any more. A worker that is short of room removes
    /// parts that are in the pool as well, and first writes down up to where.
    fn has_gone_on(&mut self) -> Result<bool> {
        let record = fs::read(self.folder.join("layer")).context("a disk's log is gone")?;
        ensure!(is_a(&record, b"VXLL"), "the record of a disk's log is damaged");
        if word(&record, 24) > self.at && self.ended().is_none_or(|end| self.at < end) {
            return Ok(true);
        }
        let last = fs::read_dir(&self.folder)?.flatten().filter_map(|entry| entry.file_name().to_str()?.parse().ok()).max();
        let Some(last) = last.filter(|last: &u64| *last > self.at / self.segment) else { return Ok(false) };
        let mut head = vec![0; BLOCK as usize];
        let is_there = self.read(last * self.segment + BLOCK, &mut head)?;
        Ok(is_there && is_a(&head, b"VXLB") && word(&head, 8) == self.tag && word(&head, 16) > self.sequence)
    }

    /// Reads `into` from the place `at` of the log; false when it does not reach so far.
    fn read(&mut self, at: u64, into: &mut [u8]) -> Result<bool> {
        let part = at / self.segment;
        if !self.files.contains_key(&part) {
            let there = match self.held.as_ref().and_then(|held| held.part(self.number, part)) {
                Some(file) => Ok(file),
                None => File::open(self.folder.join(part.to_string())),
            };
            match there {
                Ok(file) => {
                    // An older part is not needed any more.
                    self.files.retain(|older, _| older + 1 >= part);
                    self.files.insert(part, file);
                }
                Err(error) if error.kind() == ErrorKind::NotFound => return Ok(false),
                Err(error) => return Err(error).context("the disk's log cannot be read"),
            }
        }
        match self.files[&part].read_exact_at(into, at % self.segment) {
            Ok(()) => Ok(true),
            Err(error) if error.kind() == ErrorKind::UnexpectedEof => Ok(false),
            Err(error) => Err(error).context("the disk's log cannot be read"),
        }
    }

    /// The batch that begins at `at`, if it is the next one and all of it is there.
    fn batch(&mut self, at: u64) -> Result<Option<(Vec<u8>, Vec<u8>)>> {
        let mut head = vec![0; BLOCK as usize];
        if !self.read(at, &mut head)? || !is_a(&head, b"VXLB") {
            return Ok(None);
        }
        let blocks = u64::from(half(&head, 24));
        let ends = at % self.segment + (1 + blocks) * BLOCK;
        if word(&head, 8) != self.tag || word(&head, 16) != self.sequence || ends > self.segment {
            return Ok(None);
        }
        let mut holds = vec![0; usize::try_from(blocks * BLOCK)?];
        if !holds.is_empty() && !self.read(at + BLOCK, &mut holds)? {
            return Ok(None);
        }
        let mut from = 0;
        for write in writes(&head) {
            let (_, sectors, kind, sum) = write?;
            if kind == 1 {
                let size = usize::try_from(sectors * SECTOR)?;
                let Some(bytes) = holds.get(from..from + size) else { return Ok(None) };
                if crc32c::crc32c(bytes) != sum {
                    return Ok(None);
                }
                from += size;
            }
        }
        Ok(Some((head, holds)))
    }

    /// The batch that comes next, and where it is, if all of it is there.
    fn next(&mut self) -> Result<Option<(u64, Vec<u8>, Vec<u8>)>> {
        // One that did not fit into this part begins the next.
        for at in [self.at, (self.at / self.segment + 1) * self.segment + BLOCK] {
            if let Some((head, holds)) = self.batch(at)? {
                return Ok(Some((at, head, holds)));
            }
        }
        Ok(None)
    }

    fn more(&mut self, take: &mut impl FnMut(Written<'_>) -> Result<()>) -> Result<u64> {
        let mut bytes = 0;
        loop {
            let mut batch = self.next()?;
            if batch.is_none() {
                if !self.has_gone_on()? {
                    return Ok(bytes);
                }
                // The log goes on after what is not there. It may have come only just now, after it was looked for and before
                // this was asked. So it is looked for again, for a moment: what is gone stays gone.
                let since = Instant::now();
                while batch.is_none() && since.elapsed() < JUST_NOW {
                    batch = self.next()?;
                }
            }
            let (at, head, holds) = batch.with_context(|| format!("{GONE} ({})", self.stands()))?;
            let mut from = 0;
            for write in writes(&head) {
                let (sector, sectors, kind, _) = write?;
                if kind == 1 {
                    let size = usize::try_from(sectors * SECTOR)?;
                    take(Written::Bytes(sector * SECTOR, &holds[from..from + size]))?;
                    (from, bytes) = (from + size, bytes + size as u64);
                } else {
                    take(Written::Zeros(sector * SECTOR, sectors * SECTOR))?;
                }
            }
            self.sequence += 1;
            self.at = at + BLOCK + holds.len() as u64;
            if self.at.is_multiple_of(self.segment) {
                self.at += BLOCK;
            }
        }
    }
}

/// What a batch says of its writes: the sector, how many, the kind (1 for bytes, 2 for zeros) and the checksum.
fn writes(head: &[u8]) -> impl Iterator<Item = Result<(u64, u64, u8, u32)>> + '_ {
    let count = usize::from(u16::from_le_bytes([head[6], head[7]]));
    (0..count).map(move |number| {
        let at = ENTRIES + number * ENTRY;
        let Some(entry) = head.get(at..at + ENTRY).filter(|_| at + ENTRY <= BLOCK as usize - 4) else {
            bail!("the disk's log says more writes than there is room for");
        };
        ensure!(matches!(entry[12], 1 | 2), "the disk's log has a kind of write ferry does not know");
        Ok((word(entry, 0), u64::from(half(entry, 8)), entry[12], half(entry, 16)))
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::Write as _;

    const SEGMENT: u64 = 16 * BLOCK;

    fn sealed(mut record: Vec<u8>) -> Vec<u8> {
        let sum = crc32c::crc32c(&record);
        record.extend_from_slice(&sum.to_le_bytes());
        record
    }

    /// A folder of layers like the storage server's, and what a disk of 64 KiB holds after what was put in.
    struct Kept(PathBuf);

    impl Kept {
        fn new(of: &str) -> Self {
            let root = std::env::temp_dir().join(format!("ferry-follow-{of}-{}", std::process::id()));
            let _ = fs::remove_dir_all(&root);
            fs::create_dir_all(&root).unwrap();
            Self(root)
        }

        fn layer(&self, number: u128) -> PathBuf {
            self.named(&format!("dsk_a.{number:x}"))
        }

        fn named(&self, name: &str) -> PathBuf {
            let folder = self.0.join(escaped(name));
            fs::create_dir_all(&folder).unwrap();
            let mut record = b"VXLL\x01\0".to_vec();
            record.extend_from_slice(&(name.len() as u16).to_le_bytes());
            [SEGMENT, BLOCK, 0].iter().for_each(|word| record.extend_from_slice(&word.to_le_bytes()));
            record.extend_from_slice(name.as_bytes());
            fs::write(folder.join("layer"), sealed(record)).unwrap();
            folder
        }

        /// Puts one batch at `at` of the layer's log.
        fn batch(&self, number: u128, at: u64, sequence: u64, writes: &[Written<'_>]) -> u64 {
            let mut head = b"VXLB\x01\0".to_vec();
            head.extend_from_slice(&(writes.len() as u16).to_le_bytes());
            head.extend_from_slice(&tag(&format!("dsk_a.{number:x}")).to_le_bytes());
            head.extend_from_slice(&sequence.to_le_bytes());
            let mut holds = Vec::new();
            let mut entries = Vec::new();
            for write in writes {
                let (from, size, kind, sum) = match write {
                    Written::Bytes(at, bytes) => {
                        holds.extend_from_slice(bytes);
                        (*at, bytes.len() as u64, 1u8, crc32c::crc32c(bytes))
                    }
                    Written::Zeros(at, size) => (*at, *size, 2, 0),
                };
                entries.extend_from_slice(&(from / SECTOR).to_le_bytes());
                entries.extend_from_slice(&((size / SECTOR) as u32).to_le_bytes());
                entries.extend_from_slice(&[kind, 0, 0, 0]);
                entries.extend_from_slice(&sum.to_le_bytes());
                entries.extend_from_slice(&[0; 4]);
            }
            let blocks = (holds.len() as u64).div_ceil(BLOCK);
            head.extend_from_slice(&(blocks as u32).to_le_bytes());
            head.resize(ENTRIES, 0);
            head.extend_from_slice(&entries);
            head.resize(BLOCK as usize - 4, 0);
            let mut batch = sealed(head);
            batch.extend_from_slice(&holds);
            batch.resize(((1 + blocks) * BLOCK) as usize, 0);
            let path = self.0.join(escaped(&format!("dsk_a.{number:x}"))).join((at / SEGMENT).to_string());
            let file = File::options().create(true).truncate(false).write(true).open(path).unwrap();
            file.write_all_at(&batch, at % SEGMENT).unwrap();
            at + batch.len() as u64
        }
    }

    impl Drop for Kept {
        fn drop(&mut self) {
            let _ = fs::remove_dir_all(&self.0);
        }
    }

    fn read(follow: &mut Follow, disk: &mut [u8]) -> u64 {
        follow
            .more(|write| {
                match write {
                    Written::Bytes(at, bytes) => disk[at as usize..][..bytes.len()].copy_from_slice(bytes),
                    Written::Zeros(at, size) => disk[at as usize..][..size as usize].fill(0),
                }
                Ok(())
            })
            .unwrap()
    }

    /// Follows from a capture that began the layers `new`.
    fn captured(kept: &Kept, new: &[u128]) -> Follow {
        let before = Before::within(&kept.0, ["dsk_a"]).unwrap();
        new.iter().for_each(|number| drop(kept.layer(*number)));
        Follow::since_the_capture("dsk_a", &before).unwrap()
    }

    #[test]
    fn all_that_is_written_after_a_capture_is_read_in_its_order() {
        let kept = Kept::new("order");
        kept.layer(7);
        kept.batch(7, BLOCK, 0, &[Written::Bytes(0, &[9; 512])]);
        let mut follow = captured(&kept, &[12]);
        let mut disk = vec![0; 65536];
        assert_eq!(read(&mut follow, &mut disk), 0, "what was there before is no news");
        let at = kept.batch(12, BLOCK, 0, &[Written::Bytes(512, &[1; 1024]), Written::Bytes(1024, &[2; 512])]);
        assert_eq!(read(&mut follow, &mut disk), 1536);
        assert_eq!((disk[0], disk[512], disk[1024]), (0, 1, 2));
        let at = kept.batch(12, at, 1, &[Written::Zeros(512, 512), Written::Bytes(8192, &[3; 5120])]);
        assert_eq!(read(&mut follow, &mut disk), 5120);
        assert_eq!(read(&mut follow, &mut disk), 0);
        assert_eq!((disk[512], disk[1024], disk[8192], disk[13311], disk[13312]), (0, 2, 3, 3, 0));

        // Another capture makes the next layer first, and only then ends this one. The last batch does not fit into this
        // part of the log.
        assert!(at < SEGMENT);
        kept.layer(20);
        assert_eq!(read(&mut follow, &mut disk), 0);
        kept.batch(12, SEGMENT + BLOCK, 2, &[Written::Bytes(0, &[4; 32768])]);
        kept.batch(20, BLOCK, 0, &[Written::Bytes(0, &[5; 512])]);
        assert_eq!(read(&mut follow, &mut disk), 32768 + 512);
        assert_eq!((disk[0], disk[512]), (5, 4));
    }

    #[test]
    fn a_part_that_is_removed_before_it_was_read_is_read_all_the_same() {
        let kept = Kept::new("removed");
        let mut follow = captured(&kept, &[2]);
        let (mut disk, mut at) = (vec![0; 65536], BLOCK);
        for sequence in 0..12 {
            // Three of them fill a part of the log.
            if sequence % 3 == 0 && sequence > 0 {
                at = at.div_ceil(SEGMENT) * SEGMENT + BLOCK;
            }
            at = kept.batch(2, at, sequence, &[Written::Bytes(sequence * 4096, &[sequence as u8 + 1; 16384])]);
        }
        follow.held.as_ref().unwrap().look();
        for part in 0..3 {
            fs::remove_file(kept.layer(2).join(part.to_string())).unwrap();
        }
        assert_eq!(read(&mut follow, &mut disk), 12 * 16384);
        assert_eq!([0, 4, 11, 14].map(|block| disk[block * 4096]), [1, 5, 12, 12]);
        assert!(follow.held.as_ref().unwrap().files.lock().unwrap().is_empty(), "what was read is not kept open");
        // One that was removed before anybody saw it is missed.
        at = kept.batch(2, at.div_ceil(SEGMENT) * SEGMENT + BLOCK, 12, &[Written::Bytes(0, &[1; 32768])]);
        follow.held.as_ref().unwrap().over.store(true, Ordering::Release);
        std::thread::sleep(3 * LOOKS);
        follow.held.as_ref().unwrap().files.lock().unwrap().clear();
        kept.batch(2, at.div_ceil(SEGMENT) * SEGMENT + BLOCK, 13, &[Written::Bytes(0, &[1; 512])]);
        fs::remove_file(kept.layer(2).join("4")).unwrap();
        assert!(follow.more(|_| Ok(())).unwrap_err().to_string().contains("was gone before it was read"));
    }

    #[test]
    fn a_part_that_is_removed_between_the_capture_and_the_following_is_read_all_the_same() {
        let kept = Kept::new("between");
        kept.layer(1);
        kept.batch(1, BLOCK, 0, &[Written::Bytes(0, &[9; 512])]);
        kept.batch(1, SEGMENT + BLOCK, 1, &[Written::Bytes(0, &[9; 512])]);
        let before = Before::within(&kept.0, ["dsk_a"]).unwrap();
        kept.layer(2);
        // The machine fills a part and begins the next, while virtax still makes the copies.
        kept.batch(2, BLOCK, 0, &[Written::Bytes(0, &[1; 32768])]);
        kept.batch(2, SEGMENT + BLOCK, 1, &[Written::Bytes(32768, &[2; 32768])]);
        let held = Arc::clone(&before.held.lock().unwrap()["dsk_a"]);
        held.look();
        assert!(held.files.lock().unwrap().keys().all(|which| which.0 == 2), "a layer that was written to is not opened");
        fs::remove_file(kept.layer(2).join("0")).unwrap();
        let mut follow = Follow::since_the_capture("dsk_a", &before).unwrap();
        let mut disk = vec![0; 65536];
        assert_eq!((read(&mut follow, &mut disk), disk[0], disk[65535]), (65536, 1, 2));
        drop((before, follow));
        assert!(held.over.load(Ordering::Acquire), "it is not looked for more once nobody follows it");
    }

    #[test]
    fn from_now_on_only_what_comes_later_is_read() {
        let kept = Kept::new("now");
        kept.layer(1);
        kept.batch(1, BLOCK, 0, &[Written::Bytes(0, &[9; 512])]);
        kept.layer(2);
        let mut disk = vec![0; 65536];
        // Nothing was written to the newest layer yet.
        let mut follow = Follow::from_now_within(&kept.0, "dsk_a").unwrap();
        assert_eq!(read(&mut follow, &mut disk), 0);
        kept.batch(2, BLOCK, 0, &[Written::Bytes(0, &[1; 32768])]);
        assert_eq!((read(&mut follow, &mut disk), disk[0]), (32768, 1));
        kept.batch(2, SEGMENT + BLOCK, 1, &[Written::Bytes(0, &[2; 32768])]);
        let at = kept.batch(2, 2 * SEGMENT + BLOCK, 2, &[Written::Bytes(0, &[3; 512])]);
        let at = kept.batch(2, at, 3, &[Written::Bytes(0, &[4; 512])]);
        // The first part is gone since, and the next one is there with nothing in it.
        fs::remove_file(kept.layer(2).join("0")).unwrap();
        fs::write(kept.layer(2).join("3"), []).unwrap();
        let mut follow = Follow::from_now_within(&kept.0, "dsk_a").unwrap();
        assert_eq!(read(&mut follow, &mut disk), 0, "what was there is no news");
        kept.batch(2, at, 4, &[Written::Bytes(1024, &[5; 512])]);
        assert_eq!((read(&mut follow, &mut disk), disk[0], disk[1024]), (512, 1, 5));
        kept.batch(2, 3 * SEGMENT + BLOCK, 5, &[Written::Zeros(0, 512)]);
        kept.layer(3);
        kept.batch(3, BLOCK, 0, &[Written::Bytes(512, &[6; 512])]);
        assert_eq!((read(&mut follow, &mut disk), disk[0], disk[512]), (512, 0, 6));
    }

    #[test]
    fn what_was_written_at_last_is_known_when_the_logs_are_gone() {
        let kept = Kept::new("last");
        // The logs of one disk, looked at, and then taken away as virtax does it: put aside, and removed there.
        let after = |parts: u64, writes: &dyn Fn(u64)| {
            let folder = kept.layer(1);
            let mut at = BLOCK;
            for sequence in 0..parts {
                at = kept.batch(1, at, sequence, &[Written::Bytes(0, &[9; 512])]);
            }
            let mut follow = Follow::from_now_within(&kept.0, "dsk_a").unwrap();
            follow.watches().unwrap();
            assert_eq!(follow.more(|_| Ok(())).unwrap(), 0);
            writes(at);
            // What a stop writes down, and the layer it begins, are no writes of the machine.
            fs::write(folder.join("frozen"), b"here").unwrap();
            kept.layer(2);
            for number in [1, 2] {
                fs::rename(kept.layer(number), kept.0.join("aside")).unwrap();
                fs::remove_dir_all(kept.0.join("aside")).unwrap();
            }
            follow.wrote_at_last()
        };
        assert!(!after(2, &|_| ()), "nothing was written");
        assert!(!after(0, &|_| ()), "nothing was ever written to this layer");
        assert!(after(2, &|at| _ = kept.batch(1, at, 2, &[Written::Bytes(0, &[1; 512])])), "written to the part that was open");
        assert!(after(2, &|_| _ = kept.batch(1, SEGMENT + BLOCK, 2, &[Written::Zeros(0, 512)])), "it began the next part");
        assert!(after(0, &|at| _ = kept.batch(1, at, 0, &[Written::Bytes(0, &[1; 512])])), "the first that was ever written");
        kept.layer(1);
        assert!(Follow::from_now_within(&kept.0, "dsk_a").unwrap().wrote_at_last(), "nobody watched, and so nobody can say");
        // A disk that was never written to.
        fs::remove_dir_all(kept.layer(1)).unwrap();
        for writes in [false, true] {
            let folder = kept.named("lyr_b");
            let mut follow = Follow::from_now_within(&kept.0, "dsk_a").unwrap();
            follow.watches().unwrap();
            assert_eq!(follow.more(|_| Ok(())).unwrap(), 0);
            if writes {
                fs::write(folder.join("0"), b"something").unwrap();
            }
            fs::remove_dir_all(folder).unwrap();
            assert_eq!(follow.wrote_at_last(), writes);
        }
    }

    #[test]
    fn what_is_written_while_the_log_is_read_is_not_taken_for_gone() {
        let kept = Kept::new("while");
        let mut follow = captured(&kept, &[2]);
        let (mut disk, mut bytes) = (vec![0; 65536], 0);
        const BATCHES: u64 = 40_000;
        std::thread::scope(|scope| {
            let writes = scope.spawn(|| {
                let mut at = BLOCK;
                for sequence in 0..BATCHES {
                    // One that does not fit into this part of the log begins the next.
                    if at % SEGMENT + 3 * BLOCK > SEGMENT || at % SEGMENT == 0 {
                        at = at.div_ceil(SEGMENT) * SEGMENT + BLOCK;
                    }
                    at = kept.batch(2, at, sequence, &[Written::Bytes(0, &[sequence as u8; 8192])]);
                }
            });
            while !writes.is_finished() {
                bytes += read(&mut follow, &mut disk);
            }
        });
        bytes += read(&mut follow, &mut disk);
        assert_eq!((bytes, disk[0]), (BATCHES * 8192, (BATCHES - 1) as u8));
    }

    #[test]
    fn half_a_batch_is_not_taken_until_all_of_it_is_there() {
        let kept = Kept::new("half");
        let mut follow = captured(&kept, &[2]);
        let folder = kept.layer(2);
        kept.batch(2, BLOCK, 0, &[Written::Bytes(0, &[6; 8192])]);
        let whole = fs::read(folder.join("0")).unwrap();
        let mut disk = vec![0; 65536];
        for torn in [BLOCK as usize, BLOCK as usize + 100, 2 * BLOCK as usize, whole.len() - 1] {
            fs::write(folder.join("0"), &whole[..torn]).unwrap();
            assert_eq!(read(&mut follow, &mut disk), 0, "{torn} bytes of it were taken for all");
        }
        // As long as all of it, but not yet as it will be.
        let mut damaged = whole.clone();
        damaged[whole.len() - 1] ^= 1;
        fs::write(folder.join("0"), &damaged).unwrap();
        assert_eq!(read(&mut follow, &mut disk), 0);
        let mut file = File::create(folder.join("0")).unwrap();
        file.write_all(&whole).unwrap();
        assert_eq!(read(&mut follow, &mut disk), 8192);
    }

    #[test]
    fn a_layer_nobody_has_written_to_goes_on_after_a_capture() {
        let kept = Kept::new("unwritten");
        kept.layer(3);
        let mut follow = captured(&kept, &[]);
        let mut disk = vec![0; 65536];
        kept.batch(3, BLOCK, 0, &[Written::Bytes(0, &[7; 512])]);
        assert_eq!((read(&mut follow, &mut disk), disk[0]), (512, 7));
        // Two captures between two looks, and the first of their layers stays empty.
        (kept.layer(4), kept.layer(5));
        kept.batch(5, BLOCK, 0, &[Written::Bytes(0, &[8; 512])]);
        assert_eq!((read(&mut follow, &mut disk), disk[0]), (512, 8));
    }

    #[test]
    fn a_part_that_is_gone_before_it_was_read_is_noticed() {
        let kept = Kept::new("gone");
        let mut follow = captured(&kept, &[1]);
        let folder = kept.layer(1);
        kept.batch(1, BLOCK, 0, &[Written::Bytes(0, &[1; 512])]);
        kept.batch(1, SEGMENT + BLOCK, 1, &[Written::Bytes(0, &[2; 512])]);
        fs::remove_file(folder.join("0")).unwrap();
        assert!(follow.more(|_| Ok(())).is_err());
    }

    #[test]
    fn a_layer_whose_parts_are_all_gone_is_not_taken_for_one_without_news() {
        let kept = Kept::new("dropped");
        let mut follow = captured(&kept, &[1]);
        let folder = kept.layer(1);
        kept.batch(1, BLOCK, 0, &[Written::Bytes(0, &[1; 512])]);
        let end = kept.batch(1, 3 * BLOCK, 1, &[Written::Bytes(0, &[2; 512])]);
        fs::remove_file(folder.join("0")).unwrap();
        // Up to where it is gone, as virtax writes it down.
        let gone = |up_to: u64| {
            let mut record = fs::read(folder.join("layer")).unwrap();
            record.truncate(record.len() - 4);
            record[24..32].copy_from_slice(&up_to.to_le_bytes());
            fs::write(folder.join("layer"), sealed(record)).unwrap();
        };
        gone(SEGMENT);
        assert!(follow.more(|_| Ok(())).is_err());

        // The same when the next layer has begun, and when nothing says that a part is gone but where the layer ended.
        kept.layer(2);
        kept.batch(2, BLOCK, 0, &[Written::Bytes(0, &[3; 512])]);
        assert!(follow.more(|_| Ok(())).is_err());
        gone(0);
        let mut ended = b"VXPU\x01\0\0\0".to_vec();
        ended.extend_from_slice(&tag("dsk_a.1").to_le_bytes());
        ended.extend_from_slice(&end.to_le_bytes());
        fs::write(folder.join("frozen"), sealed(ended)).unwrap();
        assert!(follow.more(|_| Ok(())).is_err());
    }

    #[test]
    fn a_disk_that_was_never_written_to_stops_the_move_once_it_is() {
        let kept = Kept::new("nameless");
        kept.named("lyr_1");
        let mut follow = captured(&kept, &[]);
        assert_eq!(follow.more(|_| Ok(())).unwrap(), 0);
        kept.layer(9);
        assert!(follow.more(|_| Ok(())).is_err());
    }

    #[test]
    fn a_disk_kept_in_another_way_is_refused() {
        let kept = Kept::new("other");
        let before = Before::within(&kept.0, ["dsk_a"]).unwrap();
        assert!(Follow::since_the_capture("dsk_a", &before).is_err());
        let folder = kept.layer(2);
        fs::write(folder.join("layer"), b"something else").unwrap();
        assert!(Follow::since_the_capture("dsk_a", &before).is_err());
    }
}
