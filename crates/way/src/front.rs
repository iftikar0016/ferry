//! A front: a small server that stands before a machine's own (`bpf/front.bpf.c`). Clients connect to its address, and it sends
//! their packets on to whatever server the machine is on. So a machine can move, and its old server be switched off, while the
//! connections that came by the front go on.
//!
//! [`Front`] is the front's own end, [`Served`] the end on a server that a machine behind it is on. Between them lies an
//! encrypted line for each such server, and in it a tunnel. As with a move, all of it goes on when ferry ends or is killed.

use std::collections::HashSet;
use std::io::Write as _;
use std::net::{Ipv4Addr, SocketAddr};
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};

use anyhow::{Context as _, Result, ensure};
use aya::maps::{Array, HashMap, Map, MapData};
use aya::programs::TcAttachType;
use aya::{Ebpf, Pod};
use defguard_wireguard_rs::key::Key;
use defguard_wireguard_rs::{Kernel, WGApi, WireguardInterfaceApi as _};

use super::{BOTH_ENDED, Last, Line, MACHINES, NO_CONNECTION, PINS, hung, ip, is_up, laid, number_of, peer, since_the_start};

static PROGRAMS: &[u8] = aya::include_bytes_aligned!(concat!(env!("OUT_DIR"), "/front.bpf.o"));

/// The UDP port of the tunnels within the lines. It is not the usual one, which the line of a move has on the same server.
const TUNNELS: &str = "6083";
pub const TCP: u8 = 6;
pub const UDP: u8 = 17;

/// A server's place at a front, by which both know their addresses on the line between them.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct Seat(pub u16);

impl Seat {
    /// How many there are.
    pub const ALL: u16 = 6400;

    /// The range is one that is never routed, and apart from the one of the moves' lines.
    fn address(self, end: u8) -> Ipv4Addr {
        let Self(seat) = self;
        Ipv4Addr::new(169, 254, 101 + (seat % Self::ALL / 64) as u8, (seat % 64) as u8 * 4 + end)
    }

    /// Where the front is reached over the line.
    #[must_use]
    pub fn front(self) -> Ipv4Addr {
        self.address(1)
    }

    /// Where the server is.
    #[must_use]
    pub fn server(self) -> Ipv4Addr {
        self.address(2)
    }
}

/// An open port of the front, and the machine's port behind it.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct Door {
    pub protocol: u8,
    pub outer: u16,
    pub inner: u16,
}

/// A machine behind a front.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Behind {
    /// The front's number for it, below 2^24.
    pub number: u32,
    pub machine: Ipv4Addr,
    /// The server it is on, and all that may answer for it.
    pub at: Seat,
    pub may: Vec<Seat>,
    pub doors: Vec<Door>,
}

#[repr(C)]
#[derive(Clone, Copy)]
struct Card {
    card: u32,
    address: [u8; 4],
    tunnel: u32,
    pad: u32,
}

#[repr(C)]
#[derive(Clone, Copy, Default)]
struct Here {
    front: u32,
    port: u32,
    address: [u8; 4],
    after: u32,
}

// SAFETY: plain numbers without padding, laid out as in front.bpf.c.
unsafe impl Pod for Card {}
// SAFETY: as above.
unsafe impl Pod for Here {}

fn pinned<T>(at: &Path, name: &str, open: impl FnOnce(MapData) -> Map, into: impl FnOnce(Map) -> Result<T>) -> Result<T> {
    into(open(MapData::from_pin(at.join(name)).with_context(|| format!("{} is gone", at.join(name).display()))?))
}

/// Makes a map hold these entries and no others. What stays is written over in place, so no packet finds it missing.
fn holds<K: Pod + Eq + std::hash::Hash, V: Pod>(pins: &Path, name: &str, entries: Vec<(K, V)>) -> Result<()> {
    let mut map: HashMap<_, K, V> = pinned(pins, name, Map::HashMap, |map| Ok(map.try_into()?))?;
    let wanted: HashSet<K> = entries.iter().map(|(key, _)| *key).collect();
    for (key, value) in entries {
        map.insert(key, value, 0)?;
    }
    let left: Vec<K> = map.keys().filter_map(std::result::Result::ok).filter(|key| !wanted.contains(key)).collect();
    left.iter().try_for_each(|key| Ok(map.remove(key)?))
}

