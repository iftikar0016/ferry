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

mod front;
mod knock;
mod known;

pub use front::{Behind, Door, Front, Seat, Served, TCP, UDP, apart};
pub use known::Known;

static PROGRAMS: &[u8] = aya::include_bytes_aligned!(concat!(env!("OUT_DIR"), "/way.bpf.o"));

const PINS: &str = "/sys/fs/bpf";
/// The most a packet of a virtax machine has.
const MACHINES: &str = "1450";
/// The most a packet of the line has. It becomes 60 bytes longer on its way, or 80 with IPv6. The internet's usual 1500 would leave
/// more, but Google's servers send no more than 1460, and what is longer would be cut in two, which not every firewall lets through.
const LINES: u32 = 1380;
/// How long a connection that neither end has closed is taken for open though nothing goes over it.
const QUIET: Duration = Duration::from_secs(2 * 3600);
/// Who has said that a connection ends, as the programs note it.
const BOTH_ENDED: u64 = 3;
const WORLD_RESET: u64 = 4;
/// For how long something counts as going on that has no connection, such as UDP.
const NO_CONNECTION: Duration = Duration::from_secs(180);
/// Ports of others at which a machine only asks something, over UDP: names and the time. What is not answered is asked again, from
/// wherever the machine is, so none of it needs the old place.
const ASKED: [u16; 2] = [53, 123];
/// How long [`Line::knocks`] may not ask about the same connection again. Linux keeps one that has ended for 60 seconds more, and
/// its timers for that are coarse: measured were 62 to 64.
pub const ASK_AGAIN: Duration = Duration::from_secs(75);
/// An entry that is there is newer than what was noted.
const ONLY_NEW: u64 = 1;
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

/// The other end of an encrypted line: the only one that anything from `there` is taken from.
fn peer(public: [u8; 32], at: Option<SocketAddr>, there: Ipv4Addr) -> Result<Peer> {
    let mut other = Peer::new(Key::new(public));
    other.endpoint = at;
    other.persistent_keepalive_interval = Some(5);
    other.allowed_ips = vec![format!("{there}/32").parse::<IpAddrMask>()?];
    Ok(other)
}

/// Lays one end of an encrypted line.
fn laid(name: &str, own: [u8; 32], port: u16, here: &str, other: Option<Peer>) -> Result<()> {
    let made = (|| -> Result<()> {
        let line = WGApi::<Kernel>::new(name.to_owned())?;
        line.create_interface()?;
        line.configure_interface(&InterfaceConfiguration {
            name: name.to_owned(),
            prvkey: Key::new(own).to_string(),
            addresses: if here.is_empty() { Vec::new() } else { vec![here.parse::<IpAddrMask>()?] },
            port: port.into(),
            peers: other.into_iter().collect(),
            mtu: Some(LINES),
        })?;
        Ok(())
    })();
    made.context("the encrypted line is not laid: ferry needs WireGuard, which Linux has had since 5.6")?;
    ip(&["link", "set", "dev", name, "up"])
}

/// Loads one program and hangs it before all others at `device`, where it stays when ferry ends: under its name in `pins`.
fn hung(programs: &mut Ebpf, name: &str, device: &str, way: TcAttachType, pin: &std::path::Path) -> Result<()> {
    let program: &mut SchedClassifier =
        programs.program_mut(name).with_context(|| format!("no program called {name}"))?.try_into()?;
    if program.fd().is_err() {
        program.load().with_context(|| format!("the kernel refuses the packet program {name}"))?;
    }
    let hung = program
        .attach_with_options(device, way, TcAttachOptions::TcxOrder(LinkOrder::first()))
        .with_context(|| format!("the packet program {name} has no place at {device}: Linux 6.6 or newer is needed"))?;
    let link: FdLink = program.take_link(hung)?.try_into()?;
    link.pin(pin)?;
    Ok(())
}

