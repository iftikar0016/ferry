//! Knocking: a TCP segment that says nothing, put at the door of a machine to learn whether it still has a connection.

use std::os::fd::{AsRawFd as _, FromRawFd as _, OwnedFd};

use anyhow::{Result, ensure};

use super::Through;

/// Sends packets of our own making into a device.
pub(crate) struct Knocks(OwnedFd);

fn sum(parts: &[&[u8]]) -> [u8; 2] {
    let all: Vec<u8> = parts.concat();
    let mut sum: u32 = all.chunks(2).map(|two| u32::from(two[0]) << 8 | u32::from(*two.get(1).unwrap_or(&0))).sum();
    while sum >> 16 != 0 {
        sum = (sum & 0xffff) + (sum >> 16);
    }
    (!(sum as u16)).to_be_bytes()
}

/// A bare acknowledgement of nothing, as from the other end of the connection.
fn segment(of: &Through, machine: [u8; 4]) -> Vec<u8> {
    let far = of.far.octets();
    let mut tcp = [&of.far_port.to_be_bytes()[..], &of.near_port.to_be_bytes(), &[0; 8], &[5 << 4, 1 << 4], &[1, 0], &[0; 4]].concat();
    let whole = sum(&[&far, &machine, &[0, super::TCP, 0, 20], &tcp]);
    tcp[16..18].copy_from_slice(&whole);
    let mut ip = [&[0x45, 0, 0, 40, 0, 0, 0x40, 0, 64, super::TCP, 0, 0][..], &far, &machine].concat();
    let head = sum(&[&ip]);
    ip[10..12].copy_from_slice(&head);
    // Hardware addresses as virtax gives them out: 02:00 and then the address. The machine does not look at the sender's.
    [&[2, 0][..], &machine, &[2, 0, 0, 0, 0, 1], &[8, 0], &ip, &tcp].concat()
}

impl Knocks {
    pub(crate) fn at(device: &str) -> Result<Self> {
        let index = i32::try_from(super::number_of(device)?)?;
        // SAFETY: plain system calls. The address is a whole sockaddr_ll of the size that is said.
        unsafe {
            let fd = libc::socket(libc::AF_PACKET, libc::SOCK_RAW | libc::SOCK_CLOEXEC, 0);
            ensure!(fd >= 0, "cannot send packets: {}", std::io::Error::last_os_error());
            let fd = OwnedFd::from_raw_fd(fd);
            let mut at: libc::sockaddr_ll = std::mem::zeroed();
            (at.sll_family, at.sll_ifindex) = (libc::AF_PACKET as u16, index);
            let size = size_of::<libc::sockaddr_ll>() as libc::socklen_t;
            ensure!(libc::bind(fd.as_raw_fd(), (&raw const at).cast(), size) == 0, "cannot send packets into {device}: {}", std::io::Error::last_os_error());
            Ok(Self(fd))
        }
    }

    pub(crate) fn at_door(&self, of: &Through, machine: [u8; 4]) -> Result<()> {
        let frame = segment(of, machine);
        // SAFETY: the frame lives until the call returns.
        let sent = unsafe { libc::send(self.0.as_raw_fd(), frame.as_ptr().cast(), frame.len(), 0) };
        ensure!(sent == frame.len() as isize, "a packet is not sent: {}", std::io::Error::last_os_error());
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_knock_has_the_right_sums_and_says_nothing() {
        let of = Through { far: "198.51.100.2".parse().unwrap(), far_port: 51514, near_port: 5432, protocol: 6, quiet: std::time::Duration::ZERO };
        let frame = segment(&of, [10, 64, 7, 2]);
        assert_eq!((frame.len(), &frame[..6]), (54, &[2, 0, 10, 64, 7, 2][..]));
        // Over all that a sum covers, the sum itself included, comes nothing.
        assert_eq!(sum(&[&frame[14..34]]), [0, 0]);
        assert_eq!(sum(&[&frame[26..34], &[0, 6, 0, 20], &frame[34..]]), [0, 0]);
        assert_eq!((frame[47], &frame[34..38]), (16, &[0xc9, 0x3a, 0x15, 0x38][..]));
    }
}
