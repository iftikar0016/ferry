//! Moving: the machine itself goes to another cluster. It keeps its address, and what the world had open to it goes on: its
//! old server sends the packets after it until that has ended.
//!
//! Each of the two servers does its part in a service of its own, which is started again when it is killed and then goes on
//! from what it had written down (`record`).

pub(crate) mod new;
pub(crate) mod old;
pub(crate) mod record;
pub(crate) mod trial;
pub(crate) mod wire;

use std::net::{IpAddr, Ipv4Addr, SocketAddr};
use std::os::unix::process::CommandExt as _;
use std::path::PathBuf;
use std::process::Command;
use std::str::FromStr;
use std::time::Duration;

use anyhow::{Context as _, Result, anyhow, bail, ensure};
use base64::Engine as _;
use base64::prelude::BASE64_URL_SAFE_NO_PAD as URL_SAFE_NO_PAD;

use crate::cluster::{self, Traces};
use crate::fronting::passage::Passage;
use crate::{say, visiting};
use record::{Record, Step};
use tokio::signal::unix::{Signal, SignalKind, signal};
use virtax::Client;

/// How often each server asks whether the other is there, and after how long without an answer it is taken for lost.
const ALIVE: Duration = Duration::from_millis(500);
pub(crate) const LOST: Duration = Duration::from_secs(5);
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
    /// Ends the forwarding of a machine that has moved away, and stops what is left of it here. On the new server: when the
    /// old one is off for good
    #[arg(long, value_name = "MACHINE")]
    end: Option<String>,
    /// Waits until nothing needs this old server any more for a machine that has moved away: no connection goes through it, and a
    /// front, if there is one, sends elsewhere. Then ends the forwarding, and says that this server can be switched off
    #[arg(long, value_name = "MACHINE")]
    off: Option<String>,
    /// Lets a machine go on here again whose new server is lost for good, though it may have run there
    #[arg(long, value_name = "MACHINE")]
    take_back: Option<String>,
    /// Lets a machine go on here that has all come, and whose old server is lost for good, though it may run there
    #[arg(long, value_name = "MACHINE")]
    take_over: Option<String>,
}

