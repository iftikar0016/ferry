//! The way of a machine into a tab, its stay there, and its way home.
//!
//! While it is away virtax holds it still where it was, and the shadow (`shadow`) follows it round by round. To bring it home
//! virtax stops what it holds and starts the machine anew, but hands it to ferry in place of a monitor of its own. Ferry
//! fills it with the shadow and gives it back. The machine never starts from its disk.

use std::collections::BTreeSet;
use std::net::{Ipv4Addr, TcpListener};
use std::path::Path;
use std::os::unix::fs::FileExt as _;
use std::sync::mpsc::{Receiver, TryRecvError};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use anyhow::{Context as _, Result, anyhow, bail, ensure};
use ferry_bill::Key;
use ferry_bill::channel::seal_piece;
use ferry_dock::blocks::{Disk, Storage};
use ferry_dock::follow::{Before, Follow, Written};
use ferry_dock::memory::Memory;
use ferry_dock::{Dock, Held, Original, assets_file, processor, state};
use ferry_way::Known;
use virtax::{Client, Machine, MachineId, Phase};

use super::card::{Card, To, into_port};
use super::elsewhere;
use super::record::{Step, Visit};
use super::shadow::{PAGE, Shadow};
use super::shut::Shut;
use super::tab::{End, Heard, Pages, Tab, locked, next};
use super::web::{Hub, Socket, WAITING, serve};
use crate::cluster::{self, Traces};
use crate::moving::old::{Aside, Follows, Next, again, copy, next as after, undisturbed};
use crate::moving::new::written_out;
use crate::moving::record::write;
use crate::moving::{port_of, tidy, trial};
use crate::{page, push, say};

/// How much of the memory is read and sent at once.
const PART: u64 = 1 << 20;
/// How much of a disk is compared at once: 32 requests of the most that one may carry.
const MANY: u64 = 32 << 20;
/// The most pages in one message to the tab.
const MOST_PAGES: usize = 1 << 14;
/// How long a tab is given for its last round, on a line that may be slow.
const LAST: Duration = Duration::from_secs(20);
/// About how long virtax takes from the machine's state to its first step.
const SETTLING: Duration = Duration::from_millis(80);

/// Does what is left of the visit, from whatever step it was at, and ends when nothing is.
pub async fn go_on(mut visit: Visit) -> Result<()> {
    let client = cluster::connect().await?;
    if matches!(visit.step, Step::Copies | Step::Holds) {
        stays(&mut visit, &client, "ferry was ended here while the machine was copied").await?;
    }
    if !client.machines().list().await?.iter().any(|one| one.id.as_str() == visit.machine) {
        visit.now(Step::Over, format!("virtax has no {} any more", visit.name))?;
    }
    if visit.step == Step::Away
        && let Some(number) = visit.goes_to
    {
        // Ferry was killed while the machine went to another cluster. If it was given away, it may run there already.
        elsewhere::goes_on(&mut visit, number).await?;
    }
    if visit.step == Step::Away && is_given_up(&visit) {
        given_up(&mut visit, &client).await?;
    }
    if visit.step == Step::Away && !Shadow::is_there(&visit.places().1) {
        if visit.ended.is_none() {
            visit.ended = Some(End::StartsAnew);
            visit.restarted = true;
        }
        if Shadow::has_settled(&visit.places().0) {
            visit.say(format!("This server was started again while {} was away. It starts anew, from its disks as they were at its last round here", visit.name));
            // What virtax has of it may have begun to start from the old disk.
            visit.disturbed = true;
            visit.keep()?;
            let shadow = shadow_of(&visit)?;
            say::step(&format!("{} rounds are in the log", shadow.from_log()?));
            ended(&mut visit, &client, &shadow, &mut Vec::new(), None).await?;
        } else {
            // Nobody had heard anything of it yet.
            visit.now(Step::Laid, format!("This server was started again when {} had only just left. It starts from its disks", visit.name))?;
        }
    }
    if visit.step == Step::Away {
        // Its tab lost its line with the ferry that was killed.
        visit.say(format!("{} comes home from the last thing its tab told: ferry was ended here", visit.name));
        let (shadow, card) = (Arc::new(shadow_of(&visit)?), Arc::new(Card::open(&visit.line().tunnel())?));
        home(&mut visit, &client, &shadow, &card, None, None, Vec::new()).await?;
    }
    if visit.step == Step::Laid {
        starts(&mut visit, &client).await?;
    }
    if visit.step == Step::Home {
        goes_on_here(&mut visit, &client, None).await?;
    }
    if visit.step == Step::Waits {
        waits(&mut visit, &client).await?;
    }
    // Whatever failed is tried again by the ferry that is started after this one.
    ensure!(visit.step == Step::Over, "the visit of {} is not over yet", visit.name);
    super::clean_up(&visit);
    Ok(())
}

/// Whether somebody here has said that what the machine did in the tab may be lost.
fn is_given_up(visit: &Visit) -> bool {
    std::fs::read(visit.wish()).is_ok_and(|wish| wish == super::GIVE_UP)
}

/// Lets the machine go on without what it did in the tab: as it was when it left where virtax still holds it so, and else from
/// its disk.
async fn given_up(visit: &mut Visit, client: &Client) -> Result<()> {
    let id = MachineId::from(visit.machine.clone());
    let line = visit.line();
    line.is_gone(false).and_then(|()| line.forward(false)).ok();
    let phase = client.machine(&id).get().await?.phase;
    let said = if phase == Phase::Paused {
        if let Ok(original) = Original::of(id.as_str()).await {
            let _ = original.throttle(1.0).await;
        }
        resumed(client, &id).await;
        format!("{} goes on as it was when it left. What it did in the tab is lost", visit.name)
    } else if phase == Phase::Running {
        format!("{} runs here already. What it did in the tab is lost", visit.name)
    } else {
        stopped(client, &id).await?;
        client.machine(&id).start().await?;
        format!("{} starts from its disk. What it did in the tab is lost", visit.name)
    };
    visit.now(Step::Over, said)
}

fn shadow_of(visit: &Visit) -> Result<Shadow> {
    let (slow, fast) = visit.places();
    let sizes: Vec<u64> = visit.disks.iter().map(|(_, size)| *size).collect();
    Shadow::at(&slow, &fast, visit.memory, &sizes)
}

