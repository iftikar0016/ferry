//! A machine's memory, through virtax's kernel module.
//!
//! The structures and numbers are the module's own interface (`worker/kernel/zig/abi.zig`, version 2), which virtax
//! gives out under the MIT licence so that others may build on it.

use std::fs::{File, OpenOptions};
use std::os::fd::AsRawFd as _;

use anyhow::{Context as _, Result, bail, ensure};
use sha2::Digest as _;

const DEVICE: &str = "/dev/virtax-control";
/// The module's pages.
pub const PAGE: usize = 4096;

type Name = [u8; 64];

#[repr(C)]
struct Read {
    region: Name,
    from: u64,
    size: u64,
    buffer: u64,
    zeros: u64,
    capacity: u64,
    count: u64,
    failure: u32,
    reserved: u32,
}

#[repr(C)]
struct Write {
    region: Name,
    from: u64,
    size: u64,
    buffer: u64,
    written: u64,
    failure: u32,
    reserved: u32,
}

#[repr(C)]
struct Written {
    region: Name,
    runs: u64,
    capacity: u64,
    count: u64,
    from: u64,
    next: u64,
    failure: u32,
    reserved: u32,
}

#[repr(C)]
#[derive(Clone, Copy)]
struct Listed {
    region: Name,
    own: Name,
    memory: Name,
    size: u64,
    held: u64,
    away: u64,
    taken: u32,
    mapped: u32,
}

#[repr(C)]
struct Regions {
    entries: u64,
    capacity: u64,
    from: u64,
    count: u64,
    total: u64,
}

#[repr(C)]
#[derive(Clone, Copy, Default)]
struct Pages {
    from: u64,
    size: u64,
}

#[repr(C)]
struct Import {
    layer: Name,
    from: [u8; 4096],
    failure: u32,
    reserved: u32,
}

#[repr(C)]
struct Create {
    size: u64,
    depth: u32,
    failure: u32,
    over: [Name; LAYERS],
    own: Name,
    missing: Name,
    region: Name,
    region_size: u64,
    region_depth: u32,
    reserved: u32,
    chain: [[u8; 72]; LAYERS],
}

#[repr(C)]
struct Map {
    region: Name,
    into: Name,
    at: u64,
    failure: u32,
    reserved: u32,
}

#[repr(C)]
struct Named {
    name: Name,
    failure: u32,
    reserved: u32,
}

#[repr(C)]
struct Holds {
    layer: Name,
    runs: u64,
    capacity: u64,
    count: u64,
    failure: u32,
    reserved: u32,
}

const LAYERS: usize = 64;
/// How much is compared at once.
const PART: usize = 4 << 20;

nix::ioctl_readwrite!(import_layer, b'x', 1, Import);
nix::ioctl_readwrite!(create_region, b'x', 2, Create);
nix::ioctl_readwrite!(map_region, b'x', 4, Map);
nix::ioctl_readwrite!(written_pages, b'x', 6, Written);
nix::ioctl_readwrite!(holds_layer, b'x', 8, Holds);
nix::ioctl_readwrite!(remove_region, b'x', 9, Named);
nix::ioctl_readwrite!(forget_layer, b'x', 10, Named);
nix::ioctl_readwrite!(read_pages, b'x', 14, Read);
nix::ioctl_readwrite!(write_pages, b'x', 15, Write);
nix::ioctl_readwrite!(list_regions, b'x', 16, Regions);

fn named(text: &str) -> Result<Name> {
    let mut name = [0; 64];
    ensure!(!text.is_empty() && text.len() < name.len(), "{text:?} is no name for the module");
    name[..text.len()].copy_from_slice(text.as_bytes());
    Ok(name)
}

fn device() -> Result<File> {
    OpenOptions::new()
        .read(true)
        .write(true)
        .open(DEVICE)
        .with_context(|| format!("cannot open {DEVICE}: ferry runs as root on a virtax worker"))
}