/// What lets one old server send one machine to one new server.
#[derive(Clone, Debug, PartialEq)]
pub struct Invitation {
    pub(crate) number: u32,
    pub(crate) at: SocketAddr,
    /// The new server's public key, and the key the old server is to use.
    pub(crate) new: [u8; 32],
    pub(crate) old: [u8; 32],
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
pub(crate) fn port_of(id: &str, net: &str) -> Result<String> {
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

pub(crate) fn random() -> Result<u64> {
    let mut bytes = [0; 8];
    std::io::Read::read_exact(&mut std::fs::File::open("/dev/urandom")?, &mut bytes)?;
    // 0 says that there is none.
    Ok(u64::from_le_bytes(bytes) | 1)
}

pub(crate) fn from_environment(name: &str) -> Result<String> {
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
    let mut asks = Asks::listen()?;
    let record = Record {
        number: (random()? >> 32) as u32,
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
        who: 0,
        told: false,
        said: String::new(),
        began: record::now(),
        measured: None,
        steps: Vec::new(),
        since: None,
    };
    kept_and_begun(&record)?;
    // Nobody is told of an invitation that nobody waits behind.
    for _ in 0..100 {
        if Record::read(record.number)?.begun {
            break;
        }
        tokio::time::sleep(Duration::from_millis(100)).await;
    }
    if !Record::read(record.number)?.begun {
        end_service(record.number);
        bail!("the line is not laid: is UDP port {} taken, perhaps by another move (`ferry moves`)? `journalctl -u {}` says more", record.port, unit(record.number));
    }
    let invitation = Invitation { number: record.number, at, new: ferry_way::public(new), old };
    eprintln!("On the old server, say this with the name of the machine. Whoever has it can send this server one machine:");
    println!("ferry move MACHINE '{invitation}'");
    eprintln!("This server waits. It has to be reached at UDP port {} from there", at.port());
    follow(record.number, &mut asks).await
}

pub async fn move_(args: Move) -> Result<()> {
    let client = cluster::connect().await?;
    let machine = cluster::machine(&client, &args.machine).await?;
    let here = cluster::worker_here(&client).await?;
    cluster::is_here(&machine, &here.name)?;
    if visiting::is_away(machine.id.as_str())? {
        return visiting::goes_on_to(machine.id.as_str(), &args.to, args.port).await;
    }
    if machine.phase != virtax::Phase::Running {
        bail!("{} does not run", machine.name);
    }
    has_come(machine.id.as_str(), &machine.name).await?;
    let mut asks = Asks::listen()?;
    // Two at once would each take the machine for theirs. This is held until the record stands.
    let _alone = record::alone()?;
    let moves_already = |one: &Record| one.old && !matches!(one.step, Step::Over | Step::Stays) && one.machine.as_deref() == Some(machine.id.as_str());
    ensure!(!Record::all()?.iter().any(moves_already), "{} moves already: see `ferry moves`", machine.name);
    // Its tab could open in the middle of the move, and both would take the machine for theirs.
    ensure!(!visiting::is_on(machine.id.as_str())?, "{0} waits for its tab: end that first with `ferry visits --home {0}`", machine.name);
    let Invitation { number, at, new, old } = args.to;
    if let Ok(before) = Record::read(number) {
        // One that led to nothing may be used again: whether anything came by it, the new server knows.
        ensure!(before.old && before.step == Step::Stays && before.is_over(), "this was used before: say `ferry receive` on the new server again");
        // Its service may still be about to end, and would take the new one's file with it.
        let _ = systemd(&["stop", &unit(number)]);
        for left in [before.words(), before.wish()] {
            let _ = std::fs::remove_file(left);
        }
    }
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
        who: random()?,
        told: false,
        said: String::new(),
        began: record::now(),
        measured: None,
        steps: Vec::new(),
        since: None,
    };
    kept_and_begun(&record)?;
    follow(number, &mut asks).await
}

/// Whether this move brings the machine here and has not noted yet that it runs.
fn brings(one: &Record, machine: &str) -> bool {
    !one.old && one.machine.as_deref() == Some(machine) && matches!(one.step, Step::Copies | Step::Ready | Step::Go)
}

/// Waits until it is noted that a machine runs which has just come here. Until then the program that brought it would let it
/// go on once more when it is killed and started again: also when the machine has moved on meanwhile.
async fn has_come(machine: &str, name: &str) -> Result<()> {
    for _ in 0..COMING {
        if !Record::all()?.iter().any(|one| brings(one, machine)) {
            return Ok(());
        }
        tokio::time::sleep(Duration::from_millis(100)).await;
    }
    bail!("{name} has only just come here, and it is not noted yet that it runs: see `ferry moves`, and say this again")
}

/// How many tenths of a second a machine that has just come is waited for.
const COMING: u32 = 300;

/// Hears what would end this command: Ctrl-C, a request to end, and a terminal that is closed. From then on none of them ends
/// it between a record and the start of the service that carries it out. Nobody would ever end such a record, and its machine
/// could neither move nor visit any more.
pub(crate) struct Asks {
    interrupt: Signal,
    end: Signal,
    /// Not listened to when whoever started this command wants it to outlast its terminal, as with nohup.
    closed: Option<Signal>,
}

impl Asks {
    pub fn listen() -> Result<Self> {
        // SAFETY: only asks what is done now, and the answer has room.
        let outlasts = unsafe {
            let mut now: libc::sigaction = std::mem::zeroed();
            libc::sigaction(libc::SIGHUP, std::ptr::null(), &raw mut now) == 0 && now.sa_sigaction == libc::SIG_IGN
        };
        let closed = if outlasts { None } else { Some(signal(SignalKind::hangup())?) };
        Ok(Self { interrupt: signal(SignalKind::interrupt())?, end: signal(SignalKind::terminate())?, closed })
    }

