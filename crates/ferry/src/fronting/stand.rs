//! The front itself: which machines stand behind it, on which server each of them is, and which ports are open for it. All of
//! that is in one file, and what the kernel does follows from the file. So the front can be killed or started anew at any moment.

use std::net::{Ipv4Addr, SocketAddr, TcpListener, TcpStream, UdpSocket};
use std::os::fd::FromRawFd as _;
use std::path::PathBuf;
use std::sync::{Arc, Mutex, PoisonError};
use std::time::{Duration, Instant};

use anyhow::{Context as _, Result, bail, ensure};
use ferry_way::{Behind, Seat, TCP, apart, fresh_key, public};
use serde::{Deserialize, Serialize};

use super::{Asks, Open, Says, VERSION, WORDS, alone, card, folder, forgotten, listed};
use crate::moving::record::write;
use crate::moving::wire::both;
use crate::moving::{Invitation, LOST, random, trial};

/// A server that may come to this front, by its public key, and for which machine.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
struct Seated {
    seat: u16,
    server: [u8; 32],
    number: u32,
    /// Whether the machine may be heard from there: where it is, and where it is on its way to. Not where it was before, even if
    /// somebody lets a copy go on there.
    may: bool,
    /// Where it was last heard from. A front that was started anew calls it there, and has not to wait until it is called.
    from: Option<SocketAddr>,
}

impl Seated {
    fn is(&self, other: &Self) -> bool {
        (self.seat, self.server) == (other.seat, other.server)
    }
}

/// A machine that stands behind this front, or is to.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
struct Machine {
    number: u32,
    name: String,
    address: Ipv4Addr,
    /// The server it is on, and the how manieth place that is.
    at: Option<u16>,
    turn: u64,
    doors: Vec<Open>,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Stand {
    pub number: u32,
    own: [u8; 32],
    /// The UDP port of the lines, and where servers reach it.
    pub port: u16,
    pub at: SocketAddr,
    /// The network card that clients come in by, and the address their packets have there.
    card: String,
    address: Ipv4Addr,
    seats: Vec<Seated>,
    machines: Vec<Machine>,
}

/// The front's service, and the one that is done before this server has a network.
pub const UNIT: &str = "ferry-front";
pub const SILENT: &str = "ferry-front-silent";

fn file() -> PathBuf {
    folder().join("front.json")
}

impl Stand {
    pub fn new(number: u32, at: SocketAddr, card: String, address: Ipv4Addr) -> Self {
        Self { number, own: fresh_key(), port: at.port(), at, card, address, seats: Vec::new(), machines: Vec::new() }
    }

    pub fn read() -> Result<Option<Self>> {
        match std::fs::read(file()) {
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => Ok(None),
            read => Ok(Some(serde_json::from_slice(&read?).with_context(|| format!("{} is damaged", file().display()))?)),
        }
    }

    /// Writes it down for good.
    pub fn keep(&self) -> Result<()> {
        write(&file(), &serde_json::to_vec_pretty(self)?).context("the front cannot be written down")
    }

    /// A seat that nobody has, and whose number no machine has either.
    fn free(&self) -> Result<u16> {
        let taken = |seat: u16| self.seats.iter().any(|one| one.seat == seat) || self.machines.iter().any(|one| one.number == u32::from(seat));
        ensure!(self.seats.len() + self.machines.len() < usize::from(Seat::ALL / 2), "this front has too many servers");
        loop {
            // Drawn, so that a server that comes to several fronts most likely has another seat at each.
            let seat = (random()? >> 32) as u16 % Seat::ALL;
            if seat != 0 && !taken(seat) {
                return Ok(seat);
            }
        }
    }