/// Waits for a browser that has the link, for as long as it takes.
async fn waits(visit: &mut Visit, client: &Client) -> Result<()> {
    let listener = TcpListener::bind(visit.listen).with_context(|| format!("cannot listen at {}", visit.listen))?;
    let (lines, came) = std::sync::mpsc::sync_channel(WAITING);
    let folder = page::parts().context("ferry's page is not installed")?.join("page");
    let hub = Arc::new(Hub { page: folder, lines, pieces: Mutex::new(None) });
    serve(listener, Arc::clone(&hub));
    let key = Key::read(&visit.key).context("the visit's key is damaged")?;
    visit.keep()?;
    while visit.step == Step::Waits {
        if visit.wish().exists() {
            visit.now(Step::Over, format!("{} stayed here", visit.name))?;
            break;
        }
        match came.try_recv() {
            Ok(socket) => {
                if let Err(error) = goes(visit, client, &hub, socket, &key).await {
                    // Before it was the tab's, nothing has happened to it. After that it was brought home already.
                    eprintln!("ferry: {error:#}");
                    ensure!(matches!(visit.step, Step::Waits | Step::Copies | Step::Holds), "{error:#}");
                    if matches!(visit.step, Step::Copies | Step::Holds) {
                        stays(visit, client, &format!("{error:#}")).await?;
                    }
                }
            }
            Err(TryRecvError::Empty) => tokio::time::sleep(Duration::from_millis(20)).await,
            Err(TryRecvError::Disconnected) => bail!("nobody can come any more"),
        }
    }
    Ok(())
}

/// The machine goes on here as if nobody had come, and somebody else may.
async fn stays(visit: &mut Visit, client: &Client, why: &str) -> Result<()> {
    let id = MachineId::from(visit.machine.clone());
    if visit.line().has_way() {
        let _ = visit.line().is_gone(false);
        let _ = visit.line().forward(false);
    }
    if let Ok(original) = Original::of(id.as_str()).await {
        // It may have been slowed down for the copy.
        let _ = original.throttle(1.0).await;
    }
    if visit.step == Step::Holds {
        resumed(client, &id).await;
    }
    if let Err(error) = tidy(client, visit.number).await {
        eprintln!("ferry: not everything ferry made in the cluster is removed: {error:#}");
    }
    // With its device goes the thread that reads it. The next tab gets a new one.
    visit.line().take_away();
    let (slow, fast) = visit.places();
    let _ = (std::fs::remove_dir_all(slow), std::fs::remove_dir_all(fast));
    visit.now(Step::Waits, format!("{} runs on here: {why}", visit.name))
}

/// Lets the machine go on. It is asked for as often as it takes.
async fn resumed(client: &Client, id: &MachineId) {
    loop {
        let machine = client.machine(id);
        match tokio::time::timeout(Duration::from_secs(20), machine.resume().wait()).await {
            Ok(Ok(_)) => return,
            _ if machine.get().await.is_ok_and(|now| now.phase == Phase::Running) => return,
            Ok(Err(error)) => eprintln!("ferry: it does not go on yet: {error}"),
            Err(_) => eprintln!("ferry: it does not go on yet"),
        }
        tokio::time::sleep(Duration::from_millis(200)).await;
    }
}

