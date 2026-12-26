//! A machine's disks, straight from virtax's storage server, the way a monitor reads and writes them: over
//! vhost-user, with a virtio queue in memory shared by the two.

use std::fs::File;
use std::os::fd::{AsRawFd as _, BorrowedFd, FromRawFd as _};
use std::os::unix::net::UnixStream;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU16, Ordering, fence};
use std::time::Duration;

use anyhow::{Context as _, Result, bail, ensure};
use nix::errno::Errno;
use nix::poll::{PollFd, PollFlags, PollTimeout, poll};
use sha2::{Digest as _, Sha256};
use tonic::transport::Channel;
use vhost::vhost_user::message::{VhostUserConfigFlags, VhostUserProtocolFeatures};
use vhost::vhost_user::{Frontend, VhostUserFrontend as _, VhostUserVirtioFeatures};
use vhost::{VhostBackend as _, VhostUserMemoryRegionInfo, VringConfigData};
use vmm_sys_util::eventfd::EventFd;

use crate::proto::storage::storage_client::StorageClient;
use crate::proto::storage::{AttachRequest, DetachRequest};

const SERVER: &str = "/run/virtax/storage/blocks.sock";
const VHOST: &str = "/run/virtax/storage/vhost";

const SECTOR: u64 = 512;
const VERSION_1: u64 = 1 << 32;
const FLUSH_FEATURE: u64 = 1 << 9;
const ZEROES_FEATURE: u64 = 1 << 14;

/// Requests under way at once, and the most one of them carries.
const DEPTH: usize = 32;
const LARGEST: usize = 1 << 20;

const QUEUE: u16 = 128;
const TABLE: usize = 0;
const AVAILABLE: usize = 0x1000;
const USED: usize = 0x2000;
const HEADERS: usize = 0x3000;
const ANSWERS: usize = 0x4000;
const DATA: usize = 0x10000;
const SHARED: usize = DATA + DEPTH * LARGEST;

const NEXT: u16 = 1;
const DEVICE_WRITES: u16 = 2;

const IN: u32 = 0;
const OUT: u32 = 1;
const FLUSH: u32 = 4;
const ZEROES: u32 = 13;
/// The most sectors one request makes zeros: 1 GiB.
const MOST_ZEROES: u64 = 1 << 21;

/// How long the storage server may take for one answer.
const PATIENCE: Duration = Duration::from_secs(60);

/// The storage server of this worker.
#[derive(Clone)]
pub struct Storage(StorageClient<Channel>);

/// A disk, attached to this process: no monitor has it meanwhile.
pub struct Disk {
    storage: Storage,
    volume: String,
    attachment: u64,
    size: u64,
    shared: Shared,
    /// How many requests were ever put in the queue, and how many answers were taken out of it.
    asked: u16,
    answered: u16,
    kick: EventFd,
    call: EventFd,
    makes_zeros: bool,
    // Last, so that the queue's memory is still there while the link closes.
    _link: Frontend,
}

/// Memory the storage server sees too.
struct Shared {
    file: File,
    at: *mut u8,
}

// SAFETY: the memory is reached only through the Disk that owns it, which takes `&mut self` for every request.
unsafe impl Send for Shared {}

impl Shared {
    fn new() -> Result<Self> {
        // SAFETY: memfd_create takes a name that ends in a zero and answers a new descriptor, or -1.
        let fd = unsafe { libc::memfd_create(c"ferry-disk".as_ptr(), libc::MFD_CLOEXEC) };
        ensure!(fd >= 0, "no shared memory: {}", std::io::Error::last_os_error());
        // SAFETY: the descriptor is new and nothing else owns it.
        let file = unsafe { File::from_raw_fd(fd) };
        file.set_len(SHARED as u64)?;
        // SAFETY: a new shared mapping of the whole file, which this struct unmaps when it is dropped.
        let at = unsafe {
            libc::mmap(
                std::ptr::null_mut(),
                SHARED,
                libc::PROT_READ | libc::PROT_WRITE,
                libc::MAP_SHARED,
                fd,
                0,
            )
        };
        ensure!(at != libc::MAP_FAILED, "no shared memory: {}", std::io::Error::last_os_error());
        Ok(Self { file, at: at.cast() })
    }

    fn put<T: Copy>(&mut self, at: usize, value: T) {
        assert!(at + size_of::<T>() <= SHARED);
        // SAFETY: the place lies within the mapping, as just checked.
        unsafe { self.at.add(at).cast::<T>().write_unaligned(value) };
    }