fn noted(pins: &Path, map: &str) -> Result<HashMap<MapData, [u8; 12], Last>> {
    pinned(pins, map, Map::LruHashMap, |map| Ok(map.try_into()?))
}

/// The connections in a map that may still go on: of TCP those that have not ended or only just now, however long they have said
/// nothing, and of what has no connection what was used a short while ago.
fn going_on(pins: &Path, map: &str) -> Result<Vec<[u8; 12]>> {
    let lately = since_the_start()?.saturating_sub(NO_CONNECTION).as_nanos();
    let goes_on = |flow: &[u8; 12], last: &Last| u128::from(last.used) >= lately || (flow[8] == TCP && last.ended & BOTH_ENDED != BOTH_ENDED);
    Ok(noted(pins, map)?.iter().flatten().filter(|(flow, last)| goes_on(flow, last)).map(|(flow, _)| flow).collect())
}

fn notes(pins: &Path, map: &str, flows: &[[u8; 12]]) -> Result<()> {
    let used = u64::try_from(since_the_start()?.as_nanos())?;
    let mut map = noted(pins, map)?;
    flows.iter().try_for_each(|flow| Ok(map.insert(flow, Last { used, ended: 0 }, 0)?))
}

fn tunnel_laid(name: &str, kind: &[&str]) -> Result<()> {
    let _ = ip(&["link", "del", "dev", name]);
    ip(&[&["link", "add", name, "type", "geneve"], kind, &["dstport", TUNNELS]].concat())?;
    ip(&["link", "set", "dev", name, "mtu", MACHINES])?;
    ip(&["link", "set", "dev", name, "up"])
}

/// The front's end of all its lines, by the front's number.
#[derive(Clone, Copy, Debug)]
pub struct Front(pub u32);

impl Front {
    #[must_use]
    pub fn device(&self) -> String {
        format!("ferryf{:08x}", self.0)
    }

    #[must_use]
    pub fn tunnel(&self) -> String {
        format!("ferryg{:08x}", self.0)
    }

    fn pins(&self) -> PathBuf {
        PathBuf::from(PINS).join(self.device())
    }

    /// Whether all of it is there, as [`Front::lay`] leaves it.
    #[must_use]
    pub fn is_laid(&self) -> bool {
        number_of(&self.device()).is_ok() && is_up(&self.tunnel()) && self.pins().join("whole").exists()
    }

    /// Lays the line for all servers and puts the programs at the `card` that the world comes in by, with `address`.
    ///
    /// # Errors
    ///
    /// When the port is taken, or the kernel is older than 6.6.
    pub fn lay(&self, own: [u8; 32], port: u16, card: &str, address: Ipv4Addr) -> Result<()> {
        self.gone();
        laid(&self.device(), own, port, "", None)?;
        tunnel_laid(&self.tunnel(), &["external"])?;
        let pins = self.pins();
        std::fs::create_dir(&pins).with_context(|| format!("cannot make {}", pins.display()))?;
        let mut programs = Ebpf::load(PROGRAMS).context("the kernel does not take the packet programs")?;
        let here = Card { card: number_of(card)?, address: address.octets(), tunnel: number_of(&self.tunnel())?, pad: 0 };
        Array::<_, Card>::try_from(programs.map_mut("card").context("no map called card")?)?.set(0, here, 0)?;
        for map in ["behinds", "doors", "outers", "mays"] {
            programs.map(map).with_context(|| format!("no map called {map}"))?.pin(pins.join(map))?;
        }
        hung(&mut programs, "front_out", &self.tunnel(), TcAttachType::Ingress, &pins.join("front_out"))?;
        hung(&mut programs, "front_in", card, TcAttachType::Ingress, &pins.join("front_in"))?;
        // One that ferry was killed over is laid anew.
        programs.map("card").context("no map called card")?.pin(pins.join("whole"))?;
        Ok(())
    }

