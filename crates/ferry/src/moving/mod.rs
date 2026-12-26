//! Moving: the machine itself goes to another cluster. It keeps its address, and what the world had open to it goes on: its
//! old server sends the packets after it until that has ended.
//!
//! Each of the two servers does its part in a service of its own, which is started again when it is killed and then goes on
//! from what it had written down (`record`).

mod new;
mod old;
mod record;
mod trial;
mod wire;

use std::net::{IpAddr, Ipv4Addr, SocketAddr};
use std::process::Command;
use std::str::FromStr;
use std::time::Duration;

use anyhow::{Context as _, Result, anyhow, bail, ensure};
use base64::Engine as _;
use base64::prelude::BASE64_URL_SAFE_NO_PAD as URL_SAFE_NO_PAD;

use crate::{cluster, say};
use record::{Record, Step};

/// How often each server asks whether the other is there, and after how long without an answer it is taken for lost.
const ALIVE: Duration = Duration::from_millis(500);
const LOST: Duration = Duration::from_secs(5);
/// The UDP port of the line when none is named.
const PORT: u16 = 7600;

/// The argument that makes ferry the service of one move.
pub const SERVICE: &str = "__move";

/// What to receive, and where.
#[derive(clap::Args)]
pub struct Receive {
    /// Where the old server reaches this one, as an address or address:port; the worker's own address when left out. The
    /// port is a UDP port, 7600 when left out
    #[arg(long)]
    at: Option<String>,
    /// The network the machine is put on, by name or id; found by the machine's address when left out
    #[arg(long)]
    network: Option<String>,
    /// Where the other end of the line sends from, when neither end can be reached unasked
    #[arg(long, hide = true)]
    from: Option<SocketAddr>,
    /// The UDP port here, when it is another than the one the old server reaches
    #[arg(long, hide = true)]
    port: Option<u16>,
}

/// What to move, and where to.
#[derive(clap::Args)]
pub struct Move {
    /// The machine, by its name or id
    machine: String,
    /// What `ferry receive` said on the new server
    to: Invitation,
    /// The UDP port to send from
    #[arg(long, hide = true)]
    port: Option<u16>,
}

/// Which moves to look at, or to end.
#[derive(clap::Args)]
pub struct Moves {
    /// Ends the forwarding of a machine that has moved away, and stops what is left of it here
    #[arg(long, value_name = "MACHINE")]
    end: Option<String>,
    /// Lets a machine go on here again whose new server is lost for good, though it may have run there
    #[arg(long, value_name = "MACHINE")]
    take_back: Option<String>,
}

/// What lets one old server send one machine to one new server.
#[derive(Clone, Debug, PartialEq)]
pub struct Invitation {
    number: u32,
    at: SocketAddr,
    /// The new server's public key, and the key the old server is to use.
    new: [u8; 32],
    old: [u8; 32],
}

impl std::fmt::Display for Invitation {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        let half = |bytes: [u8; 32]| URL_SAFE_NO_PAD.encode(bytes);
        write!(f, "{}#{:08x}.{}.{}", self.at, self.number, half(self.new), half(self.old))
    }
}

impl FromStr for Invitation {
    type Err = String;

    fn from_str(said: &str) -> Result<Self, String> {
        let read = || {
            let (at, rest) = said.split_once('#')?;
            let mut parts = rest.split('.');
            let number = u32::from_str_radix(parts.next()?, 16).ok()?;
            let mut key = || <[u8; 32]>::try_from(URL_SAFE_NO_PAD.decode(parts.next()?).ok()?).ok();
            let (new, old) = (key()?, key()?);
            parts.next().is_none().then_some(Self { number, at: at.parse().ok()?, new, old })
        };
        read().ok_or_else(|| "this is not what `ferry receive` says on the new server".to_owned())
    }
}

/// The name virtax gives the port of the card `net` of the machine `id` on this worker.
fn port_of(id: &str, net: &str) -> Result<String> {
    let mut prefix = "vx".to_owned();
    for process in std::fs::read_dir("/proc")?.flatten() {
        let Ok(line) = std::fs::read(process.path().join("cmdline")) else { continue };
        let words: Vec<_> = line.split(|byte| *byte == 0).map(String::from_utf8_lossy).collect();
        if words[0].ends_with("/virtax-worker")
            && let Some(at) = words.iter().position(|word| word == "--taps")
            && let Some(taps) = words.get(at + 1)
        {
            prefix = taps.to_string();
        }
    }
    let name = port_named(&prefix, id, net);
    ensure!(std::path::Path::new("/sys/class/net").join(&name).exists(), "virtax's port of this machine is not found: there is no device {name}");
    Ok(name)
}

fn port_named(prefix: &str, id: &str, net: &str) -> String {
    let hash = format!("{id}/{net}")
        .bytes()
        .fold(0x811c_9dc5_u32, |hash, byte| (hash ^ u32::from(byte)).wrapping_mul(0x0100_0193));
    let mut name = format!("{prefix}{hash:08x}");
    name.truncate(15);
    name
}