/// The disks' logs, read along, and what is done with what they say.
fn follow(follows: &mut Follows, mut take: impl FnMut(usize, Written<'_>) -> Result<()>) -> Result<()> {
    for (part, (_, one)) in follows.iter_mut().enumerate() {
        one.more(|write| take(part, write))?;
    }
    Ok(())
}

fn lay(shadow: &Shadow, part: usize, write: Written<'_>) -> Result<()> {
    match write {
        Written::Bytes(at, holds) => shadow.write(part, at, holds),
        Written::Zeros(at, size) => shadow.zero(part, at, size),
    }
}

/// Reads these runs of the machine's memory, lays them in the shadow and sends the tab what is not as it was there: until the
/// machine leaves, the shadow and the tab hold the same. At first both hold zeros.
fn sent(tab: &Tab, shadow: &Shadow, memory: &Memory, runs: &[(u64, u64)]) -> Result<()> {
    let (mut holds, mut was, mut goes) = (vec![0; PART as usize], vec![0; PART as usize], Pages::default());
    for &(from, size) in runs {
        for at in (from..from + size).step_by(PART as usize) {
            let some = &mut holds[..(from + size - at).min(PART) as usize];
            memory.read(at, some)?;
            let was = &mut was[..some.len()];
            shadow.memory().0.read_exact_at(was, at)?;
            if goes.add(at, some, was) {
                shadow.lay_memory(at, some)?;
            }
            // Many small runs go together. Sent one by one each would wait for the line and back.
            if goes.holds.len() >= PART as usize || goes.numbers.len() >= MOST_PAGES {
                tab.memory(&std::mem::take(&mut goes))?;
            }
        }
    }
    if goes.numbers.is_empty() { Ok(()) } else { tab.memory(&goes) }
}

/// Copies all of a disk into the shadow, where nothing is yet.
fn laid(shadow: &Shadow, number: usize, disk: &mut Disk) -> Result<()> {
    let mut holds = vec![0; PART as usize];
    for at in (0..disk.size()).step_by(PART as usize) {
        let some = &mut holds[..(disk.size() - at).min(PART) as usize];
        disk.read(at, some)?;
        if some.iter().any(|byte| *byte != 0) {
            shadow.write(number, at, some)?;
        }
    }
    Ok(())
}

/// One whole visit: a tab is there.
async fn goes(visit: &mut Visit, client: &Client, hub: &Hub, socket: Socket, secret: &Key) -> Result<()> {
    let (tab, socket, hears) = tokio::task::block_in_place(|| Tab::meets(socket, secret))?;
    let id = MachineId::from(visit.machine.clone());
    let machine = client.machine(&id).get().await?;
    let here = cluster::worker_here(client).await?;
    visit.now(Step::Copies, format!("A tab is there, and {} is copied to it while it runs", visit.name))?;
    trial::at("visit-came", &visit.line());
    let began = Instant::now();
    let original = Original::of(id.as_str()).await?;
    let memory = Memory::of(&format!("virtax-{id}"))?;
    // From here on everything it writes is noted: its memory's marks begin anew, and its disks' logs with the capture.
    let layers = Before::look(original.disks.iter().map(|(_, volume)| volume.as_str()))?;
    memory.written()?;

    // Its disks are read from a copy that no machine has.
    let mut dock = Dock::open().await?;
    let mut traces = Traces::new(client);
    let copied = copy(client, &machine, &here, &mut dock, &mut traces, visit.number).await;
    let copied = async {
        let (point, held) = copied?;
        let mut follows = Vec::new();
        for (name, volume) in &original.disks {
            follows.push((name.clone(), Follow::since_the_capture(volume, &layers)?));
        }
        // Read along from now on: a copy may take long, and virtax does not keep all of a log for ever.
        let aside = Aside::begins(follows)?;
        trial::at("visit-copied", &visit.line());
        let first = held.state.clone().context("virtax handed the copy over without its state")?;
        visit.assets = state::read(&first)?.assets;
        let storage = Storage::here()?;
        let mut disks = Vec::new();
        visit.disks.clear();
        for (name, _) in &original.disks {
            let volume = held.disks.iter().find(|(disk, _)| disk == name).with_context(|| format!("the copy has no disk {name}"))?;
            let disk = storage.attach(&volume.1, name).await?;
            visit.disks.push((name.clone(), disk.size()));
            disks.push(disk);
        }
        visit.memory = memory.size();
        let mut carried = push::head(&machine, &here, &point, None)?.machine;
        for (name, size) in &visit.disks {
            if let Some(block) = carried.blocks.iter_mut().find(|block| block.name == *name) {
                block.size = *size;
            }
        }
        visit.carried = Some(carried);
        let network = machine.shape.nets().next().map(|net| net.network.clone());
        visit.range = client.networks().list().await?.into_iter().find(|one| Some(&one.id) == network.as_ref()).and_then(|one| one.range);
        visit.keep()?;
        let (slow, fast) = visit.places();
        let _ = (std::fs::remove_dir_all(slow), std::fs::remove_dir_all(fast));
        let shadow = Arc::new(shadow_of(visit)?);
        tokio::task::block_in_place(|| shadow.logs())?;
        tokio::task::block_in_place(|| disks.iter_mut().enumerate().try_for_each(|(number, disk)| laid(&shadow, number, disk)))?;
        for disk in disks {
            disk.close().await?;
        }
        say::step("its disks are copied");
        Ok::<_, anyhow::Error>((aside, shadow))
    }
    .await;
    let removed = traces.remove_machines().await;
    dock.emptied().await;
    drop(dock);
    let (aside, shadow) = copied?;
    removed?;
    traces.remove().await.context("not everything ferry made in the cluster is removed")?;

    let line = visit.line();
    let card = Arc::new(Card::open(&line.tunnel())?);
    let port = port_of(id.as_str(), &visit.card)?;
    card.stands_for(&port)?;
    line.lead(&port, visit.address.context("the machine has no address")?)?;
    visit.port_here = Some(port);
    std::thread::spawn({
        let card = Arc::clone(&card);
        move || card.reads()
    });

    let session = format!("{:016x}{:016x}", crate::moving::random()?, crate::moving::random()?);
    // Without them the machine would break in the tab: its first program and what virtax put into it come from there.
    let assets = match visit.assets.as_str() {
        "" => None,
        name => Some(std::fs::File::open(assets_file(name)).context("the files virtax shows the machine are not here")?),
    };
    let assets_size = assets.as_ref().map_or(Ok(0), |file| file.metadata().map(|about| about.len()))?;
    let (pieces, sealing, asks) = (Arc::clone(&shadow), tab.key().clone(), Arc::clone(&tab));
    *locked(&hub.pieces) = Some((session.clone(), Arc::new(move |part, at| {
        asks.asks();
        let holds = match part {
            0 => bail!("the memory comes by itself"),
            1 => {
                let from = u64::from(at) * super::shadow::PIECE as u64;
                let mut holds = vec![0; assets_size.saturating_sub(from).min(super::shadow::PIECE as u64) as usize];
                assets.as_ref().context("there are no assets")?.read_exact_at(&mut holds, from)?;
                holds
            }
            disk => pieces.piece(disk as usize - 2, at.into())?,
        };
        Ok(seal_piece(&sealing, u64::from(part) << 32 | u64::from(at), &holds))
    })));
    let heard = tab.listens(socket, hears, Arc::clone(&shadow), Arc::clone(&card));
    let disks: Vec<_> = visit.disks.iter().map(|(name, size)| serde_json::json!({ "name": name, "size": size })).collect();
    tab.words(b'b', &serde_json::json!({ "name": visit.name, "memory": visit.memory, "assets": assets_size, "disks": disks, "session": session }));

    let copied = tokio::task::block_in_place(|| rounds(client, &machine, &original, &tab, &shadow, &memory, aside, &heard, &visit.wish()));
    let follows = match copied {
        Ok(follows) => {
            trial::at("visit-sent", &visit.line());
            still(visit, client, &machine, &original, &tab, &shadow, &memory, follows, &card, began).await
        }
        Err(error) => Err(error),
    };
    let result = match follows {
        Ok(follows) => away(visit, client, &tab, &shadow, &card, &heard, follows).await,
        Err(error) => {
            tab.ends();
            tab.leaves(&serde_json::json!({ "why": format!("{error:#}"), "home": false }));
            Err(error)
        }
    };
    *locked(&hub.pieces) = None;
    result
}

/// Copies the machine while it runs, until little is left that has changed since. Where it writes faster than the line carries,
/// it is slowed down until it goes; `stays` lets it run at full speed again.
#[allow(clippy::too_many_arguments)]
fn rounds(
    client: &Client,
    machine: &Machine,
    original: &Original,
    tab: &Tab,
    shadow: &Shadow,
    memory: &Memory,
    aside: Aside,
    heard: &Receiver<Heard>,
    wish: &Path,
) -> Result<Follows> {
    let runtime = tokio::runtime::Handle::current();
    let there = || match heard.try_recv() {
        _ if wish.exists() => Err(anyhow!("somebody here wants it to stay")),
        Ok(Heard::Gone(why)) => Err(anyhow!(why)),
        Ok(Heard::Home) => Err(anyhow!("somebody there wants it to stay")),
        _ => Ok(()),
    };
    sent(tab, shadow, memory, &[(0, memory.size())])?;
    // The disks were copied just before. Written out later, they would hold up what the machine writes in the tab.
    written_out();
    tab.laid_but(0)?;
    let (mut follows, mut written) = aside.end()?;
    again(&mut written, &mut |part, write| lay(shadow, part.into(), write))?;
    let (mut round, mut took, mut share, mut in_vain) = (1, Duration::from_secs(3600), 1.0, 0);
    loop {
        round += 1;
        let began = Instant::now();
        sent(tab, shadow, memory, &memory.written()?)?;
        follow(&mut follows, |part, write| lay(shadow, part, write))?;
        tab.laid_but(0)?;
        let now = began.elapsed();
        there()?;
        runtime.block_on(undisturbed(client, machine, Phase::Running))?;
        say::step(&format!("round {round} took {:.3} s", now.as_secs_f64()));
        match after(round, took, now) {
            Next::Last => return Ok(follows),
            Next::Slower if share > 0.1 => {
                share = f64::max(share * 0.6, 0.1);
                runtime.block_on(original.throttle(share))?;
                eprintln!("ferry: {} writes faster than the line carries, and is slowed down to {:.0} % until it goes", machine.name, share * 100.0);
            }
            Next::Slower if in_vain == 8 => bail!("{} writes faster than the line to this tab carries, also when it is slowed down", machine.name),
            Next::Slower => in_vain += 1,
            _ => {}
        }
        took = now;
    }
}

/// Holds the machine still for its last changes, and gives it to the tab.
#[allow(clippy::too_many_arguments)]
async fn still(
    visit: &mut Visit,
    client: &Client,
    machine: &Machine,
    original: &Original,
    tab: &Arc<Tab>,
    shadow: &Shadow,
    memory: &Memory,
    mut follows: Follows,
    card: &Card,
    began: Instant,
) -> Result<Follows> {
    let line = visit.line();
    visit.now(Step::Holds, format!("{} is held still for its last changes, {:.1} s after the tab came", visit.name, began.elapsed().as_secs_f64()))?;
    let since = Instant::now();
    visit.measured = super::record::Measured::default();
    visit.measured.at("held");
    client.machine(&machine.id).pause().wait().await.context("virtax does not hold it still")?;
    trial::at("visit-paused", &line);
    card.turns(To::Waits(Vec::new()));
    line.forward(true)?;
    let state = original.save().await?;
    // The time it has missed when it goes on is counted from here, and not from when virtax was asked: until it was held it ran.
    let seen = state::read(&state)?;
    let (saved, asked) = (state::saved_at(&seen), Instant::now());
    visit.left = state::counted(&seen).map(|count| (count, (since_start() - saved.and_then(|at| at.elapsed().ok()).unwrap_or_default()).as_nanos() as u64));
    tokio::task::block_in_place(|| -> Result<()> {
        sent(tab, shadow, memory, &memory.written()?)?;
        follow(&mut follows, |part, write| lay(shadow, part, write))
    })?;
    shadow.lay_state(&state)?;
    undisturbed(client, machine, Phase::Paused).await?;
    line.is_gone(true)?;
    visit.measured.came = since.elapsed().as_secs_f64();
    // From here on it is the tab's. Whatever happens now, it goes on from a whole round, of which this is the first.
    visit.now(Step::Away, format!("{} is the tab's", visit.name))?;
    trial::at("visit-away", &line);
    tab.opens();
    let missed = saved.and_then(|at| at.elapsed().ok()).unwrap_or_else(|| asked.elapsed());
    tab.say(b's', &[&(missed.as_secs_f64() * 1000.0).to_le_bytes(), &state]);
    card.turns(To::Tab(Box::new({
        let tab = Arc::clone(tab);
        move |frame| tab.frame(frame)
    })));
    say::step("the tab has all of it");
    visit.measured.away = 0.0;
    Ok(follows)
}

/// It is away. Answers when it runs at home again.
async fn away(
    visit: &mut Visit,
    client: &Client,
    tab: &Arc<Tab>,
    shadow: &Arc<Shadow>,
    card: &Arc<Card>,
    heard: &Receiver<Heard>,
    follows: Follows,
) -> Result<()> {
    let (began, came, id) = (Instant::now(), visit.measured.came, MachineId::from(visit.machine.clone()));
    let mut looked = Instant::now();
    let why = loop {
        match heard.try_recv() {
            Ok(Heard::Runs) => {
                visit.measured.came = came + began.elapsed().as_secs_f64();
                visit.measured.at("runs");
                trial::at("visit-runs", &visit.line());
                visit.say(format!("{} runs in the tab, and was held still for {:.2} s", visit.name, visit.measured.came));
                tab.words(b'w', &serde_json::json!({ "held": visit.measured.came }));
            }
            Ok(Heard::Refused(why)) => {
                let why = format!("this server would not take it back from that tab: {why}");
                visit.now(Step::Holds, why.clone())?;
                tab.leaves(&serde_json::json!({ "why": why, "home": false }));
                return stays(visit, client, &why).await;
            }
            Ok(Heard::Home) => break Ok(Some("somebody there sent it home")),
            Ok(Heard::Last(end)) => {
                visit.ended = Some(end);
                break Ok(None);
            }
            Ok(Heard::Gone(why)) => break Err(why),
            Err(TryRecvError::Disconnected) => break Err("the tab is gone".to_owned()),
            Err(TryRecvError::Empty) => tokio::time::sleep(Duration::from_millis(2)).await,
        }
        if let Ok(wish) = std::fs::read_to_string(visit.wish()) {
            ensure!(!is_given_up(visit), "somebody here has given up what it did in the tab");
            let Some((to, port)) = wish.split_once(' ') else { break Ok(Some("somebody here called it")) };
            let port = port.parse().ok().filter(|port| *port != 0);
            match elsewhere::goes(visit, client, tab, shadow, card, heard, (to, port)).await? {
                None => return Ok(()),
                Some(error) => {
                    let _ = std::fs::remove_file(visit.wish());
                    visit.say(format!("{} did not go to the other cluster: {error:#}", visit.name));
                    if visit.ended.is_some() {
                        break Ok(None);
                    }
                    // Where the tab had stopped it for that, it goes on here.
                    if !tab.is_open() {
                        break Err("its tab had held it still already".to_owned());
                    }
                }
            }
        }
        if looked.elapsed() > Duration::from_secs(1) {
            looked = Instant::now();
            tab.words(b'w', &serde_json::json!({ "open": visit.line().open().unwrap_or(0) }));
            trial::at("visit-stays", &visit.line());
            // Somebody may have let the old one go on. Nobody hears it, but it writes to its disk.
            if client.machine(&id).get().await.is_ok_and(|now| now.phase == Phase::Running) {
                visit.disturbed = true;
                visit.say(format!("Somebody let {} go on here, though it is away. It is held still again, and what it wrote is undone", visit.name));
                let _ = client.machine(&id).pause().wait().await;
            }
        }
    };
    visit.measured.away = began.elapsed().as_secs_f64();
    let calls = match why {
        Ok(Some(why)) => {
            visit.say(format!("{} comes home: {why}", visit.name));
            Some((tab, heard))
        }
        Ok(None) => {
            visit.say(format!("{} has switched itself off in the tab", visit.name));
            None
        }
        Err(why) => {
            visit.say(format!("{} comes home from the last thing its tab told: {why}", visit.name));
            None
        }
    };
    if calls.is_none() {
        tab.ends();
        visit.measured.at("called");
    }
    visit.keep()?;
    let (told, largest, number) = { let rounds = locked(&tab.rounds); (rounds.told, rounds.largest, rounds.number) };
    (visit.measured.told, visit.measured.largest, visit.measured.rounds) = (told, largest, number);
    home(visit, client, shadow, card, Some(tab), calls, follows).await
}

/// Brings the machine home, however it left the tab, and lets it go on here if it did not switch itself off.
async fn home(
    visit: &mut Visit,
    client: &Client,
    shadow: &Arc<Shadow>,
    card: &Arc<Card>,
    tab: Option<&Arc<Tab>>,
    calls: Option<(&Arc<Tab>, &Receiver<Heard>)>,
    mut follows: Follows,
) -> Result<()> {
    if calls.is_none() {
        // The last round may be laid by half: ferry was killed, or the disk was full. And in that round the machine may have
        // switched itself off, and nobody has noted it since.
        let ended = shadow.mend()?;
        if visit.ended.is_none() && ended.is_some() {
            visit.ended = ended;
            visit.keep()?;
        }
    }
    if visit.ended.is_none() {
        comes_home(visit, client, shadow, card, calls, &mut follows).await?;
    }
    if visit.ended.is_some() {
        return ended(visit, client, shadow, &mut follows, tab).await;
    }
    if let Some(tab) = tab {
        let rounds = locked(&tab.rounds);
        (visit.measured.told, visit.measured.largest, visit.measured.rounds) = (rounds.told, rounds.largest, rounds.number);
    }
    goes_on_here(visit, client, tab.map(|tab| (card, tab))).await
}

/// How long this server has been on.
fn since_start() -> Duration {
    let mut now = libc::timespec { tv_sec: 0, tv_nsec: 0 };
    // SAFETY: a plain system call that writes the time there.
    unsafe { libc::clock_gettime(libc::CLOCK_BOOTTIME, &raw mut now) };
    Duration::new(now.tv_sec.unsigned_abs(), now.tv_nsec as u32)
}

/// The machine's state as it has to be when it goes on in so long. Nobody ran it since its last round, and what it did in the
/// tab came late by as long as it was on the line. How long it was away in all, this server knows itself. Its time never goes back.
pub fn on_time(visit: &Visit, shadow: &Shadow, state: &[u8], until: Duration) -> Result<Vec<u8>> {
    let age = shadow.age()? + until;
    let behind = match visit.left {
        Some((count, at)) => state::behind(&state::read(state)?, count, since_start().saturating_sub(Duration::from_nanos(at)) + until),
        None => Duration::ZERO,
    };
    state::later(state, age.max(behind))
}

/// Whether virtax can take the machine back in this state, and the registers that are left out for that.
fn fits(state: &[u8]) -> Result<Vec<(u32, u64)>> {
    match processor::try_on(&state::read(state)?) {
        Ok(tried) if tried.refused.is_empty() => Ok(tried.empty),
        Ok(tried) => bail!(
            "this server does not take the machine back as it is: {}. `ferry visits --give-up` lets it go on without what it did in the tab",
            tried.refused.join(", ")
        ),
        // That it cannot be tried says nothing of the machine.
        Err(error) => {
            eprintln!("ferry: the machine's state is not tried: {error:#}");
            Ok(Vec::new())
        }
    }
}

/// Brings the machine back to virtax, held still. When the tab is still there it runs on in it until all is ready here, and
/// is held still only for its last round. When it switches itself off in that very moment, `ended` says so after this.
async fn comes_home(
    visit: &mut Visit,
    client: &Client,
    shadow: &Arc<Shadow>,
    card: &Arc<Card>,
    calls: Option<(&Arc<Tab>, &Receiver<Heard>)>,
    follows: &mut Follows,
) -> Result<()> {
    let since = Instant::now();
    // Asked before virtax lets go of the old one.
    fits(&shadow.state()?)?;
    let address = visit.address.context("the machine has no address")?;
    let dock = opens(visit, client, follows).await?;
    // From here until virtax has been told what it forgets, nothing of the machine's goes in or out. So no connection can
    // begin after they are noted.
    let shut = Shut::before(client, visit.number, &visit.machine, address).await?;
    card.keeps();
    // Without this some connections may wait for ever, but the machine comes home all the same.
    let known = remembers(visit, address).unwrap_or_else(|error| {
        eprintln!("ferry: virtax's connections are not noted: {error:#}");
        Known::default()
    });
    let (dock, held) = taken(visit, client, dock, follows).await?;
    // Its port is a new one, and what comes for it goes on to the tab until it is here.
    let port = held.ports.iter().find(|(name, _)| *name == visit.card).context("virtax gives the machine no port here")?.1.clone();
    let line = visit.line();
    line.lead(&port, visit.address.context("the machine has no address")?)?;
    line.is_gone(true)?;
    line.forward(true)?;
    visit.port_here = Some(port);
    // Virtax is told before anything of the machine's goes out or in again.
    match known.give_back() {
        Ok(told) => say::step(&format!("virtax was told {told} entries again")),
        Err(error) => eprintln!("ferry: virtax does not remember the machine's connections: {error:#}"),
    }
    card.lets_out();
    drop(shut);
    reminds(known);
    say::step("its port leads to the tab again");

    if let Some((tab, _)) = calls {
        locked(&tab.rounds).since = Some((BTreeSet::new(), BTreeSet::new()));
    }
    let mut place = place(&held, visit).await?;
    tokio::task::block_in_place(|| place.fill(shadow, visit.disturbed))?;
    say::step("its place is filled");
    // virtax takes a flush for done once its storage server has the write, and a power cut may take that. What was confirmed on
    // the visit was safe, and stays so: it is on the disk before ferry gives its own copy up. Most of it now, while the machine
    // still runs in the tab, and the little that is left when it is held still.
    tokio::task::block_in_place(written_out);
    trial::at("home-filled", &line);
    let mut last = since;
    if let Some((tab, heard)) = calls {
        last = Instant::now();
        visit.measured.at("called");
        card.turns(To::Waits(Vec::new()));
        match tokio::task::block_in_place(|| last_round(tab, heard)) {
            Ok(End::GoesHome) => {}
            Ok(end) => {
                visit.ended = Some(end);
                return visit.keep();
            }
            Err(error) => {
                if let Some(end) = shadow.mend()? {
                    visit.ended = Some(end);
                    return visit.keep();
                }
                visit.say(format!("{} goes on from the last whole round its tab told: {error:#}", visit.name));
            }
        }
        say::step("its last round is here");
        trial::at("home-last", &line);
        let changed = locked(&tab.rounds).since.take().unwrap_or_default();
        tokio::task::block_in_place(|| place.follow(shadow, &changed.0, &changed.1))?;
    } else {
        card.turns(To::Waits(Vec::new()));
    }
    let state = shadow.state()?;
    let empty = fits(&state)?;
    place.close().await?;
    tokio::task::block_in_place(written_out);
    say::step("its disks are safe");
    let assets = (!visit.assets.is_empty()).then(|| (visit.assets.clone(), assets_file(&visit.assets)));
    // Nobody ran it meanwhile, and the world's time went on.
    let state = on_time(visit, shadow, &state::without(&state, &empty)?, SETTLING)?;
    dock.settle(&held, state, assets.as_ref()).await?;
    drop(dock);
    say::step("virtax has it");
    trial::at("home-settled", &line);
    visit.measured.went = last.elapsed().as_secs_f64();
    visit.now(Step::Home, format!("{} is home, held still", visit.name))?;
    visit.measured.went = last.elapsed().as_secs_f64();
    trial::at("home-home", &line);
    Ok(())
}

/// Has the tab hold the machine still and tell its last round. After this no round counts any more, whether that came or not.
pub fn last_round(tab: &Tab, heard: &Receiver<Heard>) -> Result<End> {
    tab.say(b'h', &[]);
    let since = Instant::now();
    let ended = loop {
        match next(heard, LAST.saturating_sub(since.elapsed()).max(Duration::from_millis(1))) {
            Ok(Heard::Last(end)) => break Ok(end),
            Ok(Heard::Gone(why)) => break Err(anyhow!(why)),
            Ok(_) => {}
            Err(error) => break Err(error),
        }
    };
    tab.ends();
    ended
}

/// Notes what virtax knows of the machine's connections, also for a ferry that comes after this one.
fn remembers(visit: &Visit, address: Ipv4Addr) -> Result<Known> {
    let file = visit.places().0.join("known");
    let mut known = Known::note(address)?;
    // A ferry that was killed noted it before virtax forgot.
    if let Ok(text) = std::fs::read_to_string(&file) {
        known.and(Known::read(&text));
    }
    say::step(&format!("virtax knows {} entries of its connections", known.len()));
    write(&file, known.written().as_bytes())?;
    Ok(known)
}

/// How long virtax is reminded. It forgets a moment after the machine is there again, and nobody hears when.
const REMINDS: Duration = Duration::from_secs(3);

/// Reminds virtax of the machine's connections, in a thread of its own.
fn reminds(known: Known) {
    std::thread::spawn(move || {
        let since = Instant::now();
        while since.elapsed() < REMINDS {
            match known.give_back() {
                Ok(0) => {}
                Ok(more) => {
                    say::step(&format!("virtax was told {more} entries again"));
                }
                Err(error) => {
                    eprintln!("ferry: virtax does not remember the machine's connections: {error:#}");
                    return;
                }
            }
            std::thread::sleep(Duration::from_millis(5));
        }
    });
}

/// The machine has switched itself off in the tab. What it wrote goes to its disks, and virtax does the rest as ever.
async fn ended(visit: &mut Visit, client: &Client, shadow: &Shadow, follows: &mut Follows, tab: Option<&Arc<Tab>>) -> Result<()> {
    let id = MachineId::from(visit.machine.clone());
    let dock = opens(visit, client, follows).await?;
    let (dock, held) = taken(visit, client, dock, follows).await?;
    let mut place = place(&held, visit).await?;
    tokio::task::block_in_place(|| place.fill(shadow, visit.disturbed))?;
    trial::at("home-filled", &visit.line());
    place.close().await?;
    tokio::task::block_in_place(written_out);
    stopped(client, &id).await?;
    drop(dock);
    let line = visit.line();
    line.is_gone(false).and_then(|()| line.forward(false)).ok();
    // From here on its disks are its own again, and nothing of the visit is laid over them any more.
    let why = if visit.restarted { "was away when this server was started again" } else { "has switched itself off in the tab" };
    visit.now(Step::Laid, format!("{} {why}, and its disks are as it left them", visit.name))?;
    trial::at("home-laid", &line);
    starts(visit, client).await?;
    if let Some(tab) = tab {
        let said = visit.said.clone();
        tokio::task::block_in_place(|| tab.leaves(&serde_json::json!({ "why": said, "home": true })));
    }
    Ok(())
}

/// Starts a machine that wanted to start anew, and ends the visit.
async fn starts(visit: &mut Visit, client: &Client) -> Result<()> {
    if visit.ended != Some(End::StartsAnew) {
        return visit.now(Step::Over, format!("{} has switched itself off, and is stopped here", visit.name));
    }
    let id = MachineId::from(visit.machine.clone());
    let machine = client.machine(&id);
    let now = machine.get().await?;
    let held = now.phase == Phase::Paused || now.wanted == Phase::Paused;
    if held {
        // It was held still for its tab when the server lost its power. virtax has begun it anew since, and holds that still
        // as well. Nobody has heard of it, and it would wait for ever.
        stopped(client, &id).await?;
    }
    if held || now.phase == Phase::Stopped {
        machine.start().await?;
    }
    let why = if visit.restarted { "was away when this server was started again. It starts" } else { "started itself" };
    visit.now(Step::Over, format!("{} {why} anew here, from its disks as it left them", visit.name))
}

/// Has virtax let go of the machine. That it is stopped is not enough: when ferry was killed while it had the machine, virtax
/// still wants it to run, and would start it from its disk a few seconds later. Nor is it enough that virtax wants it stopped:
/// its worker may still be ending what ferry had, and what it reports of that a moment later would call off a new start. It is
/// done with it when the machine is on no worker any more.
async fn stopped(client: &Client, id: &MachineId) -> Result<()> {
    let machine = client.machine(id);
    let since = Instant::now();
    loop {
        let now = machine.get().await?;
        if now.phase == Phase::Stopped && now.wanted == Phase::Stopped {
            if now.on.is_none() || since.elapsed() > LETS_GO {
                return Ok(());
            }
            tokio::time::sleep(Duration::from_millis(20)).await;
            continue;
        }
        let done = machine.stop().force().wait().await;
        if let Err(error) = done
            && since.elapsed() > Duration::from_secs(20)
        {
            return Err(error).context("virtax does not let go of the old one");
        }
        tokio::time::sleep(Duration::from_millis(20)).await;
    }
}

/// How long virtax's worker is given to let go of a machine that is stopped. After that it is started all the same, and
/// `taken` looks whether that lasts.
const LETS_GO: Duration = Duration::from_secs(8);

/// Opens ferry's dock for the machine, and finds out whether somebody let the old one go on meanwhile.
async fn opens(visit: &mut Visit, client: &Client, follows: &mut Follows) -> Result<Dock> {
    let id = MachineId::from(visit.machine.clone());
    let machine = client.machine(&id);
    // Waited for while the old one is still there: another ferry may be at work here.
    let dock = Dock::open().await?;
    if follows.is_empty() && !visit.disturbed {
        // The ferry that read its disks' logs along was killed. From here on this one does.
        let from_now = |block: &virtax::Block| Ok((block.name.clone(), Follow::from_now(block.disk.as_str())?));
        match machine.get().await?.shape.blocks().map(from_now).collect::<Result<Follows>>() {
            Ok(from_now) => *follows = from_now,
            // Then nobody can say that nothing was written, and all of its disks are compared.
            Err(error) => {
                eprintln!("ferry: the logs of its disks are not read: {error:#}");
                visit.disturbed = true;
                visit.keep()?;
            }
        }
    }
    if machine.get().await?.phase == Phase::Running {
        // Noted first: whoever comes after a ferry that is killed here finds it held still.
        visit.disturbed = true;
        visit.keep()?;
        let _ = machine.pause().wait().await;
    }
    if !visit.disturbed && wrote(follows) {
        visit.disturbed = true;
        visit.keep()?;
    }
    trial::at("home-looked", &visit.line());
    Ok(dock)
}

/// Whether anything was written to the old one's disks until now, or may have been. From now on `Follow::wrote_at_last` knows.
fn wrote(follows: &mut Follows) -> bool {
    let mut wrote = false;
    let watched = follows.iter_mut().try_for_each(|(_, one)| one.watches());
    if let Err(error) = watched.and_then(|()| follow(follows, |_, _| Ok(wrote = true))) {
        eprintln!("ferry: what was written to the old one's disks is not known: {error:#}");
        return true;
    }
    wrote
}

/// Has virtax let go of the old one and start the machine into ferry's hands.
async fn taken(visit: &mut Visit, client: &Client, mut dock: Dock, follows: &mut Follows) -> Result<(Dock, Held)> {
    let id = MachineId::from(visit.machine.clone());
    let machine = client.machine(&id);
    let here = cluster::worker_here(client).await?.name.to_string();
    // Until it is stopped somebody may let it go on once more. That is taken for granted first: a ferry that comes after one that
    // is killed here could not tell any more.
    let before = std::mem::replace(&mut visit.disturbed, true);
    visit.keep()?;
    stopped(client, &id).await?;
    trial::at("home-let-go", &visit.line());
    visit.disturbed = before || follows.iter_mut().any(|(_, one)| one.wrote_at_last());
    visit.keep()?;
    // What comes to its disks from here on is ferry's.
    follows.clear();
    say::step("the old one is stopped");
    trial::at("home-stopped", &visit.line());
    machine.start().await?;
    // The cluster had one worker when the visit began. Another one may have come since.
    let elsewhere = async {
        loop {
            tokio::time::sleep(Duration::from_millis(100)).await;
            let Ok(now) = machine.get().await else { continue };
            if now.wanted == Phase::Stopped {
                // A late report of the machine's last end has called the start off.
                say::step("virtax took the start back, and is asked again");
                let _ = machine.start().await;
            } else if let Some(on) = now.on.filter(|on| on.as_str() != here) {
                return on;
            }
        }
    };
    let held = tokio::select! {
        held = dock.expect(id.as_str()) => held?,
        on = elsewhere => {
            // It has only begun to start there, from its old disk. All of the visit is still here, and is tried again.
            stopped(client, &id).await?;
            // Such as when this worker has no room left. Not tried again without a pause: each time it runs there for a moment.
            tokio::time::sleep(Duration::from_secs(5)).await;
            bail!("virtax started {} on {on} and not here, where all of its visit is: is there no room for it on this worker?", visit.name);
        }
    };
    trial::at("home-held", &visit.line());
    cluster::running(client, &id, Duration::from_secs(60)).await?;
    machine.pause().wait().await.context("virtax does not hold the empty machine still")?;
    say::step("ferry has its place");
    Ok((dock, held))
}

/// The machine's place at home while ferry has it.
struct Place {
    memory: Memory,
    disks: Vec<Disk>,
}

async fn place(held: &Held, visit: &Visit) -> Result<Place> {
    let memory = Memory::of(&held.memory)?;
    ensure!(memory.size() == visit.memory, "virtax gives the machine another size of memory than it had");
    let (storage, mut disks) = (Storage::here()?, Vec::new());
    for (name, _) in &visit.disks {
        let volume = held.disks.iter().find(|(disk, _)| disk == name).with_context(|| format!("there is no disk {name}"))?;
        disks.push(storage.attach(&volume.1, name).await?);
    }
    Ok(Place { memory, disks })
}

impl Place {
    /// Lays all of the shadow. On the disks that is what was written in the tab, or, when they were `disturbed`, everything
    /// that is not as it has to be.
    fn fill(&mut self, shadow: &Shadow, disturbed: bool) -> Result<()> {
        let (memory, size) = shadow.memory();
        let mut holds = vec![0; PART as usize];
        for at in (0..size).step_by(PART as usize) {
            let some = &mut holds[..(size - at).min(PART) as usize];
            memory.read_exact_at(some, at)?;
            if some.iter().any(|byte| *byte != 0) {
                self.memory.lay(at, some)?;
            }
        }
        for (number, disk) in self.disks.iter_mut().enumerate() {
            if !disturbed {
                shadow.away(number, |at, holds| disk.write(at, holds))?;
                continue;
            }
            // Where nothing has to be, the disk is told so, for there may be much of that. The rest is read on both sides, as
            // much at once as virtax's storage server takes: the machine stands still meanwhile.
            let mut is = vec![0; MANY as usize];
            holds.resize(MANY as usize, 0);
            let stretches = shadow.stretches(number, PART)?;
            ensure!(stretches.last().is_some_and(|(from, size, _)| from + size == disk.size()), "a disk has not the size of its copy");
            for (from, size, holding) in stretches {
                if !holding {
                    disk.zero(from, size)?;
                    continue;
                }
                for at in (from..from + size).step_by(MANY as usize) {
                    let some = (from + size - at).min(MANY) as usize;
                    shadow.read_disk(number, at, &mut holds[..some])?;
                    disk.read(at, &mut is[..some])?;
                    for (piece, (holds, is)) in holds[..some].chunks(PART as usize).zip(is[..some].chunks(PART as usize)).enumerate() {
                        if holds != is {
                            disk.write(at + piece as u64 * PART, holds)?;
                        }
                    }
                }
            }
        }
        Ok(())
    }

    /// Lays what has changed since.
    fn follow(&mut self, shadow: &Shadow, pages: &BTreeSet<u32>, blocks: &BTreeSet<(u32, u32)>) -> Result<()> {
        let (memory, _) = shadow.memory();
        let mut page = [0; PAGE];
        for number in pages {
            memory.read_exact_at(&mut page, u64::from(*number) * PAGE as u64)?;
            self.memory.put(u64::from(*number) * PAGE as u64, &page)?;
        }
        for (disk, block) in blocks {
            self.disks[*disk as usize].write(u64::from(*block) * PAGE as u64, &shadow.at_block(*disk as usize, *block)?)?;
        }
        Ok(())
    }

    async fn close(self) -> Result<()> {
        for disk in self.disks {
            disk.close().await?;
        }
        Ok(())
    }
}

/// Lets the machine go on at home, and ends the visit.
async fn goes_on_here(visit: &mut Visit, client: &Client, with: Option<(&Arc<Card>, &Arc<Tab>)>) -> Result<()> {
    let since = Instant::now();
    let line = visit.line();
    // What it sends is its own again.
    if line.has_way() {
        line.is_gone(false)?;
        line.forward(false)?;
    }
    resumed(client, &MachineId::from(visit.machine.clone())).await;
    trial::at("home-resumed", &line);
    if visit.measured.went > 0.0 {
        visit.measured.went += since.elapsed().as_secs_f64();
    }
    let resumed_at = Instant::now();
    visit.measured.at("home");
    if let Some((card, tab)) = with {
        // What came for it while nobody ran it.
        if let Some(port) = &visit.port_here {
            card.turns(To::Port(into_port(port)?));
        }
        let held = visit.measured.went;
        tokio::task::block_in_place(|| tab.leaves(&serde_json::json!({ "why": "it went home", "home": true, "held": held })));
    }
    // As long as virtax is reminded, this has to go on.
    tokio::time::sleep(REMINDS.saturating_sub(resumed_at.elapsed())).await;
    visit.now(Step::Over, format!("{} runs here again, and was held still for {:.2} s on its way home", visit.name, visit.measured.went))?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::super::tab::ZEROS;
    use super::*;

    #[test]
    fn only_what_differs_goes_to_the_tab_and_makes_the_same_of_what_it_has() {
        let (mut was, mut now) = (vec![0; 5 * PAGE], vec![0; 5 * PAGE]);
        (was[PAGE..2 * PAGE].fill(7), now[PAGE..2 * PAGE].fill(7));
        (was[2 * PAGE..3 * PAGE].fill(9), was[3 * PAGE..].fill(5));
        now[3 * PAGE..].fill(5);
        (now[1], now[4 * PAGE + 9]) = (3, 4);
        let mut goes = Pages::default();
        assert!(!goes.add(0, &now[PAGE..2 * PAGE], &was[PAGE..2 * PAGE]));
        assert!(goes.add(8 * PAGE as u64, &now, &was));
        assert!(goes.add(90 * PAGE as u64, &[1; PAGE], &[0; PAGE]));
        assert_eq!(goes.numbers, [8, 10 | ZEROS, 12, 90]);
        assert_eq!(goes.holds[..2 * PAGE].iter().filter(|byte| **byte != 0).count(), 2);
        let mut holds = goes.holds.chunks(PAGE);
        for number in &goes.numbers[..3] {
            let there = &mut was[((number & !ZEROS) as usize - 8) * PAGE..][..PAGE];
            if number & ZEROS != 0 {
                there.fill(0);
            } else {
                there.iter_mut().zip(holds.next().unwrap()).for_each(|(there, differs)| *there ^= differs);
            }
        }
        assert!(was == now);
        assert_eq!((holds.next().unwrap(), holds.next()), (&[1; PAGE][..], None));
    }
}
