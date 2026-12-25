//! A machine's memory, through virtax's kernel module.
//!
//! The structures and numbers are the module's own interface (`worker/kernel/zig/abi.zig`, version 2), which virtax
//! gives out under the MIT licence so that others may build on it.

use std::fs::{File, OpenOptions};
use std::os::fd::AsRawFd as _;

use anyhow::{Context as _, Result, bail, ensure};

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

nix::ioctl_readwrite!(read_pages, b'x', 14, Read);
nix::ioctl_readwrite!(write_pages, b'x', 15, Write);
nix::ioctl_readwrite!(list_regions, b'x', 16, Regions);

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
        let module = OpenOptions::new()
            .read(true)
            .write(true)
            .open(DEVICE)
            .with_context(|| format!("cannot open {DEVICE}: ferry runs as root on a virtax worker"))?;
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
            found.extend(entries[..count].iter().filter(|entry| text(&entry.memory) == name.as_bytes()));
            from += asked.count;
            if asked.count == 0 || from >= asked.total {
                break;
            }
        }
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
    }
}
