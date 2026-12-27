//! The machine as its server has it while it is away in a tab: as it was at the last complete round.
//!
//! It lies in files, so that a ferry that is killed finds it again: the memory and the state in the server's memory, what
//! was written to the disks on its disk. A round is first written down whole, under another name, and gets its own name in
//! one step. Only then is it laid, and laying it once more changes nothing. So whatever ends in between, the files are those
//! of one complete round.

use std::fs::File;
use std::os::fd::AsRawFd as _;
use std::os::unix::fs::FileExt as _;
use std::path::{Path, PathBuf};
use std::sync::Mutex;

use anyhow::{Context as _, Result, bail, ensure};

pub const PAGE: usize = 4096;
/// How much of a disk is asked for and given at once.
pub const PIECE: usize = 64 << 10;

/// Whatever a disk's old content is read from.
pub type Base = Box<dyn FnMut(u64, &mut [u8]) -> Result<()> + Send>;

/// What a block of a disk holds.
const AS_COPIED: u8 = 0;
/// The machine wrote it before it left. Its own disk has this as well.
const WRITTEN: u8 = 1;
/// It wrote it in the tab. Its own disk has to get this when it comes home.
const AWAY: u8 = 2;

struct Layer {
    holds: File,
    /// One byte for each block.
    is: File,
    size: u64,
    base: Mutex<Option<Base>>,
}

