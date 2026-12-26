//! What a running machine writes to its disks, read along as it writes.
//!
//! Virtax's storage server keeps a disk in layers. What is written goes into the newest one, whose file is a log: each
//! batch of writes is added at its end with a number and checksums, and nothing in it is ever written over. The format is
//! virtax's own (`worker/storage/src/engine/format.rs`), given out under the MIT licence. Ferry only reads these files.
//! A disk's layers are called after it and the moment they were made, in nanoseconds. All that is written after a moment is in what comes after the
//! end that the newest log had then, and in the layers that were made later.

use std::collections::BTreeMap;
use std::fs::{self, File};
use std::io::ErrorKind;
use std::os::unix::fs::FileExt as _;
use std::path::{Path, PathBuf};

use anyhow::{Context as _, Result, bail, ensure};

/// Where a worker's storage server keeps the layers of its disks.
pub const LAYERS: &str = "/var/lib/virtax/storage/layers";

const BLOCK: u64 = 4096;
const SECTOR: u64 = 512;
const VERSION: u16 = 1;
const ENTRIES: usize = 32;
const ENTRY: usize = 24;

/// One write, in the order the machine made them.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Written<'a> {
    /// These bytes from there on.
    Bytes(u64, &'a [u8]),
    /// So many zeros from there on, or as much that the machine gave up.
    Zeros(u64, u64),
}

/// Follows one disk.
pub struct Follow {
    root: PathBuf,
    disk: String,
    log: Log,
}

struct Log {
    number: u128,
    folder: PathBuf,
    tag: u64,
    segment: u64,
    at: u64,
    sequence: u64,
    files: BTreeMap<u64, File>,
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

/// When the layers that `disk` has in `root` were made, from the oldest.
fn layers(root: &Path, disk: &str) -> Result<Vec<u128>> {
    let begins = escaped(&format!("{disk}."));
    let mut numbers: Vec<u128> = fs::read_dir(root)
        .with_context(|| format!("this virtax keeps its disks in a way ferry does not know: no {}", root.display()))?
        .flatten()
        .filter_map(|entry| entry.file_name().to_str()?.strip_prefix(&begins).and_then(|made| u128::from_str_radix(made, 16).ok()))
        .collect();
    numbers.sort_unstable();
    Ok(numbers)
}

impl Follow {
    /// Follows `disk` from now on: what [`Follow::more`] gives is everything that is written after this.
    ///
    /// # Errors
    ///
    /// When virtax keeps its disks in a way ferry does not know.
    pub fn from_now(disk: &str) -> Result<Self> {
        Self::within(Path::new(LAYERS), disk)
    }

    fn within(root: &Path, disk: &str) -> Result<Self> {
        let unknown = || format!("virtax keeps the disk {disk} in a way ferry does not know");
        for number in layers(root, disk)?.into_iter().rev() {
            // One that has just been made has no record yet; the one before it is still written to then.
            if let Some(mut log) = Log::open(root, disk, number)? {
                log.to_its_end()?;
                let mut follow = Self { root: root.to_owned(), disk: disk.to_owned(), log };
                // A capture may have come between.
                follow.more(|_| Ok(()))?;
                return Ok(follow);
            }
        }
        bail!(unknown())
    }

