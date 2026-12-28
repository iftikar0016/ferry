//! A front: a small server that stands before a machine's own. Clients connect to its address, and it sends their packets on to
//! whatever server the machine is on. So the machine can move, and its old server be switched off, while those who came by the
//! front stay connected.
//!
//! The front itself (`stand`) needs no virtax. A server that has a machine behind a front keeps its end of that in a service of
//! its own (`passage`). Whose the machine is, only the two servers of a move settle between them (`moving::record`). The front
//! follows: it hears from the server on which the machine runs, and only then sends there. Until it has heard, the old server
//! sends on what still comes to it.

pub(crate) mod passage;
pub(crate) mod stand;

use std::net::{IpAddr, Ipv4Addr, SocketAddr};
use std::path::{Path, PathBuf};
use std::process::Command;
use std::str::FromStr;
use std::time::{Duration, Instant};

use anyhow::{Context as _, Result, anyhow, bail, ensure};
use ferry_way::{Door, TCP, UDP};
use serde::{Deserialize, Serialize};

use crate::moving::{self, Invitation, systemd};
use crate::{cluster, visiting};
use passage::Passage;
use stand::Stand;

/// The arguments that make ferry the service of a front, and of a server with a machine behind one.
pub const STANDS: &str = "__front";
pub const KEEPS: &str = "__behind";
/// And the one that has a front say nothing itself while it starts.
pub const SILENT: &str = "__silent";

/// Where all of this is written down.
const FRONTS: &str = "/var/lib/ferry/fronts";
/// The UDP port of a front's lines when none is named, and where it listens to its servers: on those lines alone.
const PORT: u16 = 7700;
const WORDS: u16 = 7701;
/// The version of what a front and its servers say to each other.
const VERSION: u32 = 1;

#[cfg(test)]
thread_local! {
    /// Where a test keeps what it writes down.
    static FOLDER: std::cell::RefCell<Option<PathBuf>> = const { std::cell::RefCell::new(None) };
}

fn folder() -> PathBuf {
    #[cfg(test)]
    if let Some(folder) = FOLDER.with_borrow(Clone::clone) {
        return folder;
    }
    std::env::var_os("FERRY_FRONTS").map_or_else(|| FRONTS.into(), PathBuf::from)
}

/// Held by whoever changes something here, for as long as the file is open.
fn alone(name: &str) -> Result<std::fs::File> {
    use std::os::unix::fs::DirBuilderExt as _;
    std::fs::DirBuilder::new().recursive(true).mode(0o700).create(folder())?;
    let file = std::fs::File::create(folder().join(name))?;
    file.lock()?;
    Ok(file)
}

/// A port that is open at the front, and the machine's port behind it.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Open {
    pub protocol: u8,
    pub outer: u16,
    pub inner: u16,
}

impl Open {
    fn door(self) -> Door {
        Door { protocol: self.protocol, outer: self.outer, inner: self.inner }
    }
}

impl std::fmt::Display for Open {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "{}", self.outer)?;
        if self.inner != self.outer {
            write!(f, ":{}", self.inner)?;
        }
        if self.protocol == UDP { write!(f, "/udp") } else { Ok(()) }
    }
}

impl FromStr for Open {
    type Err = String;

    fn from_str(said: &str) -> Result<Self, String> {
        let read = || {
            let (ports, protocol) = said.split_once('/').unwrap_or((said, "tcp"));
            let protocol = match protocol {
                "tcp" => TCP,
                "udp" => UDP,
                _ => return None,
            };
            let (outer, inner) = ports.split_once(':').unwrap_or((ports, ports));
            let (outer, inner) = (outer.parse().ok()?, inner.parse().ok()?);
            (outer != 0 && inner != 0).then_some(Self { protocol, outer, inner })
        };
        read().ok_or_else(|| "say a port as 5432, as 443:8443 when the machine's own is another, or as 53/udp".to_owned())
    }
}

fn listed(doors: &[Open]) -> String {
    doors.iter().map(ToString::to_string).collect::<Vec<_>>().join(", ")
}

