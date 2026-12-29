//! The machine as its server has it while it is away in a tab: as it was at the last complete round.
//!
//! It lies in files, so that a ferry that is killed finds it again: the memory and the state in the server's memory, what
//! was written to the disks on its disk. A round is first written down whole, under another name, and gets its own name in
//! one step. Only then is it laid, and laying it once more changes nothing. So whatever ends in between, the files are those
//! of one complete round.
//!
//! When the server itself loses its power, its memory is gone. The disks are there: as they were copied, and with every round
//! whose answers went out ([`Log`]).

use std::fs::File;
use std::os::fd::AsRawFd as _;
use std::os::unix::fs::FileExt as _;
use std::path::{Path, PathBuf};
use std::sync::OnceLock;

use anyhow::{Context as _, Result, bail, ensure};

use super::log::{self, Log};
use super::tab::End;

pub const PAGE: usize = 4096;
/// How much of a disk is asked for and given at once.
pub const PIECE: usize = 64 << 10;

/// What is noted of a block that the machine wrote in the tab: its own disk has to get it when it comes home.
const AWAY: u8 = 1;

struct Layer {
    holds: File,
    /// One byte for each block.
    is: File,
    size: u64,
}

/// What the last round is called, by how the machine ended in it: that is known from the same moment on as the round itself.
/// After one in which it switched itself off, none comes any more.
const ROUNDS: [(&str, Option<End>); 3] = [("round.off", Some(End::SwitchedOff)), ("round.anew", Some(End::StartsAnew)), ("round", None)];

/// The machine's memory, disks and state.
pub struct Shadow {
    folder: PathBuf,
    slow: PathBuf,
    log: OnceLock<Log>,
    memory: File,
    size: u64,
    disks: Vec<Layer>,
}

fn opened(path: &Path, size: u64) -> Result<File> {
    let file = File::options().read(true).write(true).create(true).truncate(false).open(path);
    let file = file.with_context(|| format!("cannot make {}", path.display()))?;
    if file.metadata()?.len() != size {
        file.set_len(size)?;
    }
    Ok(file)
}

/// The numbers and bytes of a round, one after another.
struct Reads<'a>(&'a [u8]);

impl<'a> Reads<'a> {
    fn bytes(&mut self, size: usize) -> Result<&'a [u8]> {
        let (some, rest) = self.0.split_at_checked(size).context("a round ends too early")?;
        self.0 = rest;
        Ok(some)
    }
    fn half(&mut self) -> Result<usize> {
        Ok(u16::from_le_bytes(self.bytes(2)?.try_into()?).into())
    }
    fn number(&mut self) -> Result<u32> {
        Ok(u32::from_le_bytes(self.bytes(4)?.try_into()?))
    }
    /// The stretches of one page that are not as they were: where each begins, and what it holds.
    fn stretches(&mut self, mut each: impl FnMut(usize, &[u8]) -> Result<()>) -> Result<()> {
        for _ in 0..self.half()? {
            let (from, size) = (self.half()? * 8, self.half()? * 8);
            ensure!(from + size <= PAGE, "a round writes past the end of a page");
            each(from, self.bytes(size)?)?;
        }
        Ok(())
    }
}

/// Says that the copy of the disks is on this server's disk for good.
const SETTLED: &str = "settled";

/// The part of a round that says what was written to disks, as it stands there: disk, block, and what it holds.
fn disks_in(changes: &[u8]) -> Result<&[u8]> {
    let mut reads = Reads(changes);
    for _ in 0..reads.number()? {
        reads.number()?;
        reads.stretches(|_, _| Ok(()))?;
    }
    let count = reads.number()? as usize;
    reads.bytes(count.checked_mul(8 + PAGE).context("a round that is too large")?)
}