    /// Lets the server with this public key take `seat`. `at` is where it is reached, if it does not speak first.
    ///
    /// # Errors
    ///
    /// When there is no line.
    pub fn lets(&self, seat: Seat, server: [u8; 32], at: Option<SocketAddr>) -> Result<()> {
        let _ = ip(&["addr", "add", &format!("{}/30", seat.front()), "dev", &self.device()]);
        Ok(WGApi::<Kernel>::new(self.device())?.configure_peer(&peer(server, at, seat.server())?)?)
    }

    /// Lets it no more.
    pub fn lets_no_more(&self, seat: Seat, server: [u8; 32]) {
        let _ = WGApi::<Kernel>::new(self.device()).and_then(|line| line.remove_peer(&Key::new(server)));
        let _ = ip(&["addr", "del", &format!("{}/30", seat.front()), "dev", &self.device()]);
    }

    /// Where the servers were last heard from, by their public keys.
    #[must_use]
    pub fn servers(&self) -> std::collections::HashMap<[u8; 32], SocketAddr> {
        let known = WGApi::<Kernel>::new(self.device()).and_then(|line| line.read_interface_data());
        known.map_or_else(|_| Default::default(), |known| known.peers.iter().filter_map(|(key, peer)| Some((key.as_array(), peer.endpoint?))).collect())
    }

    /// Has the front's own system say nothing at these doors of `address`. Nothing comes there as long as the programs are at their
    /// places. When they are not, as while this server starts, its system would answer a client that nobody listens here, and
    /// the client would end a connection that is whole.
    ///
    /// # Errors
    ///
    /// When there is no program nft here.
    pub fn is_silent_at(&self, address: Ipv4Addr, doors: &[Door]) -> Result<()> {
        let table = format!("table ip ferry_front_{:08x}", self.0);
        let of = |protocol: u8, name: &str| {
            let ports: Vec<_> = doors.iter().filter(|door| door.protocol == protocol).map(|door| door.outer.to_string()).collect();
            if ports.is_empty() { String::new() } else { format!("ip daddr {address} {name} dport {{ {} }} drop\n", ports.join(", ")) }
        };
        // Said in one go, so that there is no moment without it.
        let rules = format!(
            "{table}\ndelete {table}\n{table} {{\nchain in {{\ntype filter hook prerouting priority -350; policy accept;\n{}{}}}\n}}\n",
            of(TCP, "tcp"),
            of(UDP, "udp")
        );
        let mut nft = Command::new("nft").args(["-f", "-"]).stdin(Stdio::piped()).stderr(Stdio::piped()).spawn().context("the program nft does not start")?;
        nft.stdin.take().context("nft takes nothing")?.write_all(rules.as_bytes())?;
        let done = nft.wait_with_output()?;
        ensure!(done.status.success(), "nft: {}", String::from_utf8_lossy(&done.stderr).trim());
        Ok(())
    }

    /// Has the programs know these machines and no others, with their ports. A machine that has moved is sent its packets to its
    /// new server from the very next one on.
    ///
    /// # Errors
    ///
    /// When there is no line.
    pub fn knows(&self, all: &[Behind]) -> Result<()> {
        let pins = self.pins();
        let door = |number: u32, port: u16, protocol: u8| -> [u8; 8] {
            let ([a, b, c, d], [high, low]) = (number.to_ne_bytes(), port.to_be_bytes());
            [a, b, c, d, high, low, protocol, 0]
        };
        // A door is opened last and closed first, so that nobody comes through one to nowhere.
        holds(&pins, "behinds", all.iter().map(|one| (one.number, [one.machine.octets(), one.at.server().octets()])).collect())?;
        holds(&pins, "mays", all.iter().flat_map(|one| one.may.iter().map(|seat| ([one.number.to_ne_bytes(), seat.server().octets()], 1u8))).collect())?;
        let each = || all.iter().flat_map(|one| one.doors.iter().map(|door| (one.number, *door)));
        holds(&pins, "outers", each().map(|(number, one)| (door(number, one.inner, one.protocol), one.outer.to_be_bytes())).collect())?;
        holds(&pins, "doors", each().map(|(number, one)| {
            let [high, low] = one.outer.to_be_bytes();
            ([high, low, one.protocol, 0], door(number, one.inner, 0))
        }).collect())
    }