/// What a front says to have a server come to it: like the invitation to a move, with the seat for its number.
#[derive(Clone, Debug, PartialEq)]
pub struct Invited(Invitation);

impl FromStr for Invited {
    type Err = String;

    fn from_str(said: &str) -> Result<Self, String> {
        said.parse().map(Self).map_err(|_| "this is not what `ferry front` says on the front".to_owned())
    }
}

/// What a server says to a front. Which server it is, the line itself says.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub(crate) enum Asks {
    /// Its machine is to stand behind the front, with these ports open.
    Opens { version: u32, name: String, machine: Ipv4Addr, doors: Vec<Open> },
    /// The machine is on its way to a server with this public key.
    Lets { server: [u8; 32] },
    /// The machine runs on the server that says so, for the `turn`th time that it is somewhere.
    Here { turn: u64 },
    /// Where the machine is, as the front knows it.
    Where,
    /// The server that says so has nothing to do with the machine any more.
    Leaves,
    /// The machine stands behind the front no more.
    Ends,
}

/// What a front answers.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub(crate) enum Says {
    Done,
    /// The seat of a server that was let in.
    Seat(u16),
    /// The seat of the server that the machine's packets are sent to, and by which turn.
    At { seat: Option<u16>, turn: u64 },
    No(String),
}

/// What to stand before, and where.
#[derive(clap::Args)]
pub struct Front {
    /// Where clients and the machines' servers reach this one, as an address or address:port. The port is a UDP port, 7700 when
    /// left out. Needed the first time alone
    #[arg(long)]
    at: Option<String>,
    /// The network card that clients come in by; the one that leads to the internet when left out
    #[arg(long)]
    card: Option<String>,
    /// Has this server be a front no more. No machine may stand behind it
    #[arg(long, conflicts_with_all = ["at", "card"])]
    end: bool,
}

/// What to put behind a front.
#[derive(clap::Args)]
pub struct Behind {
    /// The machine, by its name or id
    machine: String,
    /// What `ferry front` said on the front
    front: Invited,
    /// A port to open at the front: 5432, or 443:8443 when the machine's own is another, or 53/udp. Nothing else is open
    #[arg(long, required = true, value_name = "PORT")]
    open: Vec<Open>,
}

/// Which fronts to look at, or to end.
#[derive(clap::Args)]
pub struct Fronts {
    /// Takes a machine from behind its front: the ports that were open for it are closed, and what came by them breaks
    #[arg(long, value_name = "MACHINE")]
    end: Option<String>,
}

/// The network card that leads to the internet, and this server's address on it.
fn card(asked: Option<&str>) -> Result<(String, Ipv4Addr)> {
    let ip = |words: &[&str]| -> Result<String> {
        let done = Command::new("ip").args(words).output().context("the program ip does not start")?;
        ensure!(done.status.success(), "ip {}: {}", words.join(" "), String::from_utf8_lossy(&done.stderr).trim());
        Ok(String::from_utf8_lossy(&done.stdout).into_owned())
    };
    let after = |said: &str, word: &str| said.split_whitespace().skip_while(|one| *one != word).nth(1).map(str::to_owned);
    let (name, address) = match asked {
        Some(name) => (name.to_owned(), after(&ip(&["-4", "-o", "addr", "show", "dev", name])?, "inet")),
        None => {
            let said = ip(&["-4", "route", "get", "1.1.1.1"])?;
            (after(&said, "dev").context("no network card leads to the internet: say one with --card")?, after(&said, "src"))
        }
    };
    let address = address.with_context(|| format!("the network card {name} has no IPv4 address"))?;
    Ok((name, address.split('/').next().unwrap_or_default().parse()?))
}

