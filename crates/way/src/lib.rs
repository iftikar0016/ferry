//! The line between the old and the new server of a machine that moves, and the way of its packets on it.
//!
//! The line is an encrypted one of the kernel's own (WireGuard), and so is the tunnel in it (Geneve). The programs that send
//! the packets on (`bpf/way.bpf.c`) are pinned. So all of this goes on when ferry ends, or is killed, until it is taken away.

use std::net::{Ipv4Addr, SocketAddr};
use std::path::PathBuf;
use std::process::Command;
use std::time::Duration;

use anyhow::{Context as _, Result, bail, ensure};
use aya::maps::{Array, HashMap, Map, MapData};
use aya::programs::links::FdLink;
use aya::programs::tc::TcAttachOptions;
use aya::programs::{LinkOrder, SchedClassifier, TcAttachType};
use aya::{Ebpf, Pod};
use defguard_wireguard_rs::host::Peer;
use defguard_wireguard_rs::key::Key;
use defguard_wireguard_rs::net::IpAddrMask;
use defguard_wireguard_rs::{InterfaceConfiguration, Kernel, WGApi, WireguardInterfaceApi as _};

mod known;

pub use known::Known;

static PROGRAMS: &[u8] = aya::include_bytes_aligned!(concat!(env!("OUT_DIR"), "/way.bpf.o"));

const PINS: &str = "/sys/fs/bpf";
/// The most a packet of a virtax machine has, and of the line: what is left of the internet's usual 1500 bytes.
const MACHINES: &str = "1450";
const LINES: u32 = 1420;
/// How long a connection that neither end has closed is taken for open though nothing goes over it.
const QUIET: Duration = Duration::from_secs(2 * 3600);
/// The most bytes that wait for a machine that is held still.
const WAITING: &str = "67108864";
/// How long after a move what is not TCP and goes on from before is still taken for that.
const SETTLING: Duration = Duration::from_secs(60);

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Side {
    Old,
    New,
}

impl Side {
    fn number(self) -> u8 {
        if self == Self::Old { 1 } else { 2 }
    }

    fn other(self) -> Self {
        if self == Self::Old { Self::New } else { Self::Old }
    }
}

/// How one end of the line is set up.
pub struct Ends {
    /// This end's own key, and the other's as everybody may know it.
    pub own: [u8; 32],
    pub other: [u8; 32],
    /// The UDP port here; any when it is 0.
    pub port: u16,
    /// Where the other end listens, if that is known here. The end that knows it speaks first.
    pub at: Option<SocketAddr>,
}

/// The line of one move, by the move's number.
#[derive(Clone, Copy, Debug)]
pub struct Line {
    move_: u32,
    side: Side,
}

#[repr(C)]
#[derive(Clone, Copy, Default)]
struct Place {
    line: u32,
    port: u32,
    address: [u8; 4],
    forwards: u32,
    gone: u32,
    settled: u32,
}

#[repr(C)]
#[derive(Clone, Copy)]
struct Flow([u8; 12]);

#[repr(C)]
#[derive(Clone, Copy)]
struct Last {
    used: u64,
    ended: u64,
}

// SAFETY: plain numbers without padding, laid out as in way.bpf.c.
unsafe impl Pod for Place {}
// SAFETY: as above.
unsafe impl Pod for Flow {}
// SAFETY: as above.
unsafe impl Pod for Last {}

fn ip(words: &[&str]) -> Result<()> {
    let done = Command::new("ip").args(words).output().context("the program ip does not start")?;
    if !done.status.success() {
        bail!("ip {}: {}", words.join(" "), String::from_utf8_lossy(&done.stderr).trim());
    }
    Ok(())
}

/// Tells the queue of packets that wait at `device` something. Not every server has it: then what comes while the machine is
/// held still is lost, and is sent again a little later by whoever sent it.
fn queue(device: &str, does: &str, words: &[&str]) {
    let _ = Command::new("tc").args(["qdisc", does, "dev", device, "root", "plug"]).args(words).output();
}

fn number_of(device: &str) -> Result<u32> {
    let path = format!("/sys/class/net/{device}/ifindex");
    let number = std::fs::read_to_string(&path).with_context(|| format!("there is no device {device}"))?;
    Ok(number.trim().parse()?)
}

/// A new key of a line's end.
#[must_use]
pub fn fresh_key() -> [u8; 32] {
    Key::generate().as_array()
}

/// The half of `key` that everybody may know.
#[must_use]
pub fn public(key: [u8; 32]) -> [u8; 32] {
    Key::new(key).public_key().as_array()
}

impl Line {
    #[must_use]
    pub fn new(move_: u32, side: Side) -> Self {
        Self { move_, side }
    }

    /// The name of the encrypted line's device here.
    #[must_use]
    pub fn device(&self) -> String {
        format!("ferry{:08x}", self.move_)
    }

