//! The network card of a machine that is away. The kernel's packet programs send what comes for it to a device of ferry's,
//! which ferry reads, and take what ferry writes there for what the machine sends (`crates/way`).

use std::fs::File;
use std::io::{Read as _, Write as _};
use std::os::fd::{AsRawFd as _, FromRawFd as _, OwnedFd};
use std::process::Command;
use std::sync::{Mutex, PoisonError};

use anyhow::{Context as _, Result, ensure};

/// Virtio's head before every frame. It says what is left to do, such as a checksum, and the kernel understands it as well as
/// the machine's driver does.
pub const HEAD: usize = 12;
/// The largest frame with its head: one that the machine left to its card to cut.
const FRAME: usize = HEAD + 14 + 65536;

/// Where frames that come for the machine go.
pub enum To {
    /// They wait: nobody runs the machine at this moment.
    Waits(Vec<Vec<u8>>),
    /// To the tab.
    Tab(Box<dyn FnMut(&[u8]) + Send>),
    /// To the machine's own port: it is home.
    Port(OwnedFd),
}

/// What is kept for a machine that nobody runs at the moment.
const WAITING: usize = 4096;

pub struct Card {
    device: File,
    pub to: Mutex<To>,
    /// What the machine says waits here while virtax does not know its connections.
    says: Mutex<Option<Vec<Vec<u8>>>>,
    /// The address of the gateway the machine knows, which is that of its port here.
    gateway: Mutex<[u8; 6]>,
}

fn ip(words: &[&str]) -> Result<()> {
    let done = Command::new("ip").args(words).output().context("the program ip does not start")?;
    ensure!(done.status.success(), "ip {}: {}", words.join(" "), String::from_utf8_lossy(&done.stderr).trim());
    Ok(())
}

impl Card {
    /// The device `name`, which is made when it is not there and stays when ferry ends.
    pub fn open(name: &str) -> Result<Self> {
        let device = File::options().read(true).write(true).open("/dev/net/tun").context("cannot open /dev/net/tun")?;
        let mut asks = [0u8; 40];
        asks[..name.len().min(15)].copy_from_slice(&name.as_bytes()[..name.len().min(15)]);
        // A device for whole frames, with no words of its own before them but virtio's.
        let flags = (libc::IFF_TAP | libc::IFF_NO_PI | libc::IFF_VNET_HDR) as u16;
        asks[16..18].copy_from_slice(&flags.to_le_bytes());
        let (size, nothing) = (HEAD as libc::c_int, 0 as libc::c_ulong);
        // SAFETY: each call gets what it reads: an ifreq, the address of an int, or a plain number.
        let done = unsafe {
            let fd = device.as_raw_fd();
            libc::ioctl(fd, 0x4004_54ca as _, asks.as_mut_ptr()) >= 0
                && libc::ioctl(fd, 0x4004_54d8 as _, &size) >= 0
                && libc::ioctl(fd, 0x4004_54d0 as _, nothing) >= 0
                && libc::ioctl(fd, 0x4004_54cb as _, 1 as libc::c_ulong) >= 0
        };
        ensure!(done, "the kernel makes no network device: {}", std::io::Error::last_os_error());
        // Nothing of the server's own goes there.
        let _ = std::fs::write(format!("/proc/sys/net/ipv6/conf/{name}/disable_ipv6"), "1");
        ip(&["link", "set", "dev", name, "mtu", "1450", "up"])?;
        Ok(Self { device, to: Mutex::new(To::Waits(Vec::new())), says: Mutex::new(None), gateway: Mutex::new([0; 6]) })
    }

    /// Says which port here is the machine's.
    pub fn stands_for(&self, port: &str) -> Result<()> {
        let said = std::fs::read_to_string(format!("/sys/class/net/{port}/address")).with_context(|| format!("there is no device {port}"))?;
        let mut address = [0; 6];
        for (byte, two) in address.iter_mut().zip(said.trim().split(':')) {
            *byte = u8::from_str_radix(two, 16)?;
        }
        *self.gateway.lock().unwrap_or_else(PoisonError::into_inner) = address;
        Ok(())
    }