    /// Makes room for one more machine, and says what its server needs to come.
    pub fn invites(&mut self) -> Result<Invitation> {
        let (seat, server) = (self.free()?, fresh_key());
        self.seats.push(Seated { seat, server: public(server), number: seat.into(), may: true, from: None });
        self.machines.push(Machine { number: seat.into(), name: String::new(), address: Ipv4Addr::UNSPECIFIED, at: None, turn: 0, doors: Vec::new() });
        Ok(Invitation { number: seat.into(), at: self.at, new: public(self.own), old: server })
    }

    /// Answers the server at `seat`. `is_free` says whether nobody else on this front listens at a port.
    fn answers(&mut self, seat: u16, asks: Asks, is_free: &dyn Fn(Open) -> bool) -> Result<Says> {
        let no = |why: &str| Ok(Says::No(why.to_owned()));
        let Some(number) = self.seats.iter().find(|one| one.seat == seat).map(|one| one.number) else {
            return no("this server has no business here any more");
        };
        let Some(at) = self.machines.iter().position(|one| one.number == number) else {
            return no("the machine stands behind this front no more");
        };
        let is_here = self.machines[at].at == Some(seat);
        match asks {
            Asks::Opens { version, .. } if version != VERSION => no("the front has another version of ferry"),
            Asks::Opens { name, machine, doors, .. } => {
                if !is_here && self.machines[at].at.is_some() {
                    return no("the machine is on another server");
                }
                if let Err(error) = apart(&doors.iter().map(|open| open.door()).collect::<Vec<_>>()) {
                    return no(&format!("{error:#}"));
                }
                let mut others = self.machines.iter().filter(|one| one.number != number).flat_map(|one| &one.doors);
                if let Some(taken) = others.find(|other| doors.iter().any(|open| (open.protocol, open.outer) == (other.protocol, other.outer))) {
                    return no(&format!("its port {taken} is another machine's already"));
                }
                let before = &self.machines[at].doors;
                if let Some(taken) = doors.iter().find(|open| !before.contains(open) && !is_free(**open)) {
                    return no(&format!("a program on the front itself listens at its port {}", taken.outer));
                }
                self.machines[at] = Machine { number, name, address: machine, at: Some(seat), turn: 1, doors };
                Ok(Says::Done)
            }
            Asks::Lets { server } => {
                if !is_here {
                    return no("the machine is on another server");
                }
                // Asked twice, after an answer that was lost, or for another server, after a move that came to nothing.
                if let Some(one) = self.seats.iter().find(|one| one.number == number && one.server == server) {
                    return Ok(Says::Seat(one.seat));
                }
                self.seats.retain(|one| one.number != number || one.seat == seat);
                let new = self.free()?;
                self.seats.push(Seated { seat: new, server, number, may: true, from: None });
                Ok(Says::Seat(new))
            }
            Asks::Here { turn } => {
                let machine = &mut self.machines[at];
                if turn > machine.turn && machine.at.is_some() {
                    (machine.at, machine.turn) = (Some(seat), turn);
                    for one in self.seats.iter_mut().filter(|one| one.number == number) {
                        one.may = one.seat == seat;
                    }
                } else if !is_here {
                    // Whoever says something older has not heard that it was taken elsewhere since.
                    return no("the machine is on another server since");
                }
                Ok(Says::Done)
            }
            Asks::Where => Ok(Says::At { seat: self.machines[at].at, turn: self.machines[at].turn }),
            Asks::Leaves => {
                if is_here {
                    return no("the machine's packets are sent to this server");
                }
                self.seats.retain(|one| one.seat != seat);
                Ok(Says::Done)
            }
            Asks::Ends => {
                if !is_here {
                    return no("the machine is on another server");
                }
                self.remove(number);
                Ok(Says::Done)
            }
        }
    }

    fn remove(&mut self, number: u32) {
        self.machines.retain(|one| one.number != number);
        self.seats.retain(|one| one.number != number);
    }