/// Every region the module has.
fn listed(module: &File) -> Result<Vec<Listed>> {
    let mut found: Vec<Listed> = Vec::new();
    let mut from = 0;
    loop {
        // SAFETY: a Listed is plain numbers and bytes, for which zeros are a value.
        let mut entries: Vec<Listed> = vec![unsafe { std::mem::zeroed() }; 512];
        let mut asked = Regions {
            entries: entries.as_mut_ptr() as u64,
            capacity: entries.len() as u64,
            from,
            count: 0,
            total: 0,
        };
        // SAFETY: the module writes at most `capacity` entries where `entries` points, which outlives the call.
        unsafe { list_regions(module.as_raw_fd(), &mut asked) }
            .context("virtax's kernel module does not list its regions")?;
        let count = usize::try_from(asked.count)?.min(entries.len());
        found.extend_from_slice(&entries[..count]);
        from += asked.count;
        if asked.count == 0 || from >= asked.total {
            return Ok(found);
        }
    }
}

/// Removes the memories a ferry that was killed left in the module.
fn mend(module: &File) -> Result<()> {
    for entry in listed(module)? {
        let name = std::str::from_utf8(text(&entry.memory)).unwrap_or_default();
        let of = name.strip_prefix("ferry-").and_then(|pid| pid.parse::<u32>().ok());
        if of.is_some_and(|pid| !std::path::Path::new(&format!("/proc/{pid}")).exists()) {
            let mut asked = Named { name: entry.region, failure: 0, reserved: 0 };
            // SAFETY: the module reads and writes the structure alone, which outlives the call.
            let _ = unsafe { remove_region(module.as_raw_fd(), &mut asked) };
            forget(module, named(&format!("{name}-below"))?);
        }
    }
    Ok(())
}

/// A memory of ferry's own, laid over a file: a page nobody has written is read from there when it is first touched.
/// It is removed with this.
pub struct Over {
    memory: Memory,
    name: String,
    layer: Name,
}

impl Over {
    /// Makes one of `size` bytes called `name`.
    ///
    /// # Errors
    ///
    /// When the module refuses.
    pub fn new(name: &str, file: &std::path::Path, size: u64) -> Result<Self> {
        let (module, layer) = (device()?, named(&format!("{name}-below"))?);
        mend(&module)?;
        let mut asked = Box::new(Import { layer, from: [0; 4096], failure: 0, reserved: 0 });
        let path = file.as_os_str().as_encoded_bytes();
        ensure!(path.len() < asked.from.len(), "the path is too long");
        asked.from[..path.len()].copy_from_slice(path);
        // SAFETY: the module reads and writes the structure alone, which outlives the call.
        unsafe { import_layer(module.as_raw_fd(), &mut *asked) }.context("the module does not take the file")?;
        ensure!(asked.failure == 0, "the module does not take the file: failure {}", asked.failure);

        let mut asked = Box::new(Create {
            size,
            depth: 1,
            failure: 0,
            over: [[0; 64]; LAYERS],
            own: named(&format!("{name}-own"))?,
            missing: [0; 64],
            region: [0; 64],
            region_size: 0,
            region_depth: 0,
            reserved: 0,
            chain: [[0; 72]; LAYERS],
        });
        asked.over[0] = layer;
        // SAFETY: as above.
        let made = unsafe { create_region(module.as_raw_fd(), &mut *asked) };
        if made.is_err() || asked.failure != 0 {
            forget(&module, layer);
            bail!("the module makes no memory over the file: {made:?}, failure {}", asked.failure);
        }
        let over = Self {
            memory: Memory { module, region: asked.region, size },
            name: name.to_owned(),
            layer,
        };
        let mut asked = Map { region: over.memory.region, into: named(name)?, at: 0, failure: 0, reserved: 0 };
        // SAFETY: as above.
        unsafe { map_region(over.memory.module.as_raw_fd(), &mut asked) }.context("the module does not name the memory")?;
        ensure!(asked.failure == 0, "the module does not name the memory: failure {}", asked.failure);
        Ok(over)
    }

    /// What a monitor calls it.
    #[must_use]
    pub fn name(&self) -> &str {
        &self.name
    }

    #[must_use]
    pub fn memory(&self) -> &Memory {
        &self.memory
    }