    /// The name of the device that packets take on their way after the machine. A visit has one of its own by this name.
    #[must_use]
    pub fn tunnel(&self) -> String {
        format!("ferryt{:08x}", self.move_)
    }

    fn pins(&self) -> PathBuf {
        PathBuf::from(PINS).join(self.device())
    }

    /// The address one end has on the line. The range is one that is never routed, and no cloud answers in this part of it.
    fn address(&self, side: Side) -> Ipv4Addr {
        let [.., high, low] = self.move_.to_be_bytes();
        Ipv4Addr::new(169, 254, 1 + high % 100, (low & 0xfc) | side.number())
    }

    /// Where the other end is reached over the line.
    #[must_use]
    pub fn there(&self) -> Ipv4Addr {
        self.address(self.side.other())
    }

    /// Where this end is reached over the line.
    #[must_use]
    pub fn here(&self) -> Ipv4Addr {
        self.address(self.side)
    }

    /// Lays the line. One that is there already, because ferry was killed, is laid anew. A way that was led over it goes with
    /// it, and has to be led again: the programs know the line's devices by their numbers, and new ones have others.
    ///
    /// # Errors
    ///
    /// When the kernel has no WireGuard, or the port is taken.
    pub fn lay(&self, ends: &Ends) -> Result<()> {
        self.take_away();
        let name = self.device();
        let made = (|| -> Result<()> {
            let line = WGApi::<Kernel>::new(name.clone())?;
            line.create_interface()?;
            let mut other = Peer::new(Key::new(ends.other));
            other.endpoint = ends.at;
            other.persistent_keepalive_interval = Some(5);
            other.allowed_ips = vec![format!("{}/32", self.there()).parse::<IpAddrMask>()?];
            line.configure_interface(&InterfaceConfiguration {
                name: name.clone(),
                prvkey: Key::new(ends.own).to_string(),
                addresses: vec![format!("{}/30", self.here()).parse::<IpAddrMask>()?],
                port: ends.port.into(),
                peers: vec![other],
                mtu: Some(LINES),
            })?;
            Ok(())
        })();
        made.context("the encrypted line is not laid: ferry needs WireGuard, which Linux has had since 5.6")?;
        ip(&["link", "set", "dev", &name, "up"])?;
        let (tunnel, there, id) = (self.tunnel(), self.there().to_string(), (self.move_ & 0x00ff_ffff).to_string());
        ip(&["link", "add", &tunnel, "type", "geneve", "id", &id, "remote", &there])?;
        ip(&["link", "set", "dev", &tunnel, "mtu", MACHINES])?;
        ip(&["link", "set", "dev", &tunnel, "up"])
    }

    /// Whether the line is there.
    #[must_use]
    pub fn is_laid(&self) -> bool {
        // The tunnel is set up last. One that ferry was killed over is there, but not up.
        let flags = std::fs::read_to_string(format!("/sys/class/net/{}/flags", self.tunnel())).unwrap_or_default();
        let is_up = u32::from_str_radix(flags.trim().trim_start_matches("0x"), 16).is_ok_and(|flags| flags & 1 == 1);
        is_up && number_of(&self.device()).is_ok()
    }

    fn take_away_devices(&self) {
        for device in [self.tunnel(), self.device()] {
            let _ = ip(&["link", "del", "dev", &device]);
        }
    }

    /// Takes the line and everything on it away.
    pub fn take_away(&self) {
        let _ = std::fs::remove_dir_all(self.pins());
        self.take_away_devices();
    }

    /// Takes the programs away from the machine's port, and leaves the line itself.
    pub fn leave(&self) {
        let _ = std::fs::remove_dir_all(self.pins());
    }

    /// Whether the machine's packets have a way here.
    #[must_use]
    pub fn has_way(&self) -> bool {
        self.pins().join("place").exists()
    }