    /// Takes the line and the programs away, to lay them anew.
    fn gone(&self) {
        let _ = std::fs::remove_dir_all(self.pins());
        for device in [self.tunnel(), self.device()] {
            let _ = ip(&["link", "del", "dev", &device]);
        }
    }

    pub fn take_away(&self) {
        self.gone();
        let _ = Command::new("nft").args(["delete", "table", "ip", &format!("ferry_front_{:08x}", self.0)]).output();
    }
}

/// A server's end of the line to the front, for one machine: by a number of its own, the front's number for the machine, and the
/// server's seat there.
#[derive(Clone, Copy, Debug)]
pub struct Served {
    pub id: u32,
    pub number: u32,
    pub seat: Seat,
}

impl Served {
    #[must_use]
    pub fn device(&self) -> String {
        format!("ferrys{:08x}", self.id)
    }

    #[must_use]
    pub fn tunnel(&self) -> String {
        format!("ferryh{:08x}", self.id)
    }

    fn pins(&self) -> PathBuf {
        PathBuf::from(PINS).join(self.device())
    }

    /// Lays the line to the front, which has the public key `front` and is reached `at`. Programs that are at the machine's port
    /// stay there, with what they know, but have to be led anew: they send into a device that is gone.
    ///
    /// # Errors
    ///
    /// When the kernel has no WireGuard.
    pub fn lay(&self, own: [u8; 32], front: [u8; 32], at: SocketAddr) -> Result<()> {
        self.devices_away();
        laid(&self.device(), own, 0, &format!("{}/30", self.seat.server()), Some(peer(front, Some(at), self.seat.front())?))?;
        tunnel_laid(&self.tunnel(), &["id", &self.number.to_string(), "remote", &self.seat.front().to_string()])
    }

    #[must_use]
    pub fn is_laid(&self) -> bool {
        // The tunnel is set up last.
        number_of(&self.device()).is_ok() && is_up(&self.tunnel())
    }

    /// Puts the programs at the machine's `port`, before all others there. What comes by the `relay` of a move, if there is one,
    /// counts as from the front. Programs that are there already are replaced without a gap: a single packet that the machine
    /// sends past them would reach its client from an address that it does not know, and the client would end the connection.
    ///
    /// # Errors
    ///
    /// When the kernel is older than 6.6, or there is no such port.
    pub fn lead(&self, port: &str, machine: Ipv4Addr, relay: Option<&Line>) -> Result<()> {
        let pins = self.pins();
        // The kernel's own file system for this takes no dots in a name.
        let beside = |name: &str| PathBuf::from(PINS).join(format!("{}-{name}", self.device()));
        let (making, before) = (beside("making"), beside("before"));
        // Killed right between the two steps below, it left the programs that work under the other name.
        if !pins.exists() && before.exists() {
            std::fs::rename(&before, &pins)?;
        }
        for left in [&making, &before] {
            let _ = std::fs::remove_dir_all(left);
        }
        std::fs::create_dir(&making).with_context(|| format!("cannot make {}", making.display()))?;
        let mut programs = Ebpf::load(PROGRAMS).context("the kernel does not take the packet programs")?;
        let here = Here { front: number_of(&self.tunnel())?, port: number_of(port)?, address: machine.octets(), after: 0 };
        Array::<_, Here>::try_from(programs.map_mut("served").context("no map called served")?)?.set(0, here, 0)?;
        for map in ["fronted", "others", "served"] {
            programs.map(map).with_context(|| format!("no map called {map}"))?.pin(making.join(map))?;
        }
        // What the ones before know, and once more what they have learned until these are in their places.
        let brought = || ["fronted", "others"].iter().try_for_each(|map| notes(&making, map, &going_on(&pins, map).unwrap_or_default()));
        brought()?;
        hung(&mut programs, "served_out", port, TcAttachType::Ingress, &making.join("served_out"))?;
        hung(&mut programs, "served_in", port, TcAttachType::Egress, &making.join("served_in"))?;
        if let Some(line) = relay {
            hung(&mut programs, "served_line", &line.relay(), TcAttachType::Ingress, &making.join("relayed"))?;
        }
        hung(&mut programs, "served_line", &self.tunnel(), TcAttachType::Ingress, &making.join("served_line"))?;
        brought()?;
        if pins.exists() {
            std::fs::rename(&pins, &before)?;
        }
        std::fs::rename(&making, &pins)?;
        let _ = std::fs::remove_dir_all(&before);
        Ok(())
    }