    /// What the packet programs are to know.
    fn behinds(&self) -> Vec<Behind> {
        let behind = |one: &Machine| {
            Some(Behind {
                number: one.number,
                machine: one.address,
                at: Seat(one.at?),
                may: self.seats.iter().filter(|seated| seated.number == one.number && seated.may).map(|seated| Seat(seated.seat)).collect(),
                doors: one.doors.iter().map(|open| open.door()).collect(),
            })
        };
        self.machines.iter().filter_map(behind).collect()
    }

    /// Has this server itself say nothing at the open ports.
    fn is_silent(&self) -> Result<()> {
        let doors: Vec<_> = self.machines.iter().filter(|one| one.at.is_some()).flat_map(|one| one.doors.iter().map(|open| open.door())).collect();
        ferry_way::Front(self.number).is_silent_at(self.address, &doors)
    }

    pub fn said(&self) -> Vec<String> {
        let servers = ferry_way::Front(self.number).servers();
        let server = |at: u16| {
            let seated = self.seats.iter().find(|seated| seated.seat == at)?;
            servers.get(&seated.server).map(ToString::to_string)
        };
        let one = |one: &Machine| match one.at {
            Some(at) => format!(
                "{} ({}) at ports {}, on the server at {}",
                one.name,
                one.address,
                listed(&one.doors),
                server(at).unwrap_or_else(|| "an address that is not known yet".to_owned())
            ),
            None => format!("a place that no machine has taken yet, by the invitation with the number {:08x}", one.number),
        };
        self.machines.iter().map(one).collect()
    }
}

/// Reads the front, has it changed, and writes it down again when it is another by then.
fn changed<T>(does: impl FnOnce(&mut Stand) -> Result<T>) -> Result<T> {
    let _alone = alone("lock")?;
    let before = Stand::read()?.context("this server is no front any more")?;
    let mut stand = before.clone();
    let done = does(&mut stand)?;
    if stand != before {
        stand.keep()?;
    }
    Ok(done)
}

/// Takes the machine `name` from behind this front, as asked for here. Whether there was one.
pub fn ends(name: &str) -> Result<bool> {
    if Stand::read()?.is_none() {
        return Ok(false);
    }
    changed(|stand| {
        let of = |one: &&Machine| one.name == name || format!("{:08x}", one.number) == name;
        let Some(number) = stand.machines.iter().find(of).map(|one| one.number) else { return Ok(false) };
        stand.remove(number);
        Ok(true)
    })
}

/// Has this server be a front no more, and waits until nothing of it is left.
pub fn is_none() -> Result<()> {
    let number = {
        let _alone = alone("lock")?;
        let stand = Stand::read()?.context("this server is no front")?;
        if let Some(one) = stand.machines.iter().find(|one| one.at.is_some()) {
            bail!("{0} still stands behind it: say `ferry fronts --end {0}` on its server first", one.name);
        }
        std::fs::remove_file(file())?;
        stand.number
    };
    let since = Instant::now();
    while is_there(number) || std::path::Path::new("/etc/systemd/system").join(format!("{UNIT}.service")).exists() {
        ensure!(since.elapsed() < Duration::from_secs(20), "its service does not end: see `journalctl -u {UNIT}`");
        std::thread::sleep(Duration::from_millis(100));
    }
    eprintln!("This server is a front no more");
    Ok(())
}

/// Whether the front's lines are laid, and its programs at their places.
pub fn is_there(number: u32) -> bool {
    ferry_way::Front(number).is_laid()
}

/// What the kernel has been told of the front.
struct Told {
    front: ferry_way::Front,
    of: Mutex<Option<Stand>>,
    /// The seats whose servers have just said that they leave. Their lines stay for a moment, or they would not hear the answer.
    leaving: Mutex<Vec<(u16, Instant)>>,
}

/// How long such a line stays.
const LEAVING: Duration = Duration::from_secs(3);

impl Told {
    /// Has the kernel do what is written down. When this returns, the very next packet goes by it.
    fn tells(&self) -> Result<()> {
        let mut told = self.of.lock().unwrap_or_else(PoisonError::into_inner);
        let now = Stand::read()?.context("this server is no front any more")?;
        if told.as_ref() == Some(&now) {
            return Ok(());
        }
        let before = told.as_ref().map(|one| one.seats.clone()).unwrap_or_default();
        if let Err(error) = now.is_silent() {
            // It works without, but for the moments in which it starts.
            eprintln!("ferry: while this front starts, clients that say something then will lose their connections: {error:#}");
        }
        for one in now.seats.iter().filter(|one| !before.iter().any(|was| was.is(one))) {
            self.front.lets(Seat(one.seat), one.server, one.from)?;
        }
        self.front.knows(&now.behinds())?;
        let mut leaving = self.leaving.lock().unwrap_or_else(PoisonError::into_inner);
        leaving.retain(|(_, since)| since.elapsed() < LEAVING);
        let mut known = now.clone();
        for one in before.iter().filter(|one| !now.seats.iter().any(|is| is.is(one))) {
            if leaving.iter().any(|(seat, _)| *seat == one.seat) {
                // Told apart from what is written down, it is looked at again.
                known.seats.push(one.clone());
            } else {
                self.front.lets_no_more(Seat(one.seat), one.server);
            }
        }
        *told = Some(known);
        Ok(())
    }