/// Whether `device` is there and up. One that ferry was killed over is there, but not up.
fn is_up(device: &str) -> bool {
    let flags = std::fs::read_to_string(format!("/sys/class/net/{device}/flags")).unwrap_or_default();
    u32::from_str_radix(flags.trim().trim_start_matches("0x"), 16).is_ok_and(|flags| flags & 1 == 1)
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

    /// The name of the device beside the tunnel, for what came by a front ([`Served`]) and is sent on while the machine moves.
    #[must_use]
    pub fn relay(&self) -> String {
        format!("ferryr{:08x}", self.move_)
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
        laid(&name, ends.own, ends.port, &format!("{}/30", self.here()), Some(peer(ends.other, ends.at, self.there())?))?;
        let (tunnel, there, id) = (self.tunnel(), self.there().to_string(), (self.move_ & 0x00ff_ffff).to_string());
        ip(&["link", "add", &tunnel, "type", "geneve", "id", &id, "remote", &there])?;
        ip(&["link", "set", "dev", &tunnel, "mtu", MACHINES])?;
        ip(&["link", "set", "dev", &tunnel, "up"])
    }

    /// Lays a second tunnel in the line, for what came by a front.
    ///
    /// # Errors
    ///
    /// When there is no line.
    pub fn lay_relay(&self) -> Result<()> {
        let (relay, there, id) = (self.relay(), self.there().to_string(), ((self.move_ & 0x00ff_ffff) ^ 0x0080_0000).to_string());
        let _ = ip(&["link", "del", "dev", &relay]);
        ip(&["link", "add", &relay, "type", "geneve", "id", &id, "remote", &there])?;
        ip(&["link", "set", "dev", &relay, "mtu", MACHINES])?;
        if self.side == Side::Old {
            queue(&relay, "add", &["limit", WAITING]);
            queue(&relay, "change", &["release_indefinite"]);
        }
        ip(&["link", "set", "dev", &relay, "up"])
    }

    /// Whether it has that second tunnel.
    #[must_use]
    pub fn has_relay(&self) -> bool {
        is_up(&self.relay())
    }

    /// Whether the line is there.
    #[must_use]
    pub fn is_laid(&self) -> bool {
        // The tunnel is set up last.
        is_up(&self.tunnel()) && number_of(&self.device()).is_ok()
    }

    fn take_away_devices(&self) {
        for device in [self.relay(), self.tunnel(), self.device()] {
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
            hung(&mut programs, name, device, way, &pins.join(name))?;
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
        for device in [self.tunnel(), self.relay()] {
            queue(&device, "change", &["block"]);
        }
    }

    /// Sends on what was gathered, in its order, and from now on all that comes.
    pub fn let_go(&self) {
        for device in [self.tunnel(), self.relay()] {
            queue(&device, "change", &["release_indefinite"]);
        }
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
        let now = since_the_start()?;
        let is_open = |Flow(flow): &Flow, last: &Last| {
            flow[8] == TCP && last.ended & BOTH_ENDED != BOTH_ENDED && last.ended & WORLD_RESET == 0 && now.saturating_sub(Duration::from_nanos(last.used)) < QUIET
        };
        Ok(self.flows()?.iter().flatten().filter(|(flow, last)| is_open(flow, last)).count())
    }

    fn flows(&self) -> Result<HashMap<MapData, Flow, Last>> {
        let map = Map::LruHashMap(MapData::from_pin(self.pins().join("open")).context("the way is gone")?);
        Ok(map.try_into()?)
    }

    /// What goes on through the old place: the TCP connections that have not been ended by both sides, however long they have said
    /// nothing, and what else went through a short while ago. Some may be gone all the same: see [`Line::knocks`].
    ///
    /// # Errors
    ///
    /// When there is no way here.
    pub fn through(&self) -> Result<Vec<Through>> {
        let now = since_the_start()?;
        let mut all = Vec::new();
        for (Flow(flow), last) in self.flows()?.iter().flatten() {
            let quiet = now.saturating_sub(Duration::from_nanos(last.used));
            let one = Through::of(&flow, quiet);
            if one.goes_on(last.ended) {
                all.push(one);
            }
        }
        all.sort_by_key(|one| (one.quiet, one.far, one.far_port));
        Ok(all)
    }

    /// Counts these connections as going on through the old place, though nothing of them has come through it since the machine
    /// moved. [`Line::knocks`] finds out whether the machine still has them.
    ///
    /// # Errors
    ///
    /// When there is no way here.
    pub fn expects(&self, flows: &[[u8; 12]]) -> Result<()> {
        let used = u64::try_from(since_the_start()?.as_nanos())?;
        let mut map = self.flows()?;
        for flow in flows {
            // One that is known already is known better.
            let _ = map.insert(Flow(*flow), Last { used, ended: 0 }, ONLY_NEW);
        }
        Ok(())
    }

    /// Asks the machine at its new place about these TCP connections that go on through the old one: with a segment of each that
    /// says nothing. A machine that has the connection answers with where it stands, and one that has it not says so (RFC 9293,
    /// 3.10.7), and then it counts no more. To whoever is at the other end either says nothing new. One that is just ending
    /// begins its last minute anew by that (RFC 9293, 3.10.7.4), so nobody may ask again before that is over: see
    /// [`ASK_AGAIN`].
    ///
    /// # Errors
    ///
    /// When there is no way here, or the packets cannot be sent.
    pub fn knocks(&self, about: &[Through]) -> Result<()> {
        ensure!(self.side == Side::Old, "only the old place knocks");
        let map = Map::Array(MapData::from_pin(self.pins().join("place")).context("the way is gone")?);
        let place = Array::<_, Place>::try_from(map)?.get(&0, 0)?;
        let to = knock::Knocks::at(&self.tunnel())?;
        about.iter().filter(|one| one.protocol == TCP).try_for_each(|one| to.at_door(one, place.address))
    }
}

/// Something that goes on through the old place of a machine: whoever is at the other end, and the machine's own port.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Through {
    pub far: Ipv4Addr,
    pub far_port: u16,
    pub near_port: u16,
    pub protocol: u8,
    /// How long nothing has come of it.
    pub quiet: Duration,
}

