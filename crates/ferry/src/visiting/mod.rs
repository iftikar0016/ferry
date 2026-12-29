//! Visiting: the machine itself goes into a browser tab, runs there for a while, and comes home. Whoever is connected to it
//! stays connected: its server sends their packets after it, and lets its answers out once it has everything the machine has
//! changed before them. So whenever the tab ends, the machine goes on at its server, and nobody has heard of anything that is
//! lost.

#[cfg(test)]
mod bare;
mod card;
mod elsewhere;
mod log;
mod record;
mod shadow;
mod shut;
mod stay;
mod tab;
mod web;

use std::net::SocketAddr;
use std::path::PathBuf;
use std::time::Duration;

use anyhow::{Context as _, Result, bail, ensure};
use ferry_bill::Key;

use crate::fronting::passage::Passage;
use crate::moving::{self, from_environment};
use crate::{cluster, page, say};
use record::{Measured, Step, Visit};

/// How long a tab may say nothing until it is taken for lost.
const LOST: Duration = Duration::from_secs(5);
/// The wish that the machine goes on without what it did in the tab.
const GIVE_UP: &[u8] = b"give up";
/// The argument that makes ferry the service of one visit.
pub const SERVICE: &str = "__visit";

/// Which machine goes, and where its page is.
#[derive(clap::Args)]
pub struct Goes {
    /// The machine, by its name or id
    machine: String,
    /// The address the page is served at; this computer alone when left out
    #[arg(long, default_value = "127.0.0.1:7602")]
    listen: SocketAddr,
    /// The address browsers know it by, when another web server stands before it
    #[arg(long)]
    at: Option<String>,
}

/// Which visits to look at, or to end.
#[derive(clap::Args)]
pub struct Visits {
    /// Calls a machine home. One that has not left yet stays
    #[arg(long, value_name = "MACHINE")]
    home: Option<String>,
    /// Lets a machine that cannot come home go on without what it did in the tab: as it was when it left, or from its disk.
    /// Writes that were confirmed meanwhile are lost
    #[arg(long, value_name = "MACHINE")]
    give_up: Option<String>,
}

fn unit(number: u32) -> String {
    format!("ferry-visit-{number:08x}")
}

fn unit_file(number: u32) -> PathBuf {
    PathBuf::from("/etc/systemd/system").join(format!("{}.service", unit(number)))
}

pub async fn visit(args: Goes) -> Result<()> {
    ensure!(page::parts().is_some_and(|parts| parts.join("page/visit.html").exists()), "ferry's page is not installed beside it");
    let client = cluster::connect().await?;
    let machine = cluster::machine(&client, &args.machine).await?;
    let here = cluster::worker_here(&client).await?;
    cluster::is_here(&machine, &here.name)?;
    ensure!(machine.phase == virtax::Phase::Running, "{} does not run", machine.name);
    let nets: Vec<_> = machine.shape.nets().cloned().collect();
    ensure!(nets.len() == 1, "a machine on a visit has one network card, and {} has {}", machine.name, nets.len());
    stands_free(machine.id.as_str(), &machine.name)?;
    let state = ferry_dock::processor::here()?;
    ensure!(state.vendor == "GenuineIntel" || state.vendor == "AuthenticAMD", "this server's processor is made by nobody the tab knows");
    ensure!(machine.shape.cpus == 1, "a machine on a visit has one processor, and {} has {}", machine.name, machine.shape.cpus);
    // To take it home virtax stops the machine and starts it, and promises no worker for that.
    ensure!(cluster::workers(&client).await? == 1, "a machine visits a tab only from a cluster with one worker, and this one has more: virtax might start it on another one when it comes home");
    let _alone = moving::record::alone()?;
    // Looked at once more: from here on nobody can put it there.
    stands_free(machine.id.as_str(), &machine.name)?;
    ensure!(!Visit::all()?.iter().any(|one| one.step != Step::Over && one.machine == machine.id.as_str()), "{} is on a visit already: see `ferry visits`", machine.name);
    ensure!(!moving::is_on(machine.id.as_str())?, "{} moves: see `ferry moves`", machine.name);
    // Nobody is told of an address nobody answers at.
    drop(std::net::TcpListener::bind(args.listen).with_context(|| format!("cannot listen at {}", args.listen))?);
    let mut asks = moving::Asks::listen()?;
    let mut visit = Visit {
        number: (moving::random()? >> 32) as u32,
        step: Step::Waits,
        name: machine.name.clone(),
        machine: machine.id.to_string(),
        listen: args.listen,
        key: Key::fresh().written(),
        api: from_environment("VIRTAX_API")?,
        api_key: from_environment("VIRTAX_API_KEY")?,
        port_here: None,
        address: Some(nets[0].address.as_deref().context("the machine has no address yet")?.parse()?),
        card: nets[0].name.clone(),
        memory: 0,
        disks: Vec::new(),
        assets: String::new(),
        carried: None,
        range: None,
        goes_to: None,
        ended: None,
        disturbed: false,
        left: None,
        restarted: false,
        said: format!("{} waits for its tab", machine.name),
        began: moving::record::now(),
        measured: Measured::default(),
    };
    let kept = visit.keep().and_then(|()| {
        moving::trial::at("visit-kept", &visit.line());
        begin(&visit)
    });
    // Nobody has the link yet, so nothing of the visit stays when it did not begin, or when this command is ended here.
    if kept.is_err() || asks.came().await {
        let _ = moving::systemd(&["stop", &unit(visit.number)]);
        visit.now(Step::Over, format!("{} stayed here", visit.name))?;
        clean_up(&visit);
        kept?;
        bail!("this command was ended, and {} stays here", visit.name);
    }
    let at = args.at.map_or_else(|| format!("http://{}/", args.listen), |at| format!("{}/", at.trim_end_matches('/')));
    eprintln!("Whoever opens this has {} itself in their browser, with everything in it, until it comes home:", visit.name);
    println!("{at}#{}", visit.key);
    eprintln!("`ferry visits --home {}` calls it home. Closing the tab does too", visit.name);
    Ok(())
}