    /// Hands everything that was written since the last call to `take`, and answers how many bytes that was. Once the
    /// machine is held still and its state is saved, nothing is left after one more call.
    ///
    /// # Errors
    ///
    /// When `take` fails or the log cannot be read.
    pub fn more(&mut self, mut take: impl FnMut(Written<'_>) -> Result<()>) -> Result<u64> {
        let mut bytes = 0;
        loop {
            // Looked for before the log is read: a layer gets no more writes once a newer one has got its first, so then
            // all of it is read. That there is a newer one alone says nothing: it is made while the older is written to.
            let newer = self.newer()?;
            bytes += self.log.more(&mut take)?;
            match newer {
                Some(newer) => self.log = newer,
                None => return Ok(bytes),
            }
        }
    }

    /// The next layer that anything was written to.
    fn newer(&self) -> Result<Option<Log>> {
        let written = |numbers: &[u128]| -> Result<Option<Log>> {
            for number in numbers {
                if let Some(mut log) = Log::open(&self.root, &self.disk, *number)?
                    && log.batch(BLOCK)?.is_some()
                {
                    return Ok(Some(log));
                }
            }
            Ok(None)
        };
        let numbers: Vec<u128> =
            layers(&self.root, &self.disk)?.into_iter().filter(|number| *number > self.log.number).collect();
        // Looked at twice: one that had nothing at the first look may have been written to and followed by the next since.
        match written(&numbers)? {
            None => Ok(None),
            Some(_) => written(&numbers),
        }
    }
}

impl Log {
    /// The log of the layer `number`; none when the storage server is still making it.
    fn open(root: &Path, disk: &str, number: u128) -> Result<Option<Self>> {
        let name = format!("{disk}.{number:x}");
        let folder = root.join(escaped(&name));
        let record = match fs::read(folder.join("layer")) {
            Err(error) if error.kind() == ErrorKind::NotFound => return Ok(None),
            record => record?,
        };
        ensure!(
            is_a(&record, b"VXLL") && record.get(32..32 + name.len()) == Some(name.as_bytes()),
            "virtax keeps the disk {disk} in a way ferry does not know"
        );
        let segment = word(&record, 8);
        ensure!(segment > BLOCK && segment.is_multiple_of(BLOCK), "a log in parts of {segment} bytes");
        Ok(Some(Self { number, folder, tag: tag(&name), segment, at: BLOCK, sequence: 0, files: BTreeMap::new() }))
    }

    /// Goes to where it ends now. An older part of it may not be on this worker any more, so it is read from the last on.
    fn to_its_end(&mut self) -> Result<()> {
        let mut parts: Vec<u64> = fs::read_dir(&self.folder)?
            .flatten()
            .filter_map(|entry| entry.file_name().to_str()?.parse().ok())
            .collect();
        parts.sort_unstable();
        for part in parts.into_iter().rev() {
            let (at, mut head) = (part * self.segment + BLOCK, vec![0; BLOCK as usize]);
            if self.read(at, &mut head)? && is_a(&head, b"VXLB") && word(&head, 8) == self.tag {
                (self.at, self.sequence) = (at, word(&head, 16));
                self.more(&mut |_| Ok(()))?;
                break;
            }
        }
        Ok(())
    }