/// The machine's memory, disks and state.
pub struct Shadow {
    folder: PathBuf,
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
                base: Mutex::new(None),
            })
        };
        Ok(Self {
            folder: fast.to_owned(),
            memory: opened(&fast.join("memory"), memory)?,
            size: memory,
            disks: disks.iter().enumerate().map(layer).collect::<Result<_>>()?,
        })
    }

    /// What the disk was copied to when the visit began.
    pub fn base(&self, disk: usize, base: Base) {
        *self.disks[disk].base.lock().unwrap_or_else(std::sync::PoisonError::into_inner) = Some(base);
    }

    pub fn memory(&self) -> (&File, u64) {
        (&self.memory, self.size)
    }

    /// Lays memory while the machine is still here.
    pub fn lay_memory(&self, from: u64, holds: &[u8]) -> Result<()> {
        Ok(self.memory.write_all_at(holds, from)?)
    }

    pub fn state(&self) -> Result<Vec<u8>> {
        std::fs::read(self.folder.join("state")).context("the machine's state is gone")
    }

    pub fn lay_state(&self, state: &[u8]) -> Result<()> {
        Ok(std::fs::write(self.folder.join("state"), state)?)
    }

    /// Lays what the machine writes to a disk before it leaves.
    pub fn write(&self, disk: usize, from: u64, holds: &[u8]) -> Result<()> {
        let layer = self.disks.get(disk).context("there is no such disk")?;
        ensure!(from + holds.len() as u64 <= layer.size, "a write past the end of a disk");
        let mut block = [0; PAGE];
        let mut done = 0;
        while done < holds.len() {
            let at = from + done as u64;
            let (number, begin) = (at / PAGE as u64, (at % PAGE as u64) as usize);
            let some = (PAGE - begin).min(holds.len() - done);
            if some < PAGE {
                self.block(layer, number, &mut block)?;
            }
            block[begin..begin + some].copy_from_slice(&holds[done..done + some]);
            layer.holds.write_all_at(&block, number * PAGE as u64)?;
            layer.is.write_all_at(&[WRITTEN], number)?;
            done += some;
        }
        Ok(())
    }

    /// The same for zeros, of which there may be many.
    pub fn zero(&self, disk: usize, from: u64, size: u64) -> Result<()> {
        let layer = self.disks.get(disk).context("there is no such disk")?;
        let (page, end) = (PAGE as u64, (from + size).min(layer.size));
        let (first, last) = (from.next_multiple_of(page).min(end), if end == layer.size { end } else { end / page * page });
        if first >= last {
            return self.write(disk, from, &vec![0; (end - from) as usize]);
        }
        self.write(disk, from, &vec![0; (first - from) as usize])?;
        // SAFETY: a plain system call on this file. Where it keeps the size, what is there becomes zeros.
        let done = unsafe {
            libc::fallocate(layer.holds.as_raw_fd(), libc::FALLOC_FL_PUNCH_HOLE | libc::FALLOC_FL_KEEP_SIZE, first as i64, (last - first) as i64)
        };
        ensure!(done == 0, "zeros are not laid: {}", std::io::Error::last_os_error());
        for at in (first / page..last.div_ceil(page)).step_by(1 << 16) {
            layer.is.write_all_at(&vec![WRITTEN; (last.div_ceil(page) - at).min(1 << 16) as usize], at)?;
        }
        if last < end { self.write(disk, last, &vec![0; (end - last) as usize]) } else { Ok(()) }
    }

    /// Somebody wrote there on the machine's own disk while the machine was away. It has to get back what it had.
    pub fn undo(&self, disk: usize, from: u64, size: u64) -> Result<()> {
        let layer = self.disks.get(disk).context("there is no such disk")?;
        let mut block = [0; PAGE];
        for number in from / PAGE as u64..(from + size).min(layer.size).div_ceil(PAGE as u64) {
            let mut is = [0];
            layer.is.read_exact_at(&mut is, number)?;
            if is[0] != AWAY {
                self.block(layer, number, &mut block)?;
                layer.holds.write_all_at(&block, number * PAGE as u64)?;
                layer.is.write_all_at(&[AWAY], number)?;
            }
        }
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
        self.block(&self.disks[disk], number.into(), &mut block)?;
        Ok(block)
    }

    fn block(&self, layer: &Layer, number: u64, into: &mut [u8; PAGE]) -> Result<()> {
        let mut is = [0];
        layer.is.read_exact_at(&mut is, number)?;
        if is[0] == AS_COPIED {
            let mut base = layer.base.lock().unwrap_or_else(std::sync::PoisonError::into_inner);
            return base.as_mut().context("the disk's copy is gone")?(number * PAGE as u64, into);
        }
        Ok(layer.holds.read_exact_at(into, number * PAGE as u64)?)
    }

    /// One piece of a disk, shorter at the disk's end.
    pub fn piece(&self, disk: usize, piece: u64) -> Result<Vec<u8>> {
        let layer = self.disks.get(disk).context("there is no such disk")?;
        let from = piece * PIECE as u64;
        ensure!(from < layer.size, "there is no such piece");
        let size = (layer.size - from).min(PIECE as u64) as usize;
        let mut is = vec![0; size.div_ceil(PAGE)];
        layer.is.read_exact_at(&mut is, from / PAGE as u64)?;
        let mut holds = vec![0; size];
        if is.contains(&AS_COPIED) {
            let mut base = layer.base.lock().unwrap_or_else(std::sync::PoisonError::into_inner);
            base.as_mut().context("the disk's copy is gone")?(from, &mut holds)?;
        }
        for (block, into) in is.iter().zip((0..size).step_by(PAGE)) {
            if *block != AS_COPIED {
                let end = (into + PAGE).min(size);
                layer.holds.read_exact_at(&mut holds[into..end], from + into as u64)?;
            }
        }
        Ok(holds)
    }

    /// Takes one whole round. When this returns, the shadow is what the machine was at its end, whatever happens next.
    pub fn round(&self, changes: &[u8]) -> Result<()> {
        // Read through before any of it counts.
        self.each(changes, false)?;
        std::fs::write(self.folder.join("round.making"), changes)?;
        std::fs::rename(self.folder.join("round.making"), self.folder.join("round"))?;
        self.each(changes, true)
    }

    /// Lays the last whole round once more: ferry may have been killed while it did.
    pub fn mend(&self) -> Result<()> {
        match std::fs::read(self.folder.join("round")) {
            Ok(changes) => self.each(&changes, true),
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => Ok(()),
            Err(error) => Err(error.into()),
        }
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
        shadow.base(0, Box::new(|from, into| Ok(into.fill(100 + (from / PIECE as u64) as u8))));
        shadow
    }

    fn page(of: &Shadow, page: u64) -> Vec<u8> {
        let mut holds = vec![0; PAGE];
        of.memory.read_exact_at(&mut holds, page * PAGE as u64).unwrap();
        holds
    }

    #[test]
    fn a_disk_is_its_copy_under_what_was_written_since() {
        let folder = tempfile::tempdir().unwrap();
        let shadow = shadow(folder.path());
        shadow.write(0, 17 * PAGE as u64 + 512, &[1; 1024]).unwrap();
        shadow.round(&round(&[], &[(0, 18, 2)], &[0; 20])).unwrap();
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
    fn zeros_reach_as_far_as_they_were_written_and_a_stranger_s_writes_are_undone() {
        let folder = tempfile::tempdir().unwrap();
        let shadow = shadow(folder.path());
        shadow.write(0, 0, &[9; 4 * PAGE]).unwrap();
        shadow.zero(0, 512, 2 * PAGE as u64).unwrap();
        shadow.zero(0, 39 * PAGE as u64, 1 << 40).unwrap();
        let piece = shadow.piece(0, 0).unwrap();
        assert_eq!((piece[511], piece[512], piece[PAGE], piece[2 * PAGE + 511], piece[2 * PAGE + 512], piece[4 * PAGE]), (9, 0, 0, 0, 9, 100));
        assert_eq!(shadow.piece(0, 2).unwrap()[7 * PAGE - 1..7 * PAGE + 1], [102, 0]);
        shadow.undo(0, 4 * PAGE as u64 + 1, 1).unwrap();
        let mut came = Vec::new();
        shadow.away(0, |at, holds| Ok(came.push((at, holds.len(), holds[0])))).unwrap();
        assert_eq!(came, [(4 * PAGE as u64, PAGE, 100)]);
    }

    #[test]
    fn a_round_that_is_not_whole_changes_nothing() {
        let folder = tempfile::tempdir().unwrap();
        let shadow = shadow(folder.path());
        shadow.round(&round(&[(3, 1, &[5; 16])], &[(0, 1, 6)], &[7; 5000])).unwrap();
        let whole = round(&[(3, 1, &[8; 16]), (4, 0, &[8; 8])], &[(0, 1, 9)], &[9; 5000]);
        for end in [0, 3, 30, whole.len() / 2, whole.len() - 1] {
            assert!(shadow.round(&whole[..end]).is_err());
        }
        for bad in [round(&[(8, 0, &[1; 8])], &[], &[0; 20]), round(&[(0, 511, &[1; 16])], &[], &[0; 20]), round(&[], &[(1, 0, 0)], &[0; 20]), round(&[], &[(0, 40, 0)], &[0; 20])] {
            assert!(shadow.round(&bad).is_err(), "it was laid past an end");
        }
        assert_eq!(page(&shadow, 3)[..32], [[0; 8], [5; 8], [5; 8], [0; 8]].concat());
        assert_eq!((page(&shadow, 4)[0], shadow.piece(0, 0).unwrap()[PAGE], shadow.state().unwrap()), (0, 6, vec![7; 5000]));
    }

    #[test]
    fn a_ferry_that_was_killed_goes_on_from_the_last_whole_round() {
        let folder = tempfile::tempdir().unwrap();
        let one = round(&[(3, 0, &[5; 8])], &[(0, 1, 6)], &[7; 5000]);
        shadow(folder.path()).round(&one).unwrap();
        // Killed after the next was written down and before it was laid, and once while the one after that was written.
        std::fs::write(folder.path().join("fast/round"), round(&[(3, 0, &[1; 8])], &[(0, 1, 2)], &[3; 9000])).unwrap();
        std::fs::write(folder.path().join("fast/round.making"), &one[..50]).unwrap();
        let again = shadow(folder.path());
        again.mend().unwrap();
        again.mend().unwrap();
        assert_eq!((page(&again, 3)[0], again.piece(0, 0).unwrap()[PAGE], again.state().unwrap()), (1, 2, vec![3; 9000]));
    }
}