    /// Where it holds pages of its own: everything that was written since it was made. All else is as in the file.
    ///
    /// # Errors
    ///
    /// When the module refuses.
    pub fn changed(&self) -> Result<Vec<(u64, u64)>> {
        let most = usize::try_from(self.memory.size / PAGE as u64 / 2 + 1)?;
        let mut runs = vec![Pages::default(); most];
        let mut asked = Holds {
            layer: named(&format!("{}-own", self.name))?,
            runs: runs.as_mut_ptr() as u64,
            capacity: most as u64,
            count: 0,
            failure: 0,
            reserved: 0,
        };
        // SAFETY: the module writes at most `capacity` runs where `runs` points, which outlives the call.
        unsafe { holds_layer(self.memory.module.as_raw_fd(), &mut asked) }
            .context("the module does not say what the machine wrote")?;
        ensure!(asked.failure == 0, "the module does not say what the machine wrote: failure {}", asked.failure);
        runs.truncate(usize::try_from(asked.count)?);
        Ok(runs.into_iter().map(|run| (run.from, run.size)).collect())
    }
}

fn forget(module: &File, name: Name) {
    let mut asked = Named { name, failure: 0, reserved: 0 };
    // SAFETY: the module reads and writes the structure alone, which outlives the call.
    let _ = unsafe { forget_layer(module.as_raw_fd(), &mut asked) };
}

impl Drop for Over {
    fn drop(&mut self) {
        // A monitor that was just ended lets go of the memory a moment later.
        for _ in 0..500 {
            let mut asked = Named { name: self.memory.region, failure: 0, reserved: 0 };
            // SAFETY: as above.
            let done = unsafe { remove_region(self.memory.module.as_raw_fd(), &mut asked) };
            if done.is_err() || asked.failure != 7 {
                break;
            }
            std::thread::sleep(std::time::Duration::from_millis(10));
        }
        forget(&self.memory.module, self.layer);
    }
}

/// The memory of one machine that nothing runs in.
pub struct Memory {
    module: File,
    region: Name,
    size: u64,
}

fn text(name: &Name) -> &[u8] {
    name.split(|byte| *byte == 0).next().unwrap_or_default()
}

/// What a refusal of the module means (`Failure` in its interface).
fn refused(failure: u32) -> &'static str {
    match failure {
        2 => "it has no such region any more",
        7 => "a monitor has the region in use",
        10 => "there is no room for more memory",
        _ => "it refuses",
    }
}

impl Memory {
    /// The memory the worker calls `name`.
    ///
    /// # Errors
    ///
    /// When the module is not there, or the memory is made of several regions, which ferry cannot carry.
    pub fn of(name: &str) -> Result<Self> {
        let module = device()?;
        let found: Vec<Listed> =
            listed(&module)?.into_iter().filter(|entry| text(&entry.memory) == name.as_bytes()).collect();
        match found[..] {
            [one] => Ok(Self { module, region: one.region, size: one.size }),
            [] => bail!("virtax's kernel module has no memory called {name}"),
            _ => bail!("the memory {name} is made of {} regions; ferry carries one", found.len()),
        }
    }

    /// Its size in bytes.
    #[must_use]
    pub fn size(&self) -> u64 {
        self.size
    }

    /// Reads whole pages from `from` on. Pages that were never written read as zeros.
    ///
    /// # Errors
    ///
    /// When the module refuses.
    pub fn read(&self, from: u64, into: &mut [u8]) -> Result<()> {
        whole_pages(from, into.len())?;
        let mut zeros = vec![Pages::default(); into.len() / PAGE / 2 + 1];
        let mut asked = Read {
            region: self.region,
            from,
            size: into.len() as u64,
            buffer: into.as_mut_ptr() as u64,
            zeros: zeros.as_mut_ptr() as u64,
            capacity: zeros.len() as u64,
            count: 0,
            failure: 0,
            reserved: 0,
        };
        // SAFETY: the module writes `size` bytes to `buffer` and at most `capacity` runs to `zeros`; both outlive it.
        unsafe { read_pages(self.module.as_raw_fd(), &mut asked) }
            .with_context(|| format!("the machine's memory is not read at {from:#x}"))?;
        ensure!(asked.failure == 0, "the machine's memory is not read: {}", refused(asked.failure));
        for run in &zeros[..usize::try_from(asked.count)?] {
            let begin = usize::try_from(run.from - from)?;
            into[begin..begin + usize::try_from(run.size)?].fill(0);
        }
        Ok(())
    }