impl Shadow {
    /// The shadow of the visit in `folder`, which is made when it is not there, with its memory in `fast`.
    pub fn at(folder: &Path, fast: &Path, memory: u64, disks: &[u64]) -> Result<Self> {
        for one in [folder, fast] {
            std::fs::create_dir_all(one)?;
            std::fs::set_permissions(one, std::os::unix::fs::PermissionsExt::from_mode(0o700))?;
        }
        let layer = |(number, size): (usize, &u64)| -> Result<Layer> {
            Ok(Layer {
                holds: opened(&folder.join(format!("disk{number}")), *size)?,
                is: opened(&folder.join(format!("disk{number}.is")), size.div_ceil(PAGE as u64))?,
                size: *size,
            })
        };
        Ok(Self {
            folder: fast.to_owned(),
            slow: folder.to_owned(),
            log: OnceLock::new(),
            memory: opened(&fast.join("memory"), memory)?,
            size: memory,
            disks: disks.iter().enumerate().map(layer).collect::<Result<_>>()?,
        })
    }

    pub fn memory(&self) -> (&File, u64) {
        (&self.memory, self.size)
    }

    /// Lays memory while the machine is still here.
    pub fn lay_memory(&self, from: u64, holds: &[u8]) -> Result<()> {
        Ok(self.memory.write_all_at(holds, from)?)
    }

    /// Whether all of it is there. What lies in the server's memory is not, after the server was started again.
    pub fn is_there(folder: &Path) -> bool {
        folder.join("state").exists() && folder.join("memory").exists()
    }

    pub fn state(&self) -> Result<Vec<u8>> {
        std::fs::read(self.folder.join("state")).context("the machine's state is gone")
    }

    /// How long ago the machine was in that state.
    pub fn age(&self) -> Result<std::time::Duration> {
        // The round says it, also when ferry was killed since and has laid it once more.
        let last = ["round", "state"].iter().find_map(|name| std::fs::metadata(self.folder.join(name)).ok()).context("the machine's state is gone")?;
        Ok(last.modified()?.elapsed().unwrap_or_default())
    }

    pub fn lay_state(&self, state: &[u8]) -> Result<()> {
        // In one step: whoever comes after a ferry that was killed finds the old one or the new one.
        std::fs::write(self.folder.join("state.making"), state)?;
        Ok(std::fs::rename(self.folder.join("state.making"), self.folder.join("state"))?)
    }

    /// Lays what the machine has on a disk, or writes there before it leaves.
    pub fn write(&self, disk: usize, from: u64, holds: &[u8]) -> Result<()> {
        let layer = self.disks.get(disk).context("there is no such disk")?;
        ensure!(from + holds.len() as u64 <= layer.size, "a write past the end of a disk");
        Ok(layer.holds.write_all_at(holds, from)?)
    }

    /// The same for zeros, of which there may be many.
    pub fn zero(&self, disk: usize, from: u64, size: u64) -> Result<()> {
        let layer = self.disks.get(disk).context("there is no such disk")?;
        let size = size.min(layer.size.saturating_sub(from));
        if size == 0 {
            return Ok(());
        }
        // SAFETY: a plain system call on this file. Its size stays, and what is there becomes zeros.
        let done = unsafe {
            libc::fallocate(layer.holds.as_raw_fd(), libc::FALLOC_FL_PUNCH_HOLE | libc::FALLOC_FL_KEEP_SIZE, from as i64, size as i64)
        };
        ensure!(done == 0, "zeros are not laid: {}", std::io::Error::last_os_error());
        Ok(())
    }

    /// The pages of memory and the blocks of disks that a round changes.
    pub fn touched(changes: &[u8]) -> Result<(Vec<u32>, Vec<(u32, u32)>)> {
        let (mut reads, mut pages, mut blocks) = (Reads(changes), Vec::new(), Vec::new());
        for _ in 0..reads.number()? {
            pages.push(reads.number()?);
            reads.stretches(|_, _| Ok(()))?;
        }
        for _ in 0..reads.number()? {
            blocks.push((reads.number()?, reads.number()?));
            reads.bytes(PAGE)?;
        }
        Ok((pages, blocks))
    }