    fn get<T: Copy>(&self, at: usize) -> T {
        assert!(at + size_of::<T>() <= SHARED);
        // SAFETY: the place lies within the mapping, as just checked; the types read are plain numbers.
        unsafe { self.at.add(at).cast::<T>().read_unaligned() }
    }

    fn index(&self, at: usize) -> &AtomicU16 {
        assert!(at + 2 <= SHARED && at.is_multiple_of(2));
        // SAFETY: the place is aligned and lies within the mapping, which lives as long as `self`.
        unsafe { &*self.at.add(at).cast::<AtomicU16>() }
    }

    fn data(&mut self, slot: usize, size: usize) -> &mut [u8] {
        assert!(slot < DEPTH && size <= LARGEST);
        // SAFETY: each slot has its own LARGEST bytes within the mapping, and `&mut self` lends them to one caller.
        unsafe { std::slice::from_raw_parts_mut(self.at.add(DATA + slot * LARGEST), size) }
    }
}

impl Drop for Shared {
    fn drop(&mut self) {
        // SAFETY: the mapping was made by `new` with this size and is not used after this.
        unsafe { libc::munmap(self.at.cast(), SHARED) };
    }
}

fn borrowed(event: &EventFd) -> BorrowedFd<'_> {
    // SAFETY: the descriptor is open for as long as the event it belongs to, which is lent for that long.
    unsafe { BorrowedFd::borrow_raw(event.as_raw_fd()) }
}

/// Where the storage server serves `volume` once it is attached.
fn socket(volume: &str) -> PathBuf {
    let hash = Sha256::digest(volume);
    let name: String = hash[..16].iter().map(|byte| format!("{byte:02x}")).collect();
    Path::new(VHOST).join(format!("{name}.sock"))
}

impl Storage {
    /// The storage server of this worker. Nothing is asked of it yet.
    ///
    /// # Errors
    ///
    /// Never in practice: its address is fixed.
    pub fn here() -> Result<Self> {
        Ok(Self(StorageClient::new(crate::monitor::unix(SERVER.into())?)))
    }