pub fn front(args: Front) -> Result<()> {
    if args.end {
        return stand::is_none();
    }
    // Nobody else writes it meanwhile.
    let kept = alone("lock")?;
    let mut stand = match Stand::read()? {
        Some(stand) => {
            ensure!(args.at.is_none() && args.card.is_none(), "this server is a front already, at {}: say `ferry front` alone for one more machine", stand.at);
            stand
        }
        None => {
            let at = args.at.as_deref().context("say --at: where clients and the machines' servers reach this server")?;
            let at: SocketAddr = at
                .parse()
                .or_else(|_| at.parse().map(|at: IpAddr| SocketAddr::new(at, PORT)))
                .map_err(|_| anyhow!("{at} is no address: say it as 198.51.100.7 or 198.51.100.7:7700"))?;
            let (card, address) = card(args.card.as_deref())?;
            Stand::new((moving::random()? >> 32) as u32, at, card, address)
        }
    };
    let invitation = stand.invites()?;
    stand.keep()?;
    drop(kept);
    let (unit, number) = (stand::UNIT, stand.number.to_string());
    // As a firewall is started: before the network is, and waited for.
    let silent = format!(
        "[Unit]\nDescription=ferry front, silent until it stands\nDefaultDependencies=no\nRequiresMountsFor={} /usr/local/bin\nBefore=network-pre.target shutdown.target\nWants=network-pre.target\nConflicts=shutdown.target\n\n\
         [Service]\nType=oneshot\nRemainAfterExit=yes\nExecStart={} {SILENT} {number}\n\n[Install]\nWantedBy=sysinit.target\n",
        folder().display(),
        std::env::current_exe()?.display()
    );
    enabled(stand::SILENT, &silent)?;
    installed(unit, "ferry front", &[STANDS, &number], "")?;
    // Nobody is told of an invitation that nobody waits behind.
    let since = Instant::now();
    while !stand::is_there(stand.number) {
        ensure!(since.elapsed() < Duration::from_secs(10), "the front does not stand: is UDP port {} taken? `journalctl -u {unit}` says more", stand.port);
        std::thread::sleep(Duration::from_millis(50));
    }
    eprintln!("On the machine's server, say this with the name of the machine and the ports to open here. It is good for one machine:");
    println!("ferry behind MACHINE '{invitation}' --open PORT");
    eprintln!("This server has to be reached at UDP port {} from there, and from every server the machine moves to", stand.at.port());
    Ok(())
}