    /// Where the machine has written since this was asked last: runs of a start and a size. It may run on meanwhile. A page
    /// that it writes after this answer, also while the page is being read, is told by the next. Virtax's own move asks
    /// the same; it begins with a full copy, as ferry's does, so neither takes anything from the other.
    ///
    /// # Errors
    ///
    /// When the module refuses. What it was about to tell is lost then: the copy has to begin anew.
    pub fn written(&self) -> Result<Vec<(u64, u64)>> {
        let (mut all, mut from) = (Vec::new(), 0);
        loop {
            let mut runs = vec![Pages::default(); 1 << 14];
            let mut asked = Written {
                region: self.region,
                runs: runs.as_mut_ptr() as u64,
                capacity: runs.len() as u64,
                count: 0,
                from,
                next: 0,
                failure: 0,
                reserved: 0,
            };
            // SAFETY: the module writes at most `capacity` runs where `runs` points, which outlives the call.
            unsafe { written_pages(self.module.as_raw_fd(), &mut asked) }
                .context("virtax's kernel module does not say what the machine wrote")?;
            ensure!(asked.failure == 0, "it is not said what the machine wrote: {}", refused(asked.failure));
            runs.truncate(usize::try_from(asked.count)?);
            all.extend(runs.into_iter().map(|run| (run.from, run.size)));
            if asked.next == u64::MAX {
                return Ok(all);
            }
            from = asked.next;
        }
    }

    /// Lays whole pages from `from` on, in a memory no monitor has taken. Pages of zeros are left out where nothing
    /// was laid before, so that they take no room.
    ///
    /// # Errors
    ///
    /// When the module refuses.
    pub fn lay(&self, from: u64, pages: &[u8]) -> Result<()> {
        whole_pages(from, pages.len())?;
        let held = |page: usize| pages[page * PAGE..(page + 1) * PAGE].iter().any(|byte| *byte != 0);
        let count = pages.len() / PAGE;
        let mut page = 0;
        while page < count {
            let begin = page;
            while page < count && held(page) {
                page += 1;
            }
            if page > begin {
                self.write(from + (begin * PAGE) as u64, &pages[begin * PAGE..page * PAGE])?;
            }
            page += 1;
        }
        Ok(())
    }

    /// Lays whole pages from `from` on as they are, zeros too, over what is there.
    ///
    /// # Errors
    ///
    /// When the module refuses.
    pub fn put(&self, from: u64, pages: &[u8]) -> Result<()> {
        whole_pages(from, pages.len())?;
        self.write(from, pages)
    }

    /// Lays what `other` holds at `runs` here, zeros too, and answers how many pages that were.
    ///
    /// # Errors
    ///
    /// When the module refuses.
    pub fn copy(&self, other: &Self, runs: &[(u64, u64)]) -> Result<u64> {
        let (mut buffer, mut pages) = (vec![0; PART], 0);
        for (from, size) in runs {
            for at in (*from..from + size).step_by(PART) {
                let part = &mut buffer[..PART.min(usize::try_from(from + size - at)?)];
                other.read(at, part)?;
                self.write(at, part)?;
                pages += (part.len() / PAGE) as u64;
            }
        }
        Ok(pages)
    }

    /// Makes this memory hold what `other` holds, page for page, and answers how many pages differed. Nothing may run
    /// in either.
    ///
    /// # Errors
    ///
    /// When the module refuses.
    pub fn become_like(&self, other: &Self) -> Result<u64> {
        ensure!(self.size == other.size, "the two memories are not equally large");
        self.each_part(|from, size, buffer| {
            let (ours, theirs) = buffer.split_at_mut(PART);
            let (ours, theirs) = (&mut ours[..size], &mut theirs[..size]);
            self.read(from, ours)?;
            other.read(from, theirs)?;
            if ours == theirs {
                return Ok(0);
            }
            let mut differed = 0;
            for (at, (our, their)) in ours.chunks(PAGE).zip(theirs.chunks(PAGE)).enumerate() {
                if our != their {
                    // Zeros too: something else was here.
                    self.write(from + (at * PAGE) as u64, their)?;
                    differed += 1;
                }
            }
            Ok(differed)
        })
    }