    /// Puts the programs at the machine's `port` here and at this end of the line. Nothing changes until
    /// [`Line::forward`].
    ///
    /// # Errors
    ///
    /// When the kernel is older than 6.6, or there is no such port.
    pub fn lead(&self, port: &str, machine: Ipv4Addr) -> Result<()> {
        let (pins, tunnel) = (self.pins(), self.tunnel());
        let _ = std::fs::remove_dir_all(&pins);
        std::fs::create_dir(&pins).with_context(|| format!("cannot make {}", pins.display()))?;
        let mut programs = Ebpf::load(PROGRAMS).context("the kernel does not take the packet programs")?;
        let place = Place {
            line: number_of(&tunnel)?,
            port: number_of(port)?,
            address: machine.octets(),
            ..Place::default()
        };
        let map = programs.map_mut("place").context("no map called place")?;
        Array::<_, Place>::try_from(map)?.set(0, place, 0)?;
        for map in ["place", "open", "ways"] {
            programs.map(map).with_context(|| format!("no map called {map}"))?.pin(pins.join(map))?;
        }
        if self.side == Side::Old {
            queue(&tunnel, "add", &["limit", WAITING]);
            // It begins closed, and only a machine that is held still has something wait.
            self.let_go();
        }
        let (into, out) = (TcAttachType::Egress, TcAttachType::Ingress);
        let places = match self.side {
            Side::Old => [("old_line", &*tunnel, out), ("old_port_out", port, out), ("old_port_in", port, into)],
            Side::New => [("new_port_in", port, into), ("new_port_out", port, out), ("new_line", &*tunnel, out)],
        };
        for (name, device, way) in places {
            let program: &mut SchedClassifier =
                programs.program_mut(name).with_context(|| format!("no program called {name}"))?.try_into()?;
            program.load().with_context(|| format!("the kernel refuses the packet program {name}"))?;
            let hung = program
                .attach_with_options(device, way, TcAttachOptions::TcxOrder(LinkOrder::first()))
                .with_context(|| format!("the packet program {name} has no place at {device}: Linux 6.6 or newer is needed"))?;
            let link: FdLink = program.take_link(hung)?.try_into()?;
            link.pin(pins.join(name))?;
        }
        Ok(())
    }

    fn told(&self, tell: impl FnOnce(&mut Place)) -> Result<()> {
        let map = Map::Array(MapData::from_pin(self.pins().join("place")).context("the way is gone")?);
        let mut places: Array<_, Place> = map.try_into()?;
        let mut place = places.get(&0, 0)?;
        tell(&mut place);
        Ok(places.set(0, place, 0)?)
    }

    /// Whether what comes for the machine is sent after it, at the old place; whether its answers go back there, at the new.
    ///
    /// # Errors
    ///
    /// When there is no way here.
    pub fn forward(&self, on: bool) -> Result<()> {
        let settled = since_the_start()? + SETTLING;
        self.told(|place| {
            place.forwards = on.into();
            place.settled = settled.as_secs() as u32;
        })
    }

    /// Keeps what comes for the machine here while it is held still, in place of sending it after it.
    pub fn gather(&self) {
        queue(&self.tunnel(), "change", &["block"]);
    }

    /// Sends on what was gathered, in its order, and from now on all that comes.
    pub fn let_go(&self) {
        queue(&self.tunnel(), "change", &["release_indefinite"]);
    }

    /// Whether the machine at the old place is one that nobody may hear any more: it runs elsewhere.
    ///
    /// # Errors
    ///
    /// When there is no way here.
    pub fn is_gone(&self, gone: bool) -> Result<()> {
        ensure!(self.side == Side::Old, "a machine is gone from its old place alone");
        self.told(|place| place.gone = gone.into())
    }

    /// How many TCP connections go on through the old place.
    ///
    /// # Errors
    ///
    /// When there is no way here.
    pub fn open(&self) -> Result<usize> {
        let map = Map::LruHashMap(MapData::from_pin(self.pins().join("open")).context("the way is gone")?);
        let flows: HashMap<_, Flow, Last> = map.try_into()?;
        let now = since_the_start()?;
        Ok(flows
            .iter()
            .flatten()
            .filter(|(_, last)| last.ended != 3 && now.saturating_sub(Duration::from_nanos(last.used)) < QUIET)
            .count())
    }
}

/// The time since the server started, as the programs tell it.
fn since_the_start() -> Result<Duration> {
    let said = std::fs::read_to_string("/proc/uptime")?;
    let seconds: f64 = said.split_whitespace().next().context("no uptime")?.parse()?;
    Ok(Duration::from_secs_f64(seconds))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn both_ends_agree_on_their_addresses_and_stay_out_of_the_clouds() {
        for move_ in [0, 1, 0xffff_ffff, 0x1234_a9fe, 0x00fe_a9a9] {
            let (old, new) = (Line::new(move_, Side::Old), Line::new(move_, Side::New));
            assert_eq!((old.here(), old.there()), (new.there(), new.here()));
            let [a, b, c, d] = old.here().octets();
            assert_eq!((a, b, d & 3), (169, 254, 1));
            assert!((1..=100).contains(&c));
            assert!(old.device().len() < 16 && old.tunnel().len() < 16);
        }
    }

    #[test]
    fn the_public_half_of_a_key_is_wireguards() {
        // What `wg pubkey` says of this key.
        let key = |text: &str| -> [u8; 32] {
            std::array::from_fn(|at| u8::from_str_radix(&text[2 * at..2 * at + 2], 16).unwrap())
        };
        assert_eq!(
            public(key("77076d0a7318a57d3c16c17251b26645df4c2f87ebc0992ac177fba51db92c2a")),
            key("2953e97dca1229f97c600bec2c17feeaab35ce4bedf66b1d42f16a449dc5c05f")
        );
    }
}