    /// Whether any of them has come by now.
    pub async fn came(&mut self) -> bool {
        let any = async {
            tokio::select! {
                _ = self.interrupt.recv() => {}
                () = is_ended(&mut self.end, &mut self.closed) => {}
            }
        };
        tokio::time::timeout(Duration::from_millis(5), any).await.is_ok()
    }
}

/// Waits for the request to end, or for the terminal to be closed.
async fn is_ended(end: &mut Signal, closed: &mut Option<Signal>) {
    let closed = async {
        match closed {
            Some(closed) => closed.recv().await,
            None => std::future::pending().await,
        }
    };
    tokio::select! {
        _ = end.recv() => {}
        _ = closed => {}
    }
}

fn unit(number: u32) -> String {
    format!("ferry-move-{number:08x}")
}

fn unit_file(number: u32) -> PathBuf {
    PathBuf::from("/etc/systemd/system").join(format!("{}.service", unit(number)))
}

pub(crate) fn systemd(words: &[&str]) -> Result<()> {
    // In a group of its own: a Ctrl-C in the terminal is for ferry, and would end this one in the middle too.
    let done = Command::new("systemctl").args(words).process_group(0).output();
    let done = done.context("systemctl does not start, and a move needs systemd to go on when ferry is killed")?;
    ensure!(done.status.success(), "systemctl {}: {}", words.join(" "), String::from_utf8_lossy(&done.stderr).trim());
    Ok(())
}

/// Whether systemd has this service, also when it is about to start it again.
pub(crate) fn is_there(unit: &str) -> bool {
    let done = Command::new("systemctl").args(["show", "--value", "--property=ActiveState", unit]).process_group(0).output();
    // Who cannot be asked is taken to have it.
    done.map_or(true, |done| !matches!(String::from_utf8_lossy(&done.stdout).trim(), "inactive" | "failed"))
}

/// Writes the record down and starts its service. When that does not start, nothing stays of it.
fn kept_and_begun(record: &Record) -> Result<()> {
    record.keep()?;
    trial::at("move-kept", &record.line());
    begin(record).inspect_err(|_| end_service(record.number))
}

/// Starts the service that does this server's part, apart from this terminal. It is started again whenever it is killed, and
/// also when the server is.
pub(crate) fn begin(record: &Record) -> Result<()> {
    let program = std::env::current_exe()?;
    let kept: String = ["FERRY_STEPS", "FERRY_MOVES", "FERRY_TRIAL", "FERRY_PROVE"]
        .iter()
        .filter_map(|name| Some(format!("Environment={name}={}\n", std::env::var(name).ok()?)))
        .collect();
    let text = format!(
        "[Unit]\nDescription=ferry move {:08x}\nAfter=network-online.target virtax-worker.service\nWants=network-online.target\nStartLimitIntervalSec=0\n\n\
         [Service]\nType=exec\nExecStart={} {SERVICE} {}\nRestart=on-failure\nRestartSec=50ms\n{kept}\n\
         [Install]\nWantedBy=multi-user.target\n",
        record.number,
        program.display(),
        record.number
    );
    std::fs::write(unit_file(record.number), text).context("the move's service is not written")?;
    systemd(&["daemon-reload"])?;
    systemd(&["enable", "--quiet", "--now", &unit(record.number)])
}

/// Has the service not be started again.
fn forget_service(number: u32) {
    let _ = systemd(&["disable", "--quiet", &unit(number)]);
    let _ = std::fs::remove_file(unit_file(number));
}

/// Ends a service that could not even begin, and everything of its move.
fn end_service(number: u32) {
    let _ = systemd(&["stop", &unit(number)]);
    if let Ok(mut record) = Record::read(number) {
        (record.step, record.told) = (Step::Stays, true);
        let _ = record.keep();
        clean_up(&record);
    }
}

/// The service of the move `number`.
pub fn service(number: u32) -> Result<()> {
    let record = Record::read(number)?;
    if record.is_over() {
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
    if ended.is_err() {
        // It is started again at once, and what failed may need a moment, such as a cluster that has just been started.
        std::thread::sleep(Duration::from_secs(1));
    }
    ended
}

/// Takes the line away and forgets the keys once a move has come to its end.
fn clean_up(record: &Record) {
    record.line().take_away();
    let mut record = record.clone();
    (record.own, record.api_key) = ([0; 32], String::new());
    let _ = record.keep();
    let _ = std::fs::remove_file(record.wish());
    forget_service(record.number);
}

/// Says what the service says, until the machine has moved or stays.
async fn follow(number: u32, asks: &mut Asks) -> Result<()> {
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
            _ = asks.interrupt.recv(), if !asked => {
                asked = true;
                record.wished("stay")?;
                eprintln!("It is asked to stay where it is");
            }
            () = is_ended(&mut asks.end, &mut asks.closed) => bail!("only this command is ended. The rest goes on: see `ferry moves`"),
        }
    }
}