    /// Reads `into` from the place `at` of the log; false when it does not reach so far.
    fn read(&mut self, at: u64, into: &mut [u8]) -> Result<bool> {
        let part = at / self.segment;
        if !self.files.contains_key(&part) {
            match File::open(self.folder.join(part.to_string())) {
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

    fn more(&mut self, take: &mut impl FnMut(Written<'_>) -> Result<()>) -> Result<u64> {
        let mut bytes = 0;
        loop {
            let mut at = self.at;
            let mut batch = self.batch(at)?;
            if batch.is_none() {
                // One that did not fit into this part begins the next.
                at = (self.at / self.segment + 1) * self.segment + BLOCK;
                batch = self.batch(at)?;
            }
            let Some((head, holds)) = batch else { return Ok(bytes) };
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
            let name = format!("dsk_a.{number:x}");
            let folder = self.0.join(escaped(&name));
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

    #[test]
    fn all_that_is_written_after_a_capture_is_read_in_its_order() {
        let kept = Kept::new("order");
        kept.layer(7);
        kept.batch(7, BLOCK, 0, &[Written::Bytes(0, &[9; 512])]);
        let mut follow = Follow::within(&kept.0, "dsk_a").unwrap();
        let mut disk = vec![0; 65536];
        assert_eq!(read(&mut follow, &mut disk), 0, "what was there before is no news");

        // A capture makes the next layer first, and only then ends this one.
        kept.layer(12);
        kept.batch(7, 3 * BLOCK, 1, &[Written::Bytes(0, &[8; 512])]);
        assert_eq!(read(&mut follow, &mut disk), 512);
        kept.batch(7, 5 * BLOCK, 2, &[Written::Bytes(0, &[0; 512])]);
        let at = kept.batch(12, BLOCK, 0, &[Written::Bytes(512, &[1; 1024]), Written::Bytes(1024, &[2; 512])]);
        assert_eq!(read(&mut follow, &mut disk), 512 + 1536);
        assert_eq!((disk[0], disk[512], disk[1024]), (0, 1, 2));
        let at = kept.batch(12, at, 1, &[Written::Zeros(512, 512), Written::Bytes(8192, &[3; 5120])]);
        assert_eq!(read(&mut follow, &mut disk), 5120);
        assert_eq!(read(&mut follow, &mut disk), 0);
        assert_eq!((disk[512], disk[1024], disk[8192], disk[13311], disk[13312]), (0, 2, 3, 3, 0));

        // The next batch does not fit into this part of the log, and another capture follows on it.
        let next = SEGMENT + BLOCK;
        assert!(at < SEGMENT);
        kept.batch(12, next, 2, &[Written::Bytes(0, &[4; 32768])]);
        kept.layer(20);
        kept.batch(20, BLOCK, 0, &[Written::Bytes(0, &[5; 512])]);
        assert_eq!(read(&mut follow, &mut disk), 32768 + 512);
        assert_eq!((disk[0], disk[512]), (5, 4));
    }

    #[test]
    fn half_a_batch_is_not_taken_until_all_of_it_is_there() {
        let kept = Kept::new("half");
        let folder = kept.layer(2);
        let mut follow = Follow::within(&kept.0, "dsk_a").unwrap();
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
        let mut follow = Follow::within(&kept.0, "dsk_a").unwrap();
        let mut disk = vec![0; 65536];
        kept.batch(3, BLOCK, 0, &[Written::Bytes(0, &[7; 512])]);
        assert_eq!((read(&mut follow, &mut disk), disk[0]), (512, 7));
        // Two captures between two looks, and the first of their layers stays empty.
        (kept.layer(4), kept.layer(5));
        kept.batch(5, BLOCK, 0, &[Written::Bytes(0, &[8; 512])]);
        assert_eq!((read(&mut follow, &mut disk), disk[0]), (512, 8));
    }

    #[test]
    fn it_begins_where_the_log_ends_though_its_first_part_is_gone() {
        let kept = Kept::new("gone");
        let folder = kept.layer(1);
        kept.batch(1, BLOCK, 0, &[Written::Bytes(0, &[1; 512])]);
        let at = kept.batch(1, SEGMENT + BLOCK, 1, &[Written::Bytes(0, &[2; 512])]);
        let at = kept.batch(1, at, 2, &[Written::Bytes(0, &[3; 512])]);
        fs::remove_file(folder.join("0")).unwrap();
        let mut follow = Follow::within(&kept.0, "dsk_a").unwrap();
        let mut disk = vec![0; 65536];
        assert_eq!(read(&mut follow, &mut disk), 0);
        kept.batch(1, at, 3, &[Written::Bytes(512, &[4; 512])]);
        assert_eq!((read(&mut follow, &mut disk), disk[0], disk[512]), (512, 0, 4));
    }

    #[test]
    fn a_disk_kept_in_another_way_is_refused() {
        let kept = Kept::new("other");
        assert!(Follow::within(&kept.0, "dsk_a").is_err());
        kept.layer(1);
        let mut follow = Follow::within(&kept.0, "dsk_a").unwrap();
        let folder = kept.layer(2);
        fs::write(folder.join("layer"), b"something else").unwrap();
        assert!(follow.more(|_| Ok(())).is_err());
    }
}