/// Whether `address` lies in `range`, such as 10.64.7.0/24.
fn within(range: &str, address: Ipv4Addr) -> bool {
    let read = || {
        let (base, prefix) = range.split_once('/')?;
        let (base, prefix): (Ipv4Addr, u32) = (base.parse().ok()?, prefix.parse().ok()?);
        let mask = u32::MAX.checked_shl(32u32.checked_sub(prefix)?).unwrap_or(0);
        Some(base.to_bits() & mask == address.to_bits() & mask)
    };
    read().unwrap_or(false)
}

fn number() -> Result<u32> {
    let mut bytes = [0; 4];
    std::io::Read::read_exact(&mut std::fs::File::open("/dev/urandom")?, &mut bytes)?;
    Ok(u32::from_le_bytes(bytes))
}

fn from_environment(name: &str) -> Result<String> {
    std::env::var(name).with_context(|| format!("set {name}: ferry asks the cluster's API"))
}

pub async fn receive(args: Receive) -> Result<()> {
    let client = cluster::connect().await?;
    let here = cluster::worker_here(&client).await?;
    if let Some(network) = &args.network {
        cluster::network(&client, Some(network)).await?;
    }
    let at = match &args.at {
        None => SocketAddr::new(here.at.parse::<IpAddr>().context("say --at: the worker's own address is none")?, PORT),
        Some(at) => at
            .parse()
            .or_else(|_| at.parse().map(|at: IpAddr| SocketAddr::new(at, PORT)))
            .map_err(|_| anyhow!("{at} is no address: say it as 203.0.113.9 or 203.0.113.9:7600"))?,
    };
    let (new, old) = (ferry_way::fresh_key(), ferry_way::fresh_key());
    let record = Record {
        number: number()?,
        old: false,
        step: Step::Waits,
        name: "its old server".to_owned(),
        machine: None,
        own: new,
        other: ferry_way::public(old),
        port: args.port.unwrap_or(at.port()),
        at: args.from,
        network: args.network,
        api: from_environment("VIRTAX_API")?,
        api_key: from_environment("VIRTAX_API_KEY")?,
        port_here: None,
        address: None,
        begun: false,
        said: String::new(),
        began: record::now(),
        measured: None,
    };
    record.keep()?;
    let invitation = Invitation { number: record.number, at, new: ferry_way::public(new), old };
    begin(&record)?;
    eprintln!("On the old server, say this with the name of the machine. Whoever has it can send this server one machine:");
    println!("ferry move MACHINE '{invitation}'");
    eprintln!("This server waits. It has to be reached at UDP port {} from there", at.port());
    follow(record.number).await
}

pub async fn move_(args: Move) -> Result<()> {
    let client = cluster::connect().await?;
    let machine = cluster::machine(&client, &args.machine).await?;
    let here = cluster::worker_here(&client).await?;
    cluster::is_here(&machine, &here.name)?;
    if machine.phase != virtax::Phase::Running {
        bail!("{} does not run", machine.name);
    }
    ensure!(Record::meant(machine.id.as_str()).is_err(), "{} moves already: see `ferry moves`", machine.name);
    let Invitation { number, at, new, old } = args.to;
    ensure!(Record::read(number).is_err(), "this was used before: say `ferry receive` on the new server again");
    let record = Record {
        number,
        old: true,
        step: Step::Copies,
        name: machine.name.clone(),
        machine: Some(machine.id.to_string()),
        own: old,
        other: new,
        port: args.port.unwrap_or(0),
        at: Some(at),
        network: None,
        api: from_environment("VIRTAX_API")?,
        api_key: from_environment("VIRTAX_API_KEY")?,
        port_here: None,
        address: None,
        begun: false,
        said: String::new(),
        began: record::now(),
        measured: None,
    };
    record.keep()?;
    begin(&record)?;
    follow(number).await
}

fn unit(number: u32) -> String {
    format!("ferry-move-{number:08x}")
}

/// Starts the service that does this server's part, apart from this terminal. It is started again whenever it is killed.
fn begin(record: &Record) -> Result<()> {
    let program = std::env::current_exe()?;
    let mut command = Command::new("systemd-run");
    command.args(["--quiet", "--collect", "--unit", &unit(record.number)]);
    command.arg(format!("--description=ferry moves {}", record.name));
    for property in ["Restart=on-failure", "RestartSec=50ms", "StartLimitIntervalSec=0", "Type=exec"] {
        command.args(["-p", property]);
    }
    for kept in ["FERRY_STEPS", "FERRY_MOVES", "FERRY_TRIAL", "FERRY_PROVE"] {
        if let Ok(value) = std::env::var(kept) {
            command.arg(format!("--setenv={kept}={value}"));
        }
    }
    let started = command.arg(program).arg(SERVICE).arg(record.number.to_string()).output();
    let started = started.context("systemd-run does not start, and a move needs it to go on when ferry is killed")?;
    ensure!(started.status.success(), "the move's service does not start: {}", String::from_utf8_lossy(&started.stderr).trim());
    Ok(())
}