pub async fn behind(args: Behind) -> Result<()> {
    let client = cluster::connect().await?;
    let machine = cluster::machine(&client, &args.machine).await?;
    let here = cluster::worker_here(&client).await?;
    cluster::is_here(&machine, &here.name)?;
    let id = machine.id.as_str();
    ensure!(machine.phase == virtax::Phase::Running, "{} does not run", machine.name);
    // No move begins meanwhile, and none may be under way: it would not know of the front.
    let _alone = moving::record::alone()?;
    ensure!(!visiting::is_on(id)?, "{0} is on a visit, or waits for its tab, and a machine behind a front cannot visit one yet: end that first with `ferry visits --home {0}`", machine.name);
    let moves = |one: &moving::record::Record| one.machine.as_deref() == Some(id) && !one.is_over();
    ensure!(!moving::record::Record::all()?.iter().any(moves), "{} moves, or has moved and its old server still sends on: see `ferry moves`", machine.name);
    if let Some(one) = Passage::of(id)? {
        bail!("{} stands behind {} already: `ferry fronts --end {}` ends that", machine.name, one.reached(), one.name);
    }
    ferry_way::apart(&args.open.iter().map(|open| open.door()).collect::<Vec<_>>())?;
    let nets: Vec<_> = machine.shape.nets().cloned().collect();
    ensure!(nets.len() == 1, "ferry puts machines with one network card behind a front, and {} has {}", machine.name, nets.len());
    let address: Ipv4Addr = nets[0].address.as_deref().context("the machine has no address yet")?.parse()?;
    let Invited(Invitation { number, at, new, old }) = args.front;
    let seat = u16::try_from(number)?;
    let mut passage = Passage::new((moving::random()? >> 32) as u32, seat.into(), new, at, old, &machine.name, args.open);
    (passage.seat, passage.machine, passage.card, passage.address) = (seat, Some(id.to_owned()), nets[0].name.clone(), Some(address));
    passage.opens()?;
    installed(&passage.unit(), &format!("ferry front of {}", passage.name), &[KEEPS, &passage.id.to_string()], "After=virtax-worker.service
")?;
    eprintln!("{} is reached at {} from now on, at {}. Whoever connects there stays connected when it moves", passage.name, passage.reached(), listed(&passage.doors));
    Ok(())
}

pub fn fronts(args: Fronts) -> Result<()> {
    if let Some(name) = &args.end {
        if let Some(passage) = Passage::meant(name)? {
            return passage.ends();
        }
        ensure!(stand::ends(name)?, "no machine called {name} stands behind a front here");
        eprintln!("{name} stands behind this front no more");
        return Ok(());
    }
    let passages = Passage::all()?;
    for passage in &passages {
        println!("{}", passage.said());
    }
    let stand = Stand::read()?;
    if let Some(stand) = &stand {
        println!("This server is a front, reached at {}", stand.at);
        for line in stand.said() {
            println!("  {line}");
        }
    }
    if passages.is_empty() && stand.is_none() {
        println!("No machine stands behind a front here, and this server is none");
    }
    Ok(())
}

/// Whether this server is a front, or has a machine behind one, in words.
pub fn under_way() -> Result<Option<String>> {
    if let Some(passage) = Passage::all()?.first() {
        return Ok(Some(format!("{} stands behind a front", passage.name)));
    }
    Ok(Stand::read()?.map(|_| "this server is a front".to_owned()))
}

fn unit_file(unit: &str) -> PathBuf {
    Path::new("/etc/systemd/system").join(format!("{unit}.service"))
}

/// Starts ferry as a service that is started again whenever it is killed, and also when the server is.
fn installed(unit: &str, what: &str, does: &[&str], after: &str) -> Result<()> {
    let program = std::env::current_exe()?;
    let kept: String = ["FERRY_FRONTS", "FERRY_MOVES", "FERRY_TRIAL"]
        .iter()
        .filter_map(|name| Some(format!("Environment={name}={}\n", std::env::var(name).ok()?)))
        .collect();
    let text = format!(
        "[Unit]\nDescription={what}\nAfter=network-online.target\n{after}Wants=network-online.target\nStartLimitIntervalSec=0\n\n\
         [Service]\nType=exec\nExecStart={} {}\nRestart=on-failure\nRestartSec=50ms\n{kept}\n[Install]\nWantedBy=multi-user.target\n",
        program.display(),
        does.join(" ")
    );
    enabled(unit, &text)
}

fn enabled(unit: &str, text: &str) -> Result<()> {
    std::fs::write(unit_file(unit), text).context("the service is not written")?;
    systemd(&["daemon-reload"])?;
    systemd(&["enable", "--quiet", "--now", unit])
}

/// Has a service not be started again. It ends by itself.
fn forgotten(unit: &str) {
    let _ = systemd(&["disable", "--quiet", unit]);
    let _ = std::fs::remove_file(unit_file(unit));
}

/// The service of a front, or of a server with a machine behind one. An error ends it, and it is started again.
pub fn service(which: &str, number: u32) -> Result<()> {
    if which == SILENT {
        return stand::is_silent(number);
    }
    let ended = if which == STANDS { stand::stands(number) } else { passage::keeps(number) };
    if ended.is_err() {
        std::thread::sleep(Duration::from_secs(1));
    }
    ended
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_port_is_read_as_it_is_said() {
        let open = |protocol, outer, inner| Open { protocol, outer, inner };
        for (said, is) in [("5432", open(TCP, 5432, 5432)), ("443:8443", open(TCP, 443, 8443)), ("53/udp", open(UDP, 53, 53)), ("53:5353/udp", open(UDP, 53, 5353))] {
            assert_eq!(said.parse::<Open>().unwrap(), is);
            assert_eq!(is.to_string(), said);
        }
        for wrong in ["", "0", "80:", ":80", "80/icmp", "70000", "80:0", "80-90"] {
            assert!(wrong.parse::<Open>().is_err(), "{wrong}");
        }
    }
}