/// Starts the service of a visit, apart from this terminal. It is started again whenever it is killed, and also when the server
/// is.
fn begin(visit: &Visit) -> Result<()> {
    let program = std::env::current_exe()?;
    let kept: String = ["FERRY_STEPS", "FERRY_VISITS", "FERRY_TRIAL"]
        .iter()
        .filter_map(|name| Some(format!("Environment={name}={}\n", std::env::var(name).ok()?)))
        .collect();
    let text = format!(
        "[Unit]\nDescription=ferry visit {:08x}\nAfter=network-online.target virtax-worker.service\nWants=network-online.target\nStartLimitIntervalSec=0\n\n\
         [Service]\nType=exec\nExecStart={} {SERVICE} {}\nRestart=on-failure\nRestartSec=50ms\n{kept}\n\
         [Install]\nWantedBy=multi-user.target\n",
        visit.number,
        program.display(),
        visit.number
    );
    std::fs::write(unit_file(visit.number), text).context("the visit's service is not written")?;
    moving::systemd(&["daemon-reload"])?;
    moving::systemd(&["enable", "--quiet", "--now", &unit(visit.number)])
}

/// Whether the command that wanted this visit was killed before its service was there.
fn never_began(visit: &Visit) -> bool {
    visit.step == Step::Waits && !moving::is_there(&unit(visit.number))
}

/// The service of the visit `number`.
pub fn service(number: u32) -> Result<()> {
    let visit = Visit::read(number)?;
    if visit.step == Step::Over {
        clean_up(&visit);
        return Ok(());
    }
    // SAFETY: nothing else runs in this process yet.
    unsafe {
        std::env::set_var("VIRTAX_API", &visit.api);
        std::env::set_var("VIRTAX_API_KEY", &visit.api_key);
    }
    let runtime = tokio::runtime::Builder::new_multi_thread().enable_all().build()?;
    let ended = runtime.block_on(stay::go_on(visit));
    runtime.shutdown_background();
    if ended.is_err() {
        std::thread::sleep(Duration::from_millis(300));
    }
    ended
}

/// Takes everything of a visit away but what was measured.
fn clean_up(visit: &Visit) {
    visit.line().take_away();
    shut::Shut::open(visit.number);
    let mut visit = visit.clone();
    (visit.key, visit.api_key) = (String::new(), String::new());
    let _ = visit.keep();
    let (slow, fast) = visit.places();
    let _ = (std::fs::remove_dir_all(slow), std::fs::remove_dir_all(fast), std::fs::remove_file(visit.wish()));
    let _ = moving::systemd(&["disable", "--quiet", &unit(visit.number)]);
    let _ = std::fs::remove_file(unit_file(visit.number));
}