    /// One block as it is now.
    pub fn at_block(&self, disk: usize, number: u32) -> Result<[u8; PAGE]> {
        let mut block = [0; PAGE];
        self.disks[disk].holds.read_exact_at(&mut block, u64::from(number) * PAGE as u64)?;
        Ok(block)
    }

    pub fn read_disk(&self, disk: usize, from: u64, into: &mut [u8]) -> Result<()> {
        Ok(self.disks.get(disk).context("there is no such disk")?.holds.read_exact_at(into, from)?)
    }

    /// The whole of a disk in stretches of `part` bytes or many of them: from where, how much, and whether it may hold anything.
    /// Where nothing was ever laid, or zeros were, the file has nothing, and it need not be read to know that.
    pub fn stretches(&self, disk: usize, part: u64) -> Result<Vec<(u64, u64, bool)>> {
        let layer = self.disks.get(disk).context("there is no such disk")?;
        let seeks = |from: u64, what: libc::c_int| -> Result<Option<u64>> {
            // SAFETY: a plain system call on this file. Nobody uses the place it leaves the file at.
            match unsafe { libc::lseek(layer.holds.as_raw_fd(), from as i64, what) } {
                at if at >= 0 => Ok(Some(at as u64)),
                _ => match std::io::Error::last_os_error() {
                    // Nothing but emptiness from there on.
                    error if error.raw_os_error() == Some(libc::ENXIO) => Ok(None),
                    error => Err(error).context("a disk's copy does not say what it holds"),
                },
            }
        };
        let (mut stretches, mut at): (Vec<(u64, u64, bool)>, u64) = (Vec::new(), 0);
        while at < layer.size {
            let begins = seeks(at, libc::SEEK_DATA)?.map_or(layer.size, |data| data.min(layer.size) / part * part).max(at);
            if begins > at {
                stretches.push((at, begins - at, false));
            }
            if begins < layer.size {
                let ends = seeks(begins.max(seeks(begins, libc::SEEK_DATA)?.unwrap_or(begins)), libc::SEEK_HOLE)?.unwrap_or(layer.size);
                let ends = (ends.div_ceil(part) * part).clamp(begins + 1, layer.size);
                match stretches.last_mut() {
                    Some((_, size, true)) => *size += ends - begins,
                    _ => stretches.push((begins, ends - begins, true)),
                }
                at = ends;
            } else {
                at = begins;
            }
        }
        Ok(stretches)
    }

    /// One piece of a disk, shorter at the disk's end.
    pub fn piece(&self, disk: usize, piece: u64) -> Result<Vec<u8>> {
        let layer = self.disks.get(disk).context("there is no such disk")?;
        let from = piece * PIECE as u64;
        ensure!(from < layer.size, "there is no such piece");
        let mut holds = vec![0; (layer.size - from).min(PIECE as u64) as usize];
        layer.holds.read_exact_at(&mut holds, from)?;
        Ok(holds)
    }

    /// Begins to keep what the machine writes in the tab also for when the power goes.
    pub fn logs(&self) -> Result<()> {
        ensure!(self.log.set(Log::begins(&self.slow)?).is_ok(), "the log has begun already");
        Ok(())
    }

    /// Has the disks as they are now on this server's disk for good, before anybody hears of a round. From then on the machine
    /// can start from them, and not only from what it left behind.
    pub fn settles(&self) -> Result<()> {
        self.disks.iter().try_for_each(|layer| layer.holds.sync_data())?;
        crate::moving::record::write(&self.slow.join(SETTLED), b"")
    }

    /// Whether the machine's disks can be made again after this server was started anew.
    pub fn has_settled(slow: &Path) -> bool {
        slow.join(SETTLED).exists()
    }