    /// Reads what comes for the machine, for as long as ferry runs.
    pub fn reads(&self) {
        let mut frame = vec![0; FRAME];
        while let Ok(size) = (&self.device).read(&mut frame) {
            if size > HEAD {
                self.came(&frame[..size]);
            }
        }
    }

    fn came(&self, frame: &[u8]) {
        match &mut *self.to.lock().unwrap_or_else(PoisonError::into_inner) {
            To::Waits(all) if all.len() < WAITING => all.push(frame.to_vec()),
            To::Waits(_) => {}
            To::Tab(take) => take(frame),
            To::Port(port) => sent(port, frame),
        }
    }

    /// From now on frames go there, and first those that have waited.
    pub fn turns(&self, to: To) {
        let mut now = self.to.lock().unwrap_or_else(PoisonError::into_inner);
        let before = std::mem::replace(&mut *now, to);
        if let To::Waits(all) = before {
            for frame in all {
                match &mut *now {
                    To::Waits(all) => all.push(frame),
                    To::Tab(take) => take(&frame),
                    To::Port(port) => sent(port, &frame),
                }
            }
        }
    }

    /// Sends a frame of the machine's on, or answers it, when it asks who the gateway is: virtax's own answer would go to the
    /// machine's place here.
    pub fn send(&self, frame: &[u8]) {
        if let Some(answer) = self.asked(frame) {
            self.came(&answer);
            return;
        }
        match &mut *self.says.lock().unwrap_or_else(PoisonError::into_inner) {
            Some(all) if all.len() < WAITING => all.push(frame.to_vec()),
            Some(_) => {}
            None => {
                let _ = (&self.device).write(frame);
            }
        }
    }

    /// From now on what the machine says waits. While virtax has forgotten its connections, an answer would leave under an
    /// address that nobody outside knows. Whoever gets it says that there is no such connection, and the machine ends it.
    pub fn keeps(&self) {
        self.says.lock().unwrap_or_else(PoisonError::into_inner).get_or_insert_default();
    }

    /// Sends what has waited, and from now on everything at once.
    pub fn lets_out(&self) {
        let mut says = self.says.lock().unwrap_or_else(PoisonError::into_inner);
        for frame in says.take().into_iter().flatten() {
            let _ = (&self.device).write(&frame);
        }
    }

    fn asked(&self, frame: &[u8]) -> Option<Vec<u8>> {
        let arp = frame.get(HEAD..HEAD + 42)?;
        if arp[12..14] != [8, 6] || arp[20..22] != [0, 1] {
            return None;
        }
        let gateway = *self.gateway.lock().unwrap_or_else(PoisonError::into_inner);
        let (sender, senders, asked) = (&arp[22..28], &arp[28..32], &arp[38..42]);
        let mut answer = vec![0; HEAD];
        answer.extend([sender, &gateway, &arp[12..20], &[0, 2], &gateway, asked, sender, senders].concat());
        Some(answer)
    }
}

/// A way to put frames into a port as if the world had sent them.
pub fn into_port(name: &str) -> Result<OwnedFd> {
    let index: i32 = std::fs::read_to_string(format!("/sys/class/net/{name}/ifindex"))?.trim().parse()?;
    // SAFETY: plain system calls; the address is a whole sockaddr_ll.
    unsafe {
        let fd = libc::socket(libc::AF_PACKET, libc::SOCK_RAW | libc::SOCK_CLOEXEC, 0);
        ensure!(fd >= 0, "no socket for frames: {}", std::io::Error::last_os_error());
        let fd = OwnedFd::from_raw_fd(fd);
        let mut at: libc::sockaddr_ll = std::mem::zeroed();
        (at.sll_family, at.sll_ifindex) = (libc::AF_PACKET as u16, index);
        let done = libc::bind(fd.as_raw_fd(), (&raw const at).cast(), size_of::<libc::sockaddr_ll>() as u32);
        ensure!(done == 0, "no way into the port {name}: {}", std::io::Error::last_os_error());
        Ok(fd)
    }
}

fn sent(port: &OwnedFd, frame: &[u8]) {
    let frame = &frame[HEAD..];
    // SAFETY: the buffer is valid for its length. One that does not fit is lost, as on any network.
    unsafe { libc::send(port.as_raw_fd(), frame.as_ptr().cast(), frame.len(), libc::MSG_DONTWAIT) };
}