/// The label of what ferry makes in a cluster for the move `number`.
pub(crate) fn label(number: u32) -> String {
    format!("move-{number:08x}")
}

/// Removes everything that ferry has made in the cluster for a move, also what a ferry that was killed did not write down.
pub(crate) async fn tidy(client: &Client, number: u32) -> Result<()> {
    let ours = |labels: &std::collections::BTreeMap<String, String>| labels.get("ferry") == Some(&label(number));
    let mut traces = Traces::new(client);
    for machine in client.machines().list().await?.iter().filter(|one| ours(&one.labels)) {
        traces.machine(&machine.id);
    }
    for point in client.points().list().await?.iter().filter(|one| ours(&one.labels)) {
        traces.point(&point.id);
    }
    traces.remove().await?;
    // Those that no machine had yet.
    let mut traces = Traces::new(client);
    for disk in client.disks().list().await?.iter().filter(|one| ours(&one.labels)) {
        traces.disk(&disk.id);
    }
    traces.remove().await
}

/// Leads the machine's packets again when their way is gone, as after a restart of the server.
fn keep_way(record: &Record) {
    let line = record.line();
    let (Some(port), Some(address)) = (&record.port_here, record.address) else { return };
    let passage = Passage::of_move(record.number).unwrap_or_default();
    let led = || -> Result<()> {
        let anew = !line.has_way();
        if anew {
            line.lead(port, address)?;
        }
        if !record.old && anew {
            line.forward(true)?;
        }
        // Before the old place sends on what came there itself: nothing that came by the front is to be taken for that.
        passage.map_or(Ok(()), |passage| passage.ways(Some(record), anew))?;
        if record.old {
            // Said whatever was there: a ferry may have been killed before it could.
            line.forward(true)?;
            line.is_gone(true)?;
        }
        Ok(())
    };
    if let Err(error) = led() {
        eprintln!("ferry: the machine's packets have no way here yet: {error:#}");
    }
}

/// Whether this machine is on its way by a move, or has one behind it that is not over yet.
pub fn is_on(machine: &str) -> Result<bool> {
    Ok(Record::all()?.iter().any(|one| one.machine.as_deref() == Some(machine) && !one.is_over()))
}

/// A machine whose move is not over, if there is one.
pub fn under_way() -> Result<Option<String>> {
    Ok(Record::all()?.into_iter().find(|one| !one.is_over()).map(|one| one.name))
}