    /// Makes the disks what they were at the last round that is whole in the log, and answers how many rounds it holds.
    pub fn from_log(&self) -> Result<u64> {
        Log::read(&self.slow, |says| {
            log::blocks(says, PAGE, |disk, block, holds| {
                let layer = self.disks.get(disk).context("the log writes to a disk that is none")?;
                let at = block * PAGE as u64;
                ensure!(at < layer.size, "the log writes past the end of a disk");
                Ok(layer.holds.write_all_at(&holds[..PAGE.min((layer.size - at) as usize)], at)?)
            })
        })
    }

    /// Takes one whole round. When this returns, the shadow is what the machine was at its end, whatever happens next, and what
    /// it wrote to its disks outlasts the server's power. `ended` says how the machine switched itself off in this round, if it did.
    pub fn round(&self, changes: &[u8], ended: Option<End>) -> Result<()> {
        // Read through before any of it counts.
        self.each(changes, false)?;
        let written = disks_in(changes)?;
        if !written.is_empty()
            && let Some(log) = self.log.get()
        {
            log.keeps(written, || self.disks.iter().map(|layer| Ok(layer.holds.try_clone()?)).collect())?;
        }
        std::fs::write(self.folder.join("round.making"), changes)?;
        let name = ROUNDS.iter().find(|(_, how)| *how == ended).map_or("round", |(name, _)| *name);
        std::fs::rename(self.folder.join("round.making"), self.folder.join(name))?;
        self.each(changes, true)
    }

    /// Lays the last whole round once more: ferry may have been killed while it did. Answers how the machine switched itself off
    /// in it, if it did.
    pub fn mend(&self) -> Result<Option<End>> {
        for (name, ended) in ROUNDS {
            match std::fs::read(self.folder.join(name)) {
                Ok(changes) => return self.each(&changes, true).map(|()| ended),
                Err(error) if error.kind() == std::io::ErrorKind::NotFound => {}
                Err(error) => return Err(error.into()),
            }
        }
        Ok(None)
    }

    fn each(&self, changes: &[u8], lays: bool) -> Result<()> {
        let mut reads = Reads(changes);
        for _ in 0..reads.number()? {
            let at = u64::from(reads.number()?) * PAGE as u64;
            ensure!(at < self.size, "a round writes past the end of the memory");
            reads.stretches(|from, holds| {
                if lays {
                    self.memory.write_all_at(holds, at + from as u64)?;
                }
                Ok(())
            })?;
        }
        for _ in 0..reads.number()? {
            let (disk, block) = (reads.number()? as usize, u64::from(reads.number()?));
            let layer = self.disks.get(disk).context("a round writes to a disk that is none")?;
            let holds = reads.bytes(PAGE)?;
            let at = block * PAGE as u64;
            ensure!(at < layer.size, "a round writes past the end of a disk");
            if lays {
                layer.holds.write_all_at(&holds[..PAGE.min((layer.size - at) as usize)], at)?;
                layer.is.write_all_at(&[AWAY], block)?;
            }
        }
        let size = reads.number()? as usize;
        ensure!((12..16 << 20).contains(&size), "a state of {size} bytes");
        let mut state = if lays { std::fs::read(self.folder.join("state")).unwrap_or_default() } else { Vec::new() };
        state.resize(size.next_multiple_of(PAGE), 0);
        for at in (0..state.len()).step_by(PAGE) {
            reads.stretches(|from, holds| {
                state[at + from..at + from + holds.len()].copy_from_slice(holds);
                Ok(())
            })?;
        }
        if !reads.0.is_empty() {
            bail!("a round holds more than it says");
        }
        if lays {
            state.truncate(size);
            self.lay_state(&state)?;
        }
        Ok(())
    }