/// The service of the move `number`.
pub fn service(number: u32) -> Result<()> {
    let record = Record::read(number)?;
    if record.step.is_last() {
        clean_up(&record);
        return Ok(());
    }
    // SAFETY: nothing else runs in this process yet.
    unsafe {
        std::env::set_var("VIRTAX_API", &record.api);
        std::env::set_var("VIRTAX_API_KEY", &record.api_key);
    }
    let runtime = tokio::runtime::Builder::new_multi_thread().enable_all().build()?;
    let ended = runtime.block_on(async {
        match record.old {
            true => old::go_on(record).await,
            false => new::go_on(record).await,
        }
    });
    // Its threads may still wait for a line that is cut.
    runtime.shutdown_background();
    ended
}

/// Takes the line away and forgets the keys once a move has come to its end.
fn clean_up(record: &Record) {
    record.line().take_away();
    let mut record = record.clone();
    (record.own, record.api_key) = ([0; 32], String::new());
    let _ = record.keep();
    let _ = std::fs::remove_file(record.wish());
}

/// Says what the service says, until the machine has moved or stays.
async fn follow(number: u32) -> Result<()> {
    let mut said = 0;
    let mut asked = false;
    loop {
        let record = Record::read(number)?;
        let words = std::fs::read(record.words()).unwrap_or_default();
        if words.len() > said {
            eprint!("{}", String::from_utf8_lossy(&words[said..]));
            said = words.len();
        }
        match record.step {
            Step::Runs | Step::Over => {
                println!("{}", record.machine.unwrap_or_default());
                return Ok(());
            }
            Step::Stays => bail!("{}", if record.old { "the machine did not move" } else { "nothing came" }),
            _ => {}
        }
        tokio::select! {
            () = tokio::time::sleep(Duration::from_millis(100)) => {}
            _ = tokio::signal::ctrl_c(), if !asked => {
                asked = true;
                std::fs::write(record.wish(), b"stay")?;
                eprintln!("It is asked to stay where it is");
            }
        }
    }
}

/// A machine whose move is not over, if there is one.
pub fn under_way() -> Result<Option<String>> {
    Ok(Record::all()?.into_iter().find(|one| !one.step.is_last()).map(|one| one.name))
}

pub async fn moves(args: Moves) -> Result<()> {
    if let Some(by) = &args.take_back {
        let record = Record::meant(by)?;
        ensure!(record.old && record.step == Step::Gone, "{by} is not held still here for a server that does not answer");
        std::fs::write(record.wish(), b"take back")?;
        return ends(record.number, "it is not taken back yet").await;
    }
    if let Some(by) = &args.end {
        let record = Record::meant(by)?;
        ensure!(record.old, "say this on the old server");
        ensure!(record.step == Step::Runs, "{by} has not moved yet");
        std::fs::write(record.wish(), b"end")?;
        return ends(record.number, "it is not ended yet").await;
    }
    let mut none = true;
    for record in Record::all()?.iter().filter(|one| !one.step.is_last()) {
        none = false;
        println!("{} ({:08x}): {}", record.name, record.number, record.said);
        if record.old && record.step == Step::Runs {
            match record.line().open()? {
                0 => println!("  nothing is open through this server any more: `ferry moves --end {}` ends the forwarding", record.name),
                1 => println!("  1 connection goes on through this server"),
                open => println!("  {open} connections go on through this server"),
            }
            if let Some(measured) = &record.measured {
                println!(
                    "  {} went over while it ran, {} while it was held still for {:.2} s",
                    say::size(measured.before),
                    say::size(measured.last),
                    measured.held
                );
            }
        }
    }
    if none {
        println!("No machine moves from here or to here");
    }
    Ok(())
}

/// Waits until the service has done what was wished.
async fn ends(number: u32, yet: &str) -> Result<()> {
    for _ in 0..600 {
        let record = Record::read(number)?;
        if record.step.is_last() {
            eprintln!("{}", record.said);
            return Ok(());
        }
        tokio::time::sleep(Duration::from_millis(100)).await;
    }
    bail!("{yet}: see `ferry moves`")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn an_invitation_is_read_as_it_was_written_and_nothing_else_is() {
        let one = Invitation { number: 0xa1, at: "203.0.113.9:7600".parse().unwrap(), new: [7; 32], old: [9; 32] };
        let written = one.to_string();
        assert_eq!(written.parse::<Invitation>().unwrap(), one);
        assert!(written[..written.len() - 1].parse::<Invitation>().is_err());
        assert!(format!("{written}.x").parse::<Invitation>().is_err());
        assert!("203.0.113.9:7600".parse::<Invitation>().is_err());
    }

    #[test]
    fn a_port_is_called_as_virtax_calls_it() {
        // Seen on a worker, for the machine that was there.
        assert_eq!(port_named("virtax-x", "mch_abc", "eth0"), "virtax-x8a59d67");
        assert!(port_named("vx", "mch_abc", "eth0").starts_with("vx8a59d67"));
    }

    #[test]
    fn an_address_is_found_in_its_range() {
        let address = "10.64.7.2".parse().unwrap();
        assert!(within("10.64.7.0/24", address) && within("10.64.0.0/10", address) && within("0.0.0.0/0", address));
        assert!(!within("10.64.8.0/24", address) && !within("10.64.7.3/32", address) && !within("all", address));
    }
}