impl Through {
    fn goes_on(&self, ended: u64) -> bool {
        match self.protocol {
            TCP => ended & BOTH_ENDED != BOTH_ENDED,
            _ => self.quiet < NO_CONNECTION && !ASKED.contains(&self.far_port),
        }
    }

    fn of(flow: &[u8; 12], quiet: Duration) -> Self {
        let port = |at: usize| u16::from_be_bytes([flow[at], flow[at + 1]]);
        Self { far: Ipv4Addr::new(flow[0], flow[1], flow[2], flow[3]), near_port: port(4), far_port: port(6), protocol: flow[8], quiet }
    }
}

impl std::fmt::Display for Through {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        let kind = if self.protocol == TCP { "" } else { " over UDP" };
        write!(f, "{}:{} with its port {}{kind}", self.far, self.far_port, self.near_port)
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
    fn what_goes_through_is_read_as_the_programs_note_it() {
        let one = Through::of(&[198, 51, 100, 2, 0x15, 0x38, 0xc9, 0x3a, 6, 0, 0, 0], Duration::from_secs(3));
        assert_eq!(one.to_string(), "198.51.100.2:51514 with its port 5432");
        // A connection goes on until both have ended it, however long it says nothing; a reset by anybody ends nothing.
        let long_silent = Through { quiet: QUIET * 3, ..one };
        assert!(long_silent.goes_on(0) && long_silent.goes_on(1) && long_silent.goes_on(WORLD_RESET) && !one.goes_on(BOTH_ENDED));
        // Over UDP what is used goes on, but not a question for a name.
        let udp = |far_port, quiet| Through { protocol: UDP, far_port, quiet: Duration::from_secs(quiet), ..one };
        assert!(udp(443, 20).goes_on(0) && !udp(443, 200).goes_on(0) && !udp(53, 1).goes_on(0));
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