    /// Writes down where the servers are heard from.
    fn finds(&self) -> Result<()> {
        let servers = self.front.servers();
        let is_new = |one: &Seated| servers.get(&one.server).is_some_and(|from| one.from != Some(*from));
        if !Stand::read()?.is_some_and(|stand| stand.seats.iter().any(is_new)) {
            return Ok(());
        }
        changed(|stand| {
            for one in &mut stand.seats {
                one.from = servers.get(&one.server).copied().or(one.from);
            }
            Ok(())
        })
    }

    /// One connection of a server, from its first word to its last.
    fn heard(&self, stream: TcpStream, from: Ipv4Addr) -> Result<()> {
        let (mut sends, mut reads) = both(stream, LOST)?;
        loop {
            let Ok(asks) = reads.words::<Asks>() else { return Ok(()) };
            let device = self.front.device();
            let is_here = matches!(asks, Asks::Here { .. });
            let leaves = matches!(asks, Asks::Leaves | Asks::Ends);
            trial::on(if is_here { "front-here" } else { "front-asked" }, &device);
            if leaves {
                let seat = Stand::read()?.and_then(|stand| stand.seats.iter().map(|one| one.seat).find(|seat| Seat(*seat).server() == from));
                self.leaving.lock().unwrap_or_else(PoisonError::into_inner).extend(seat.map(|seat| (seat, Instant::now())));
            }
            let said = changed(|stand| {
                let address = stand.address;
                let is_free = |open: Open| match open.protocol {
                    TCP => TcpListener::bind((address, open.outer)).is_ok(),
                    _ => UdpSocket::bind((address, open.outer)).is_ok(),
                };
                let seat = stand.seats.iter().map(|one| one.seat).find(|seat| Seat(*seat).server() == from);
                stand.answers(seat.unwrap_or(0), asks, &is_free)
            })?;
            trial::on(if is_here { "front-written" } else { "front-asked" }, &device);
            // It is true before it is said.
            self.tells()?;
            trial::on(if is_here { "front-sends" } else { "front-asked" }, &device);
            sends.say(&said)?;
        }
    }
}

/// Listens on the lines to the servers and nowhere else.
fn listens(device: &str) -> Result<TcpListener> {
    let port = WORDS.to_be();
    // SAFETY: plain system calls on a socket of its own, each with what it reads and that thing's size.
    let listener = unsafe {
        let fd = libc::socket(libc::AF_INET, libc::SOCK_STREAM | libc::SOCK_CLOEXEC, 0);
        ensure!(fd >= 0, "no socket: {}", std::io::Error::last_os_error());
        let listener = TcpListener::from_raw_fd(fd);
        let (yes, one) = (1 as libc::c_int, size_of::<libc::c_int>() as libc::socklen_t);
        let mut at: libc::sockaddr_in = std::mem::zeroed();
        (at.sin_family, at.sin_port) = (libc::AF_INET as u16, port);
        let done = libc::setsockopt(fd, libc::SOL_SOCKET, libc::SO_REUSEADDR, (&raw const yes).cast(), one) == 0
            && libc::setsockopt(fd, libc::SOL_SOCKET, libc::SO_BINDTODEVICE, device.as_ptr().cast(), device.len() as libc::socklen_t) == 0
            && libc::bind(fd, (&raw const at).cast(), size_of::<libc::sockaddr_in>() as libc::socklen_t) == 0
            && libc::listen(fd, 64) == 0;
        ensure!(done, "cannot listen on the lines: {}", std::io::Error::last_os_error());
        listener
    };
    listener.set_nonblocking(true)?;
    Ok(listener)
}

/// Has this server say nothing at the open ports from now on: done when it starts, before it has a network.
pub fn is_silent(number: u32) -> Result<()> {
    Stand::read()?.filter(|stand| stand.number == number).map_or(Ok(()), |stand| stand.is_silent())
}

/// The front's service: does what is written down, and hears the servers.
pub fn stands(number: u32) -> Result<()> {
    let Some(mut stand) = Stand::read()?.filter(|stand| stand.number == number) else {
        ferry_way::Front(number).take_away();
        // Whoever waits for the end of it waits for the last of these.
        forgotten(SILENT);
        forgotten(UNIT);
        return Ok(());
    };
    let front = ferry_way::Front(number);
    // A cloud may give a server another address when it starts.
    let (_, address) = card(Some(&stand.card))?;
    if address != stand.address {
        changed(|stand| {
            stand.address = address;
            Ok(())
        })?;
        stand.address = address;
        front.take_away();
    }
    // Laid anew only when it is not there: packets go through it.
    if !front.is_laid() {
        front.lay(stand.own, stand.port, &stand.card, stand.address)?;
    }
    let told = Arc::new(Told { front, of: Mutex::default(), leaving: Mutex::default() });
    told.tells()?;
    let listener = listens(&front.device())?;
    eprintln!("This front stands, reached at {}", stand.at);
    let mut looked = Instant::now();
    loop {
        match listener.accept() {
            Ok((stream, from)) => {
                stream.set_nonblocking(false)?;
                let (told, std::net::IpAddr::V4(from)) = (Arc::clone(&told), from.ip()) else { continue };
                std::thread::spawn(move || {
                    if let Err(error) = told.heard(stream, from) {
                        eprintln!("ferry: {error:#}");
                    }
                });
            }
            Err(error) if error.kind() == std::io::ErrorKind::WouldBlock => {
                std::thread::sleep(Duration::from_millis(20));
                if looked.elapsed() > Duration::from_millis(200) {
                    // What somebody here has changed by a command.
                    told.tells()?;
                    told.finds()?;
                    ensure!(front.is_laid(), "the front's lines are gone, and are laid anew");
                    looked = Instant::now();
                }
            }
            Err(error) => return Err(error.into()),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn stand() -> (Stand, u16) {
        let mut stand = Stand::new(1, "198.51.100.7:7700".parse().unwrap(), "eth0".into(), "10.0.0.5".parse().unwrap());
        let seat = stand.invites().unwrap().number as u16;
        assert_eq!(asks(&mut stand, seat, opens("shop", &["5432", "443:8443"])), Says::Done);
        (stand, seat)
    }

    fn asks(stand: &mut Stand, seat: u16, asks: Asks) -> Says {
        stand.answers(seat, asks, &|open| open.outer != 22).unwrap()
    }

    fn opens(name: &str, doors: &[&str]) -> Asks {
        Asks::Opens { version: VERSION, name: name.into(), machine: "10.64.7.2".parse().unwrap(), doors: doors.iter().map(|one| one.parse().unwrap()).collect() }
    }

    fn is_no(said: &Says) -> bool {
        matches!(said, Says::No(_))
    }

    /// Lets another server in, and answers its seat.
    fn let_in(stand: &mut Stand, by: u16, key: u8) -> u16 {
        match asks(stand, by, Asks::Lets { server: [key; 32] }) {
            Says::Seat(seat) => seat,
            other => panic!("{other:?}"),
        }
    }

    #[test]
    fn packets_go_to_the_new_server_once_that_one_says_so_and_never_back_by_something_older() {
        let (mut stand, old) = stand();
        let new = let_in(&mut stand, old, 7);
        assert_ne!(new, old);
        assert_eq!(stand.behinds()[0].at, Seat(old), "it was sent there before it ran there");
        assert_eq!(stand.behinds()[0].may.len(), 2);
        assert_eq!(asks(&mut stand, new, Asks::Here { turn: 2 }), Says::Done);
        assert_eq!(asks(&mut stand, new, Asks::Here { turn: 2 }), Says::Done, "said twice");
        assert_eq!((stand.behinds()[0].at, &stand.behinds()[0].may), (Seat(new), &vec![Seat(new)]), "the old one is still heard");
        assert!(is_no(&asks(&mut stand, old, Asks::Here { turn: 1 })) && is_no(&asks(&mut stand, old, Asks::Here { turn: 2 })));
        assert_eq!(asks(&mut stand, old, Asks::Where), Says::At { seat: Some(new), turn: 2 });
        // Somebody took it back at the old one, and the new one says only later that it had it.
        assert_eq!(asks(&mut stand, old, Asks::Here { turn: 3 }), Says::Done);
        assert!(is_no(&asks(&mut stand, new, Asks::Here { turn: 2 })));
        assert_eq!((stand.behinds()[0].at, &stand.behinds()[0].may), (Seat(old), &vec![Seat(old)]), "two are heard");
    }

    #[test]
    fn only_the_server_that_has_the_machine_lets_another_in_or_ends_it() {
        let (mut stand, old) = stand();
        let new = let_in(&mut stand, old, 7);
        assert!(is_no(&asks(&mut stand, new, Asks::Lets { server: [8; 32] })) && is_no(&asks(&mut stand, new, Asks::Ends)));
        assert_eq!(let_in(&mut stand, old, 7), new, "asked twice, it has one seat");
        let other = let_in(&mut stand, old, 9);
        assert!(is_no(&asks(&mut stand, new, Asks::Here { turn: 2 })) || other == new, "the one that did not get it is still let in");
        assert!(is_no(&asks(&mut stand, old, Asks::Leaves)), "the one it is on left");
        assert_eq!(asks(&mut stand, other, Asks::Leaves), Says::Done);
        assert_eq!(stand.behinds()[0].may, [Seat(old)]);
        assert_eq!(asks(&mut stand, old, Asks::Ends), Says::Done);
        assert!(stand.behinds().is_empty() && stand.seats.is_empty());
        assert!(is_no(&asks(&mut stand, old, Asks::Where)));
    }

    #[test]
    fn a_port_is_one_machines_alone_and_never_one_of_the_fronts_own() {
        let (mut stand, first) = stand();
        let second = stand.invites().unwrap().number as u16;
        assert_eq!(stand.behinds().len(), 1, "one that has not come yet has no ports");
        assert!(is_no(&asks(&mut stand, second, opens("other", &["80", "443"]))));
        assert!(is_no(&asks(&mut stand, second, opens("other", &["22"]))));
        assert!(is_no(&asks(&mut stand, second, opens("other", &["80:1", "81:1"]))));
        assert_eq!(asks(&mut stand, second, opens("other", &["80", "443/udp"])), Says::Done);
        assert!(is_no(&asks(&mut stand, 0, Asks::Where)) && first != second);
    }
}