    /// Hands on every block the machine wrote in the tab, for its own disk.
    pub fn away(&self, disk: usize, mut take: impl FnMut(u64, &[u8]) -> Result<()>) -> Result<u64> {
        let layer = &self.disks[disk];
        let (mut is, mut holds, mut bytes) = (vec![0; 1 << 16], vec![0; PIECE], 0);
        let blocks = layer.size.div_ceil(PAGE as u64);
        for from in (0..blocks).step_by(is.len()) {
            let some = &mut is[..(blocks - from).min(1 << 16) as usize];
            layer.is.read_exact_at(some, from)?;
            let mut at = 0;
            while at < some.len() {
                if some[at] != AWAY {
                    at += 1;
                    continue;
                }
                let run = some[at..].iter().take(PIECE / PAGE).take_while(|is| **is == AWAY).count();
                let place = (from + at as u64) * PAGE as u64;
                let size = ((run * PAGE) as u64).min(layer.size - place) as usize;
                layer.holds.read_exact_at(&mut holds[..size], place)?;
                take(place, &holds[..size])?;
                (at, bytes) = (at + run, bytes + size as u64);
            }
        }
        Ok(bytes)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn round(pages: &[(u32, u16, &[u8])], blocks: &[(u32, u32, u8)], state: &[u8]) -> Vec<u8> {
        let mut made = (pages.len() as u32).to_le_bytes().to_vec();
        for (page, from, holds) in pages {
            made.extend(page.to_le_bytes());
            made.extend([1u16, *from, holds.len() as u16 / 8].map(u16::to_le_bytes).concat());
            made.extend(*holds);
        }
        made.extend((blocks.len() as u32).to_le_bytes());
        for (disk, block, byte) in blocks {
            made.extend([disk.to_le_bytes(), block.to_le_bytes()].concat());
            made.extend([*byte; PAGE]);
        }
        made.extend((state.len() as u32).to_le_bytes());
        let mut state = state.to_vec();
        state.resize(state.len().next_multiple_of(PAGE), 0);
        for page in state.chunks(PAGE) {
            made.extend([1u16, 0, (PAGE / 8) as u16].map(u16::to_le_bytes).concat());
            made.extend(page);
        }
        made
    }

    fn shadow(folder: &Path) -> Shadow {
        let shadow = Shadow::at(&folder.join("slow"), &folder.join("fast"), 8 * PAGE as u64, &[40 * PAGE as u64]).unwrap();
        for piece in 0..3u64 {
            let from = piece * PIECE as u64;
            shadow.write(0, from, &vec![100 + piece as u8; (40 * PAGE as u64 - from).min(PIECE as u64) as usize]).unwrap();
        }
        shadow
    }

    fn page(of: &Shadow, page: u64) -> Vec<u8> {
        let mut holds = vec![0; PAGE];
        of.memory.read_exact_at(&mut holds, page * PAGE as u64).unwrap();
        holds
    }

    #[test]
    fn a_disk_is_its_copy_with_what_was_written_since() {
        let folder = tempfile::tempdir().unwrap();
        let shadow = shadow(folder.path());
        shadow.write(0, 17 * PAGE as u64 + 512, &[1; 1024]).unwrap();
        shadow.round(&round(&[], &[(0, 18, 2)], &[0; 20]), None).unwrap();
        let piece = shadow.piece(0, 1).unwrap();
        assert_eq!((piece[0], piece[PAGE + 511], piece[PAGE + 512], piece[PAGE + 1535], piece[PAGE + 1536]), (101, 101, 1, 1, 101));
        assert_eq!((piece[2 * PAGE], piece[3 * PAGE]), (2, 101));
        assert_eq!(shadow.piece(0, 2).unwrap().len(), 8 * PAGE);
        assert!(shadow.piece(0, 3).is_err());
        // Only what it wrote away has to go to its own disk.
        let mut came = Vec::new();
        shadow.away(0, |at, holds| Ok(came.push((at, holds.len(), holds[0])))).unwrap();
        assert_eq!(came, [(18 * PAGE as u64, PAGE, 2)]);
    }

    #[test]
    fn after_a_power_cut_the_disks_are_those_of_the_last_round_that_is_whole() {
        let folder = tempfile::tempdir().unwrap();
        let shadow = shadow(folder.path());
        shadow.logs().unwrap();
        assert!(!Shadow::has_settled(&folder.path().join("slow")));
        shadow.settles().unwrap();
        assert!(Shadow::has_settled(&folder.path().join("slow")));
        shadow.round(&round(&[(1, 0, &[9; 8])], &[(0, 3, 1), (0, 4, 1)], &[0; 20]), None).unwrap();
        shadow.round(&round(&[(1, 0, &[8; 8])], &[], &[0; 20]), None).unwrap();
        shadow.round(&round(&[], &[(0, 4, 2), (0, 39, 2)], &[0; 20]), None).unwrap();
        // The copy itself had only some of that on the disk, and the server's memory is gone.
        shadow.write(0, 3 * PAGE as u64, &vec![100; PAGE]).unwrap();
        shadow.write(0, 39 * PAGE as u64, &vec![102; PAGE]).unwrap();
        drop(shadow);
        std::fs::remove_dir_all(folder.path().join("fast")).unwrap();
        assert!(!Shadow::is_there(&folder.path().join("fast")));
        let again = Shadow::at(&folder.path().join("slow"), &folder.path().join("fast"), 8 * PAGE as u64, &[40 * PAGE as u64]).unwrap();
        assert_eq!(again.from_log().unwrap(), 2);
        assert_eq!([2, 3, 4, 39].map(|block| again.at_block(0, block).unwrap()[0]), [100, 1, 2, 2]);
    }

    #[test]
    fn zeros_reach_as_far_as_they_were_written() {
        let folder = tempfile::tempdir().unwrap();
        let shadow = shadow(folder.path());
        shadow.write(0, 0, &[9; 4 * PAGE]).unwrap();
        shadow.zero(0, 512, 2 * PAGE as u64).unwrap();
        shadow.zero(0, 39 * PAGE as u64, 1 << 40).unwrap();
        let piece = shadow.piece(0, 0).unwrap();
        assert_eq!((piece[511], piece[512], piece[PAGE], piece[2 * PAGE + 511], piece[2 * PAGE + 512], piece[4 * PAGE]), (9, 0, 0, 0, 9, 100));
        assert_eq!(shadow.piece(0, 2).unwrap()[7 * PAGE - 1..7 * PAGE + 1], [102, 0]);
    }

    #[test]
    fn a_round_that_is_not_whole_changes_nothing() {
        let folder = tempfile::tempdir().unwrap();
        let shadow = shadow(folder.path());
        shadow.round(&round(&[(3, 1, &[5; 16])], &[(0, 1, 6)], &[7; 5000]), None).unwrap();
        let whole = round(&[(3, 1, &[8; 16]), (4, 0, &[8; 8])], &[(0, 1, 9)], &[9; 5000]);
        for end in [0, 3, 30, whole.len() / 2, whole.len() - 1] {
            assert!(shadow.round(&whole[..end], None).is_err());
        }
        for bad in [round(&[(8, 0, &[1; 8])], &[], &[0; 20]), round(&[(0, 511, &[1; 16])], &[], &[0; 20]), round(&[], &[(1, 0, 0)], &[0; 20]), round(&[], &[(0, 40, 0)], &[0; 20])] {
            assert!(shadow.round(&bad, None).is_err(), "it was laid past an end");
        }
        assert_eq!(page(&shadow, 3)[..32], [[0; 8], [5; 8], [5; 8], [0; 8]].concat());
        assert_eq!((page(&shadow, 4)[0], shadow.piece(0, 0).unwrap()[PAGE], shadow.state().unwrap()), (0, 6, vec![7; 5000]));
    }

    #[test]
    fn a_ferry_that_was_killed_goes_on_from_the_last_whole_round() {
        let folder = tempfile::tempdir().unwrap();
        let one = round(&[(3, 0, &[5; 8])], &[(0, 1, 6)], &[7; 5000]);
        shadow(folder.path()).round(&one, None).unwrap();
        // Killed after the next was written down and before it was laid, and once while the one after that was written.
        std::fs::write(folder.path().join("fast/round"), round(&[(3, 0, &[1; 8])], &[(0, 1, 2)], &[3; 9000])).unwrap();
        std::fs::write(folder.path().join("fast/round.making"), &one[..50]).unwrap();
        std::fs::write(folder.path().join("fast/state.making"), [1; 9]).unwrap();
        let since = std::time::SystemTime::now() - std::time::Duration::from_secs(50);
        File::options().write(true).open(folder.path().join("fast/round")).unwrap().set_modified(since).unwrap();
        let again = shadow(folder.path());
        again.mend().unwrap();
        again.mend().unwrap();
        assert!((50..60).contains(&again.age().unwrap().as_secs()), "it is as old as its last round");
        assert_eq!((page(&again, 3)[0], again.piece(0, 0).unwrap()[PAGE], again.state().unwrap()), (1, 2, vec![3; 9000]));
    }

    #[test]
    fn how_the_machine_ended_is_known_with_its_last_round() {
        for ended in [End::SwitchedOff, End::StartsAnew] {
            let folder = tempfile::tempdir().unwrap();
            let one = shadow(folder.path());
            assert_eq!(one.mend().unwrap(), None, "no round has come");
            one.round(&round(&[(3, 0, &[5; 8])], &[(0, 1, 6)], &[7; 5000]), None).unwrap();
            assert_eq!(one.mend().unwrap(), None);
            let last = round(&[(3, 0, &[1; 8])], &[(0, 1, 2)], &[3; 9000]);
            assert!(one.round(&last[..last.len() - 1], Some(ended)).is_err());
            assert_eq!(one.mend().unwrap(), None, "a round that is cut says nothing");
            one.round(&last, Some(ended)).unwrap();
            // Killed right after that, before anybody has noted it.
            let again = shadow(folder.path());
            assert_eq!((again.mend().unwrap(), again.mend().unwrap()), (Some(ended), Some(ended)));
            assert_eq!((page(&again, 3)[0], again.piece(0, 0).unwrap()[PAGE], again.state().unwrap()), (1, 2, vec![3; 9000]));
        }
    }

    #[test]
    fn a_disk_says_where_it_is_empty() {
        let folder = std::env::temp_dir().join(format!("ferry-stretches-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&folder);
        let (part, size) = (1 << 20, (100 << 20) + 4096);
        let shadow = Shadow::at(&folder, &folder.join("fast"), PAGE as u64, &[size]).unwrap();
        assert_eq!(shadow.stretches(0, part).unwrap(), [(0, size, false)]);
        for at in [(5 << 20) + 4096, (6 << 20) + 8192, 40 << 20, size - 4096] {
            shadow.write(0, at, &[7; 4096]).unwrap();
        }
        shadow.write(0, 60 << 20, &vec![7; 3 << 20]).unwrap();
        shadow.zero(0, 60 << 20, 3 << 20).unwrap();
        let stretches = shadow.stretches(0, part).unwrap();
        // All of it, in its order, and nothing twice.
        assert_eq!(stretches.iter().fold(0, |at, (from, some, _)| if *from == at { at + some } else { u64::MAX / 2 }), size);
        let mut holds = vec![0; part as usize];
        for (from, some, holding) in &stretches {
            for at in (*from..from + some).step_by(part as usize) {
                let one = &mut holds[..(size - at).min(part) as usize];
                shadow.read_disk(0, at, one).unwrap();
                assert!(*holding || one.iter().all(|byte| *byte == 0), "what is said to be empty holds something at {at}");
            }
        }
        assert!(stretches.iter().filter(|(_, _, holding)| *holding).map(|(_, some, _)| some).sum::<u64>() < 10 << 20, "{stretches:?}");
        std::fs::remove_dir_all(&folder).unwrap();
    }
}