    /// Whether the machine's packets have a way here.
    #[must_use]
    pub fn has_way(&self) -> bool {
        self.pins().join("served").exists()
    }

    /// Whether that way is at the machine's port and at the tunnel as they are now: a machine that was started anew has another
    /// port by the same name, and so has a line that was laid anew.
    #[must_use]
    pub fn is_at(&self, port: &str) -> bool {
        let led = pinned(&self.pins(), "served", Map::Array, |map| Ok(Array::<_, Here>::try_from(map)?.get(&0, 0)?));
        matches!((led, number_of(port), number_of(&self.tunnel())), (Ok(led), Ok(port), Ok(front)) if led.port == port && led.front == front)
    }

    /// Whether what comes by the front goes after the machine, over the relay of its move, and nothing goes back from here.
    ///
    /// # Errors
    ///
    /// When there is no way here, or no relay.
    pub fn after(&self, line: Option<&Line>) -> Result<()> {
        let after = line.map_or(Ok(0), |line| number_of(&line.relay()))?;
        let mut map: Array<_, Here> = pinned(&self.pins(), "served", Map::Array, |map| Ok(map.try_into()?))?;
        let here = map.get(&0, 0)?;
        Ok(map.set(0, Here { after, ..here }, 0)?)
    }

    /// The connections that came by the front, each as the programs know it.
    ///
    /// # Errors
    ///
    /// When there is no way here.
    pub fn known(&self) -> Result<Vec<[u8; 12]>> {
        going_on(&self.pins(), "fronted")
    }

    /// The TCP connections that did not come by it, and so need this very server. Some may have ended.
    ///
    /// # Errors
    ///
    /// When there is no way here.
    pub fn others(&self) -> Result<Vec<[u8; 12]>> {
        going_on(&self.pins(), "others")
    }

    /// Has connections known here as having come by the front: at the new server of a machine that brings them along.
    ///
    /// # Errors
    ///
    /// When there is no way here.
    pub fn learns(&self, flows: &[[u8; 12]]) -> Result<()> {
        notes(&self.pins(), "fronted", flows)
    }

    fn devices_away(&self) {
        for device in [self.tunnel(), self.device()] {
            let _ = ip(&["link", "del", "dev", &device]);
        }
    }

    pub fn take_away(&self) {
        let _ = std::fs::remove_dir_all(self.pins());
        self.devices_away();
    }
}

/// Says whether two doors would lead to the same port of the machine, or be the same: an answer could not tell them apart.
///
/// # Errors
///
/// When they would.
pub fn apart(doors: &[Door]) -> Result<()> {
    let (mut outer, mut inner) = (HashSet::new(), HashSet::new());
    for door in doors {
        ensure!(door.outer != 0 && door.inner != 0, "0 is no port");
        ensure!(outer.insert((door.protocol, door.outer)), "the front's port {} is named twice", door.outer);
        ensure!(inner.insert((door.protocol, door.inner)), "the machine's port {} is named twice: each can be reached by one port of the front", door.inner);
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_seat_has_two_addresses_of_its_own_apart_from_the_lines_of_moves() {
        let mut all = HashSet::new();
        for seat in (0..Seat::ALL).map(Seat) {
            for address in [seat.front(), seat.server()] {
                let [a, b, c, d] = address.octets();
                assert!((a, b) == (169, 254) && (101..=200).contains(&c) && !matches!(d % 4, 0 | 3), "{address}");
                assert!(all.insert(address));
            }
        }
    }

    #[test]
    fn two_doors_to_one_port_are_refused() {
        let door = |protocol, outer, inner| Door { protocol, outer, inner };
        assert!(apart(&[door(TCP, 80, 8080), door(TCP, 443, 8443), door(UDP, 80, 8080)]).is_ok());
        assert!(apart(&[door(TCP, 80, 8080), door(TCP, 80, 9090)]).is_err());
        assert!(apart(&[door(TCP, 80, 8080), door(TCP, 81, 8080)]).is_err());
        assert!(apart(&[door(TCP, 0, 8080)]).is_err());
    }
}