/// Refuses a machine that stands behind a front. It gets a new port when it comes home, and until the front's programs are there
/// again its answers would leave by this server's own address: whoever came by the front would lose their connections.
fn stands_free(id: &str, name: &str) -> Result<()> {
    match Passage::of(id)? {
        Some(one) => bail!("{name} stands behind a front, at {}, and such a machine cannot visit a tab yet: its clients there would lose their connections. `ferry fronts --end {name}` takes it from behind the front", one.reached()),
        None => Ok(()),
    }
}

/// Whether this machine has a visit that is not over yet, also one that waits for its tab.
pub fn is_on(machine: &str) -> Result<bool> {
    Ok(Visit::all()?.iter().any(|one| one.machine == machine && one.step != Step::Over))
}

/// Whether this machine is in a tab now.
pub fn is_away(machine: &str) -> Result<bool> {
    Ok(Visit::all()?.iter().any(|one| one.machine == machine && one.step == Step::Away))
}

/// Has a machine that is in a tab go on to another cluster, in place of coming home.
pub async fn goes_on_to(machine: &str, to: &moving::Invitation, port: Option<u16>) -> Result<()> {
    let visit = Visit::meant(machine)?;
    let words = std::fs::read(visit.words()).unwrap_or_default().len();
    moving::record::write(&visit.wish(), format!("{to} {}", port.unwrap_or(0)).as_bytes())?;
    let mut said = words;
    loop {
        let now = Visit::read(visit.number)?;
        let words = std::fs::read(visit.words()).unwrap_or_default();
        if words.len() > said {
            eprint!("{}", String::from_utf8_lossy(&words[said..]));
            said = words.len();
        }
        if now.step == Step::Over {
            ensure!(now.goes_to.is_some(), "{} did not go there", now.name);
            println!("{}", now.machine);
            return Ok(());
        }
        ensure!(now.wish().exists() || now.goes_to.is_some(), "{} did not go there: {}", now.name, now.said);
        tokio::time::sleep(Duration::from_millis(100)).await;
    }
}

/// A machine that is on a visit, if there is one.
pub fn under_way() -> Result<Option<String>> {
    Ok(Visit::all()?.into_iter().find(|one| one.step != Step::Over).map(|one| one.name))
}

pub async fn visits(args: Visits) -> Result<()> {
    if let Some(by) = args.home.as_ref().or(args.give_up.as_ref()) {
        let visit = Visit::meant(by)?;
        if never_began(&visit) {
            begin(&visit)?;
        }
        moving::record::write(&visit.wish(), if args.give_up.is_some() { GIVE_UP } else { b"home" })?;
        for _ in 0..1200 {
            let now = Visit::read(visit.number)?;
            if now.step == Step::Over {
                eprintln!("{}", now.said);
                return Ok(());
            }
            tokio::time::sleep(Duration::from_millis(50)).await;
        }
        bail!("it is not home yet: see `ferry visits`");
    }
    let mut none = true;
    for visit in Visit::all()?.iter().filter(|one| one.step != Step::Over) {
        none = false;
        println!("{} ({:08x}): {}", visit.name, visit.number, visit.said);
        if never_began(visit) {
            println!("  it never began, and nobody can come: `ferry visits --home {}` takes it away", visit.name);
        }
        if visit.step == Step::Away {
            println!("  {} connections go on through this server, held still for {:.2} s on its way there", visit.line().open()?, visit.measured.came);
        }
    }
    if none {
        println!("No machine is on a visit");
        if let Some(last) = Visit::all()?.last().filter(|last| last.measured.rounds > 0) {
            let measured = &last.measured;
            println!(
                "  the last, {}: held still for {:.2} s on its way there and {:.2} s on its way home, {:.1} s away, {} rounds with {}, the largest {}",
                last.name, measured.came, measured.went, measured.away, measured.rounds, say::size(measured.told), say::size(measured.largest)
            );
        }
    }
    Ok(())
}