    /// A fingerprint of all of it: two memories have the same only when every byte is the same.
    ///
    /// # Errors
    ///
    /// When the module refuses.
    pub fn fingerprint(&self) -> Result<String> {
        let parts = std::sync::Mutex::new(std::collections::BTreeMap::new());
        self.each_part(|from, size, buffer| {
            self.read(from, &mut buffer[..size])?;
            let hash = sha2::Sha256::digest(&buffer[..size]);
            parts.lock().map_err(|_| anyhow::anyhow!("a thread died"))?.insert(from, hash);
            Ok(0)
        })?;
        let mut all = sha2::Sha256::new();
        parts.into_inner().map_err(|_| anyhow::anyhow!("a thread died"))?.values().for_each(|hash| all.update(hash));
        Ok(all.finalize().iter().map(|byte| format!("{byte:02x}")).collect())
    }

    /// Does `work` for every part of it, several at once, with room for two parts, and answers the sum.
    fn each_part(&self, work: impl Fn(u64, usize, &mut [u8]) -> Result<u64> + Sync) -> Result<u64> {
        let next = std::sync::atomic::AtomicU64::new(0);
        let threads = std::thread::available_parallelism().map_or(1, usize::from).min(8);
        std::thread::scope(|scope| {
            let running: Vec<_> = (0..threads)
                .map(|_| {
                    scope.spawn(|| -> Result<u64> {
                        let (mut buffer, mut sum) = (vec![0; 2 * PART], 0);
                        loop {
                            let from = next.fetch_add(PART as u64, std::sync::atomic::Ordering::Relaxed);
                            if from >= self.size {
                                return Ok(sum);
                            }
                            let size = PART.min(usize::try_from(self.size - from)?);
                            sum += work(from, size, &mut buffer)?;
                        }
                    })
                })
                .collect();
            running
                .into_iter()
                .map(|thread| thread.join().map_err(|_| anyhow::anyhow!("a thread died"))?)
                .sum()
        })
    }

    /// A memory without virtax's module: only zeros can be laid in it, and nothing can be read.
    #[cfg(test)]
    pub(crate) fn of_nothing(size: u64) -> Self {
        Self { module: File::open("/dev/null").unwrap(), region: [0; size_of::<Name>()], size }
    }

    fn write(&self, from: u64, pages: &[u8]) -> Result<()> {
        let mut done = 0;
        while done < pages.len() {
            let mut asked = Write {
                region: self.region,
                from: from + done as u64,
                size: (pages.len() - done) as u64,
                buffer: pages[done..].as_ptr() as u64,
                written: 0,
                failure: 0,
                reserved: 0,
            };
            // SAFETY: the module only reads `size` bytes at `buffer`, which outlives the call.
            unsafe { write_pages(self.module.as_raw_fd(), &mut asked) }
                .with_context(|| format!("the machine's memory is not laid at {from:#x}"))?;
            ensure!(asked.failure == 0, "the machine's memory is not laid: {}", refused(asked.failure));
            ensure!(asked.written > 0, "virtax's kernel module lays nothing");
            done += usize::try_from(asked.written)?;
        }
        Ok(())
    }
}

fn whole_pages(from: u64, size: usize) -> Result<()> {
    ensure!(
        from.is_multiple_of(PAGE as u64) && size.is_multiple_of(PAGE),
        "memory is read and laid in whole pages"
    );
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_structures_are_as_large_as_the_module_takes_them() {
        assert_eq!(size_of::<Read>(), 120);
        assert_eq!(size_of::<Write>(), 104);
        assert_eq!(size_of::<Listed>(), 224);
        assert_eq!(size_of::<Regions>(), 40);
        assert_eq!(size_of::<Import>(), 4168);
        assert_eq!(size_of::<Create>(), 8928);
        assert_eq!(size_of::<Map>(), 144);
        assert_eq!(size_of::<Holds>(), 96);
        assert_eq!(size_of::<Named>(), 72);
    }
}