    /// Attaches `volume`, which the machine calls `block`.
    ///
    /// # Errors
    ///
    /// When the storage server has no such volume or does not serve it.
    pub async fn attach(&self, volume: &str, block: &str) -> Result<Disk> {
        let attachment = self
            .0
            .clone()
            .attach(AttachRequest { volume: volume.to_owned(), r#as: block.to_owned() })
            .await
            .with_context(|| format!("virtax's storage server does not attach the disk {block}"))?
            .into_inner()
            .attachment;
        let (storage, volume) = (self.clone(), volume.to_owned());
        tokio::task::spawn_blocking(move || Disk::join(storage, volume, attachment)).await?
    }
}

impl Disk {
    fn join(storage: Storage, volume: String, attachment: u64) -> Result<Self> {
        let path = socket(&volume);
        let stream = UnixStream::connect(&path)
            .with_context(|| format!("the disk is not served at {}", path.display()))?;
        let mut link = Frontend::from_stream(stream, 1);
        link.set_owner()?;
        let protocol = VhostUserVirtioFeatures::PROTOCOL_FEATURES.bits();
        let offered = link.get_features()?;
        ensure!(offered & (VERSION_1 | protocol) == VERSION_1 | protocol, "the disk speaks an older virtio");
        let makes_zeros = offered & ZEROES_FEATURE != 0;
        link.set_features(VERSION_1 | protocol | (offered & (FLUSH_FEATURE | ZEROES_FEATURE)))?;
        let offered = link.get_protocol_features()?;
        ensure!(offered.contains(VhostUserProtocolFeatures::CONFIG), "the disk does not say its size");
        link.set_protocol_features(
            offered & (VhostUserProtocolFeatures::CONFIG | VhostUserProtocolFeatures::MQ),
        )?;
        let (_, config) = link.get_config(0, 8, VhostUserConfigFlags::WRITABLE, &[0; 8])?;
        let sectors = u64::from_le_bytes(config.as_slice().try_into().context("the disk's size")?);

        let shared = Shared::new()?;
        let base = shared.at as u64;
        link.set_mem_table(&[VhostUserMemoryRegionInfo {
            guest_phys_addr: 0,
            memory_size: SHARED as u64,
            userspace_addr: base,
            mmap_offset: 0,
            mmap_handle: shared.file.as_raw_fd(),
        }])?;
        link.set_vring_num(0, QUEUE)?;
        link.set_vring_addr(
            0,
            &VringConfigData {
                queue_max_size: QUEUE,
                queue_size: QUEUE,
                flags: 0,
                desc_table_addr: base + TABLE as u64,
                used_ring_addr: base + USED as u64,
                avail_ring_addr: base + AVAILABLE as u64,
                log_addr: None,
            },
        )?;
        link.set_vring_base(0, 0)?;
        let (call, kick) = (EventFd::new(0)?, EventFd::new(0)?);
        link.set_vring_call(0, &call)?;
        link.set_vring_kick(0, &kick)?;
        link.set_vring_enable(0, true)?;
        Ok(Self {
            storage,
            volume,
            attachment,
            size: sectors * SECTOR,
            shared,
            asked: 0,
            answered: 0,
            kick,
            call,
            makes_zeros,
            _link: link,
        })
    }

    /// Its size in bytes.
    #[must_use]
    pub fn size(&self) -> u64 {
        self.size
    }

    /// Puts one request in the queue. Its slot is free, as the callers see to.
    fn ask(&mut self, slot: usize, kind: u32, at: u64, size: usize) {
        let header = HEADERS + slot * 16;
        self.shared.put(header, kind);
        self.shared.put(header + 4, 0u32);
        self.shared.put(header + 8, at / SECTOR);
        self.shared.put(ANSWERS + slot, 0xffu8);
        let first = (slot * 3) as u16;
        let mut parts = vec![(header, 16, 0)];
        if size > 0 {
            let writes = if kind == IN { DEVICE_WRITES } else { 0 };
            parts.push((DATA + slot * LARGEST, size, writes));
        }
        parts.push((ANSWERS + slot, 1, DEVICE_WRITES));
        let last = parts.len() - 1;
        for (index, (place, size, flags)) in parts.into_iter().enumerate() {
            let descriptor = TABLE + (usize::from(first) + index) * 16;
            let next = if index < last { (NEXT, first + index as u16 + 1) } else { (0, 0) };
            self.shared.put(descriptor, place as u64);
            self.shared.put(descriptor + 8, size as u32);
            self.shared.put(descriptor + 12, flags | next.0);
            self.shared.put(descriptor + 14, next.1);
        }
        self.shared.put(AVAILABLE + 4 + usize::from(self.asked % QUEUE) * 2, first);
        self.asked = self.asked.wrapping_add(1);
        // What the request says is seen before the request is.
        self.shared.index(AVAILABLE + 2).store(self.asked, Ordering::Release);
        fence(Ordering::SeqCst);
    }

    /// Waits until every request in the queue is answered.
    fn answers(&mut self) -> Result<()> {
        self.kick.write(1)?;
        while self.answered != self.asked {
            let used = self.shared.index(USED + 2).load(Ordering::Acquire);
            if used == self.answered {
                self.called()?;
                continue;
            }
            while self.answered != used {
                let entry = USED + 4 + usize::from(self.answered % QUEUE) * 8;
                let slot = self.shared.get::<u32>(entry) as usize / 3;
                let answer = self.shared.get::<u8>(ANSWERS + slot);
                if answer != 0 {
                    bail!("the disk answers a request with the error {answer}");
                }
                self.answered = self.answered.wrapping_add(1);
            }
        }
        Ok(())
    }

    /// Waits until the storage server says it has answered something.
    fn called(&self) -> Result<()> {
        let mut fds = [PollFd::new(borrowed(&self.call), PollFlags::POLLIN)];
        let patience = PollTimeout::try_from(PATIENCE).unwrap_or(PollTimeout::MAX);
        loop {
            match poll(&mut fds, patience) {
                Err(Errno::EINTR) => {}
                Err(error) => return Err(error.into()),
                Ok(0) => bail!(
                    "virtax's storage server has not answered for {} s. It holds writes back when the worker's own disk \
                     has less than 20 GiB free, or less than 2 % of it, and says so in its log",
                    PATIENCE.as_secs()
                ),
                Ok(_) => {
                    self.call.read()?;
                    return Ok(());
                }
            }
        }
    }

    /// Reads whole sectors from `at` on.
    ///
    /// # Errors
    ///
    /// When the disk answers with one.
    pub fn read(&mut self, at: u64, into: &mut [u8]) -> Result<()> {
        within(self.size, at, into.len())?;
        let mut at = at;
        for part in into.chunks_mut(DEPTH * LARGEST) {
            for (slot, piece) in part.chunks(LARGEST).enumerate() {
                self.ask(slot, IN, at, piece.len());
                at += piece.len() as u64;
            }
            self.answers()?;
            for (slot, piece) in part.chunks_mut(LARGEST).enumerate() {
                piece.copy_from_slice(self.shared.data(slot, piece.len()));
            }
        }
        Ok(())
    }

    /// Writes whole sectors from `at` on.
    ///
    /// # Errors
    ///
    /// When the disk answers with one.
    pub fn write(&mut self, at: u64, data: &[u8]) -> Result<()> {
        within(self.size, at, data.len())?;
        let mut at = at;
        for part in data.chunks(DEPTH * LARGEST) {
            for (slot, piece) in part.chunks(LARGEST).enumerate() {
                self.shared.data(slot, piece.len()).copy_from_slice(piece);
                self.ask(slot, OUT, at, piece.len());
                at += piece.len() as u64;
            }
            self.answers()?;
        }
        Ok(())
    }

    /// A fingerprint of all of it.
    ///
    /// # Errors
    ///
    /// When the disk answers with an error.
    pub fn fingerprint(&mut self) -> Result<String> {
        let (mut all, mut buffer) = (Sha256::new(), vec![0; DEPTH * LARGEST]);
        for at in (0..self.size).step_by(DEPTH * LARGEST) {
            let part = &mut buffer[..(DEPTH * LARGEST).min(usize::try_from(self.size - at)?)];
            self.read(at, part)?;
            all.update(&part);
        }
        Ok(all.finalize().iter().map(|byte| format!("{byte:02x}")).collect())
    }

    /// Makes `size` bytes from `at` on zeros, whole sectors.
    ///
    /// # Errors
    ///
    /// When the disk answers with one.
    pub fn zero(&mut self, at: u64, size: u64) -> Result<()> {
        within(self.size, at, usize::try_from(size)?)?;
        if !self.makes_zeros {
            let zeros = vec![0; LARGEST];
            for from in (at..at + size).step_by(LARGEST) {
                self.write(from, &zeros[..LARGEST.min(usize::try_from(at + size - from)?)])?;
            }
            return Ok(());
        }
        let (mut sector, end) = (at / SECTOR, (at + size) / SECTOR);
        while sector < end {
            let sectors = MOST_ZEROES.min(end - sector);
            // Where, how many, and that the disk may give the room back.
            let asks = self.shared.data(0, 16);
            asks[..8].copy_from_slice(&sector.to_le_bytes());
            asks[8..12].copy_from_slice(&u32::try_from(sectors)?.to_le_bytes());
            asks[12..].copy_from_slice(&1u32.to_le_bytes());
            self.ask(0, ZEROES, 0, 16);
            self.answers()?;
            sector += sectors;
        }
        Ok(())
    }

    /// Lets the disk go, with everything written to it in it.
    ///
    /// # Errors
    ///
    /// When the disk does not flush or the storage server does not let it go.
    pub async fn close(mut self) -> Result<()> {
        let (mut storage, volume, attachment) = (self.storage.0.clone(), self.volume.clone(), self.attachment);
        tokio::task::spawn_blocking(move || {
            self.ask(0, FLUSH, 0, 0);
            self.answers()
        })
        .await??;
        storage
            .detach(DetachRequest { volume, attachment })
            .await
            .context("virtax's storage server does not let the disk go")?;
        Ok(())
    }
}

fn within(size: u64, at: u64, len: usize) -> Result<()> {
    ensure!(
        at.is_multiple_of(SECTOR) && (len as u64).is_multiple_of(SECTOR) && at + len as u64 <= size,
        "a disk is read and written in whole sectors within its size"
    );
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn nothing_beyond_the_end_of_a_disk_is_touched() {
        let size = 8 * SECTOR;
        assert!(within(size, 0, 8 * SECTOR as usize).is_ok() && within(size, 7 * SECTOR, SECTOR as usize).is_ok());
        assert!(within(size, 7 * SECTOR, 2 * SECTOR as usize).is_err() && within(size, size, SECTOR as usize).is_err());
        assert!(within(size, 1, SECTOR as usize).is_err() && within(size, 0, 1).is_err());
    }

    #[test]
    fn a_disk_is_served_where_virtax_serves_it() {
        assert_eq!(
            socket("abc"),
            Path::new("/run/virtax/storage/vhost/ba7816bf8f01cfea414140de5dae2223.sock")
        );
    }
}