pub async fn moves(args: Moves) -> Result<()> {
    if let Some(by) = &args.take_back {
        let record = Record::meant(by)?;
        ensure!(record.old && record.step == Step::Gone, "{by} is not held still here for a server that does not answer");
        record.wished("take back")?;
        return ends(record.number, "it is not taken back yet", |now| now.step == Step::Stays).await;
    }
    if let Some(by) = &args.take_over {
        let record = Record::meant(by)?;
        ensure!(!record.old && record.step == Step::Ready, "{by} is not held still here for a server that says nothing");
        record.wished("take over")?;
        return ends(record.number, "it does not go on yet", |now| now.step == Step::Runs).await;
    }
    if let Some(by) = &args.off {
        let record = Record::meant(by)?;
        ensure!(record.old && record.step == Step::Runs, "{by} has not moved away from here");
        record.wished("off")?;
        return is_off(record.number).await;
    }
    if let Some(by) = &args.end {
        let record = Record::meant(by)?;
        if never_began(&record) {
            end_service(record.number);
            eprintln!("It had never begun, and nothing is left of it");
            return Ok(());
        }
        ensure!(matches!(record.step, Step::Runs | Step::Stays), "{by} has not moved yet");
        record.wished("end")?;
        return ends(record.number, "it is not ended yet", Record::is_over).await;
    }
    let mut none = true;
    for record in Record::all()?.iter().filter(|one| !one.is_over()) {
        none = false;
        println!("{} ({:08x}): {}", record.name, record.number, record.said);
        if never_began(record) {
            println!("  it never began, and nothing carries it out: `ferry moves --end {:08x}` takes it away", record.number);
        }
        if record.old && record.step == Step::Runs {
            let all = record.line().through()?;
            match all.len() {
                0 => println!("  nothing goes through this server any more: `ferry moves --off {}` ends the forwarding and says when it can be switched off", record.name),
                1 => println!("  1 connection goes on through this server"),
                open => println!("  {open} connections go on through this server"),
            }
            for one in all.iter().take(5) {
                println!("    {one}, silent for {} s", one.quiet.as_secs());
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
        if !record.steps.is_empty() {
            println!("  the handover here, in seconds: {}", record.times_said());
        }
    }
    if none {
        println!("No machine moves from here or to here");
    }
    Ok(())
}

/// Whether the command that wanted this move was killed before its service was there. Nothing has happened then.
fn never_began(record: &Record) -> bool {
    !record.begun && !is_there(&unit(record.number))
}

/// Says what the old server is still needed for, until it is needed for nothing.
async fn is_off(number: u32) -> Result<()> {
    let mut said = String::new();
    loop {
        let record = Record::read(number)?;
        if record.said != said {
            said.clone_from(&record.said);
            eprintln!("{said}");
        }
        if record.is_over() {
            return Ok(());
        }
        tokio::select! {
            () = tokio::time::sleep(Duration::from_millis(100)) => {}
            _ = tokio::signal::ctrl_c(), if record.is_wished("off") => {
                let _ = std::fs::remove_file(record.wish());
                bail!("this server stays on for {}", record.name);
            }
        }
    }
}

/// Waits until the service has done what was wished.
async fn ends(number: u32, yet: &str, is_done: impl Fn(&Record) -> bool) -> Result<()> {
    for _ in 0..600 {
        let record = Record::read(number)?;
        if is_done(&record) {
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
    fn of_several_moves_each_machine_is_found() {
        let folder = tempfile::tempdir().unwrap();
        record::FOLDER.set(Some(folder.path().to_owned()));
        for (number, machine, step) in [(1, "mch_a", Step::Copies), (2, "mch_b", Step::Runs), (3, "mch_c", Step::Over)] {
            let mut one = record::sample(number, step);
            one.machine = Some(machine.to_owned());
            one.keep().unwrap();
        }
        assert!(is_on("mch_a").unwrap() && is_on("mch_b").unwrap());
        assert!(!is_on("mch_c").unwrap() && !is_on("mch_d").unwrap());
    }

    #[test]
    fn a_machine_moves_on_only_when_it_is_noted_that_it_runs() {
        for (step, not_yet) in [(Step::Copies, true), (Step::Ready, true), (Step::Go, true), (Step::Runs, false), (Step::Stays, false), (Step::Over, false)] {
            let mut one = record::sample(1, step);
            assert!(!brings(&one, "mch_a"), "it leaves from here");
            one.old = false;
            assert_eq!((brings(&one, "mch_a"), brings(&one, "mch_b")), (not_yet, false), "{step:?}");
        }
    }

    #[tokio::test(flavor = "multi_thread")]
    async fn a_command_outlasts_what_would_end_it_and_hears_of_it() {
        for ends in [libc::SIGINT, libc::SIGTERM, libc::SIGHUP] {
            let mut asks = Asks::listen().unwrap();
            assert!(!asks.came().await);
            // SAFETY: a signal to this process itself, which listens.
            unsafe { libc::raise(ends) };
            let mut came = false;
            for _ in 0..200 {
                came = came || asks.came().await;
            }
            assert!(came, "{ends} was not heard");
        }
    }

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
