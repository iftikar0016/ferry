//! The old server of a move: it copies the machine while it runs, holds it still for the last changes, gives it away, and
//! then sends on what still comes for it here.

use std::collections::HashMap;
use std::fs::File;
use std::io::{BufReader, BufWriter, Read as _, Seek as _, Write};
use std::net::{Ipv4Addr, TcpStream};
use std::sync::atomic::{AtomicBool, AtomicU64, AtomicUsize, Ordering};
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};
use std::time::{Duration, Instant};

use anyhow::{Context as _, Result, anyhow, bail, ensure};
use ferry_bill::Processor;
use ferry_dock::blocks::{Disk, Storage};
use ferry_dock::follow::{Before, Follow, Written};
use ferry_dock::memory::Memory;
use ferry_dock::{Dock, Original, assets_file, is_ready, processor, state};
use ferry_way::{ASK_AGAIN, Known, TCP, Through};
use virtax::{Client, Machine, MachineId, Net, Phase};

use super::record::{Measured, Record, Step};
use super::wire::{self, CARRIERS, FRAME, Frame, Kind, New, Offer, Old, Reads, Sends, both};
use super::{ALIVE, LOST, trial};
use crate::cluster::{self, Traces};
use crate::fronting::passage::Passage;
use crate::fronting::{Asks, Says};
use crate::{push, say};

/// The machine is held still once a round takes less than this: the last one is about as long.
const SHORT: Duration = Duration::from_millis(150);
/// Or less than this, once the rounds do not get shorter any more.
const ENOUGH: Duration = Duration::from_millis(600);
/// The most rounds before it is held still all the same.
const ROUNDS: u32 = 60;

/// What comes after a round.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Next {
    Another,
    /// Another, with the machine's processors let run for less of the time: it writes faster than the line carries.
    Slower,
    /// The last, with the machine held still.
    Last,
}

/// Decides that by how long this round took and the one before it.
pub(crate) fn next(round: u32, before: Duration, now: Duration) -> Next {
    let shrinks = now < before.mul_f64(0.75);
    if now < SHORT || round >= ROUNDS || (now < ENOUGH && !shrinks) {
        Next::Last
    } else if shrinks {
        Next::Another
    } else {
        Next::Slower
    }
}
/// How large the pieces are that the threads take turns with.
const PIECE: u64 = 4 << 20;

pub(crate) type Talk = Mutex<(Sends, Reads)>;

fn locked<T>(of: &Mutex<T>) -> MutexGuard<'_, T> {
    of.lock().unwrap_or_else(PoisonError::into_inner)
}

/// Does what is left of the move, from whatever step it was at, and ends when nothing is.
pub async fn go_on(mut record: Record) -> Result<()> {
    let line = record.line();
    if !line.is_laid() {
        line.lay(&record.ends())?;
    }
    let client = cluster::connect().await?;
    let mut why = "ferry was ended here before the machine was gone".to_owned();
    if record.step == Step::Copies && !record.begun {
        record.begun = true;
        record.keep()?;
        trial::at("old-begun", &line);
        if let Err(error) = moves(&mut record, &client).await {
            why = format!("{error:#}");
        }
    }
    if record.step == Step::Gone
        && let Some(taken_back) = given(&mut record).await?
    {
        // From here on it is as if it had never been given away: a ferry that is killed now does not offer it again.
        record.now(Step::Holds, format!("{} goes on here again", record.name))?;
        why = taken_back;
    }
    // Nothing that failed before the machine was given away takes it from here.
    if matches!(record.step, Step::Copies | Step::Holds) {
        stays(&mut record, &client, &why).await?;
    }
    if record.step == Step::Stays {
        tells(&mut record).await?;
    }
    if record.step == Step::Runs {
        super::keep_way(&record);
        sends_on(&mut record, &client).await?;
    }
    super::clean_up(&record);
    Ok(())
}

/// A connection for words to the new server.
fn call(record: &Record) -> Result<(Sends, Reads)> {
    let there = (record.line().there(), wire::PORT);
    let stream = TcpStream::connect_timeout(&there.into(), LOST).context("the new server is not reached")?;
    both(stream, LOST)
}

/// Gives the machine back to itself here: it was never let go on elsewhere, and will not be.
async fn stays(record: &mut Record, client: &Client, why: &str) -> Result<()> {
    let id = MachineId::from(record.machine.clone().context("the move has no machine")?);
    if record.line().has_way() {
        record.line().is_gone(false)?;
        record.line().forward(false)?;
        record.line().let_go();
    }
    if let Some(mut passage) = Passage::of_move(record.number)? {
        // Whoever comes by the front finds it here again.
        passage.stays()?;
    }
    if let Ok(original) = Original::of(id.as_str()).await {
        let _ = original.throttle(1.0).await;
    }
    // Only what ferry paused is resumed.
    if record.step == Step::Holds {
        loop {
            let machine = client.machine(&id);
            match tokio::time::timeout(Duration::from_secs(20), machine.resume().wait()).await {
                Ok(Ok(_)) => break,
                _ if machine.get().await.is_ok_and(|now| now.phase == Phase::Running) => break,
                Ok(Err(error)) => record.say(format!("{} does not go on yet: {error}", record.name)),
                Err(_) => record.say(format!("{} does not go on yet", record.name)),
            }
            tokio::time::sleep(Duration::from_millis(200)).await;
        }
    }
    record.now(Step::Stays, format!("{} runs on here, and nowhere else: {why}", record.name))?;
    if let Err(error) = super::tidy(client, record.number).await {
        eprintln!("ferry: not everything ferry made in the cluster is removed: {error:#}");
    }
    Ok(())
}

/// Tells the new server that the machine stays, for as long as it takes: until then it may hold a place for it. It lets
/// nothing go on without a word from here in any case.
async fn tells(record: &mut Record) -> Result<()> {
    let since = Instant::now();
    let mut said = false;
    while !record.told && !record.is_wished("end") {
        let answer = tokio::task::block_in_place(|| -> Result<New> {
            let (mut sends, mut reads) = call(record)?;
            sends.say(&Old::Stay { who: record.who })?;
            reads.words()
        });
        match answer {
            Ok(New::Runs) => {
                record.say(format!("{0} runs on the new server as well: it had heard that it may. There are two of it now, and one has to be stopped", record.name));
                break;
            }
            Ok(_) => break,
            Err(_) if !said && since.elapsed() > Duration::from_secs(60) => {
                said = true;
                record.say(format!(
                    "{0} runs on here. The new server does not answer, and may keep a place for it until it does. If that server is lost for good, say `ferry moves --end {0}`",
                    record.name
                ));
            }
            Err(_) => {}
        }
        tokio::time::sleep(Duration::from_millis(500)).await;
    }
    record.told = true;
    record.keep()
}

/// Copies the machine and gives it away.
async fn moves(record: &mut Record, client: &Client) -> Result<()> {
    let id = record.machine.clone().context("the move has no machine")?;
    let machine = client.machine(id.as_str()).get().await?;
    let here = cluster::worker_here(client).await?;
    let nets: Vec<_> = machine.shape.nets().cloned().collect();
    ensure!(nets.len() == 1, "ferry moves machines with one network card, and {} has {}", machine.name, nets.len());
    let address = nets[0].address.as_deref().context("the machine has no address yet")?.parse()?;
    let networks = client.networks().list().await?;
    let range = networks.iter().find(|one| one.id == nets[0].network).and_then(|one| one.range.clone());

    let original = Original::of(&id).await?;
    // Nothing is copied before the new server has said that the machine can go on there.
    let state = looked_at(record, client, &machine, &original).await?;
    let could = tokio::task::block_in_place(|| asks(record, &state))?;
    record.say(could);
    trial::at("old-asked", &record.line());
    // One that stands behind a front has to be reached by it there as well.
    let mut passage = Passage::of(&id)?;
    if let Some(passage) = &mut passage {
        tokio::task::block_in_place(|| led(record, passage))?;
        trial::at("old-led", &record.line());
    }
    let memory = Memory::of(&format!("virtax-{id}"))?;
    // From here on everything it writes is noted: its memory's marks begin anew, and its disks' logs with the capture.
    let layers = Before::look(original.disks.iter().map(|(_, volume)| volume.as_str()))?;
    memory.written()?;

    let mut dock = Dock::open().await?;
    let mut traces = Traces::new(client);
    let copied = copy(client, &machine, &here, &mut dock, &mut traces, record.number).await;
    let result = async {
        let (point, held) = copied?;
        let mut follows = Vec::new();
        for (name, volume) in &original.disks {
            follows.push((name.clone(), Follow::since_the_capture(volume, &layers)?));
        }
        let names: Vec<String> = follows.iter().map(|(name, _)| name.clone()).collect();
        // Read along from now on: a copy may take long, and virtax does not keep all of a log for ever.
        let aside = Aside::begins(follows)?;
        let first = held.state.clone().context("virtax handed the copy over without its state")?;
        let seen = state::read(&first)?;
        let assets = match seen.assets.as_str() {
            "" => Vec::new(),
            name => std::fs::read(assets_file(name)).context("the files virtax shows the machine are not here")?,
        };
        let storage = Storage::here()?;
        let mut disks = Vec::new();
        for name in &names {
            let volume = held.disks.iter().find(|(disk, _)| disk == name).with_context(|| format!("the copy has no disk {name}"))?;
            disks.push(Mutex::new(storage.attach(&volume.1, name).await?));
        }
        let mut carried = push::head(&machine, &here, &point, None)?.machine;
        for (name, disk) in names.iter().zip(&disks) {
            if let Some(block) = carried.blocks.iter_mut().find(|block| block.name == *name) {
                block.size = locked(disk).size();
            }
        }
        let offer = Offer {
            version: wire::VERSION,
            who: record.who,
            machine: carried,
            address,
            range,
            card: nets[0].name.clone(),
            disks: names,
            memory: memory.size(),
            assets: seen.assets,
        };
        let talk = Arc::new(Mutex::new(offered(record, offer, &first, &assets)?));
        record.line().lead(&super::port_of(&id, &nets[0].name)?, address)?;
        record.port_here = Some(super::port_of(&id, &nets[0].name)?);
        record.address = Some(address);
        record.keep()?;
        if let Some(passage) = &passage {
            passage.ways(Some(record), false)?;
        }
        let carriers = Carriers::open(record)?;
        trial::at("old-offered", &record.line());
        let heart = Heart::beats(&talk);

        record.say(format!("{} is copied while it runs", machine.name));
        let since = Instant::now();
        let mut pieces: Vec<Piece> = pieces(0, memory.size()).map(|(from, size)| Piece::Memory(from, size)).collect();
        for (part, disk) in disks.iter().enumerate() {
            pieces.extend(self::pieces(0, locked(disk).size()).map(|(from, size)| Piece::Disk(part, from, size)));
        }
        let all = tokio::task::block_in_place(|| carriers.round(0, &pieces, &Here(&memory, &disks), &mut [], None))?;
        for disk in disks {
            disk.into_inner().unwrap_or_else(PoisonError::into_inner).close().await?;
        }
        trial::at("old-copied", &record.line());
        Ok::<_, anyhow::Error>((talk, carriers, heart, since, all, aside))
    }
    .await;
    // The copy goes before the machine is held still, and whether all went well or not.
    let removed = traces.remove_machines().await;
    dock.emptied().await;
    drop(dock);
    let (talk, carriers, heart, since, mut before, aside) = result?;
    removed?;
    traces.remove().await.context("not everything ferry made in the cluster is removed")?;

    // What was written while it was copied goes first, in its order.
    let (mut follows, mut written) = tokio::task::block_in_place(|| aside.end())?;
    before += tokio::task::block_in_place(|| carriers.round(1, &[], &Here(&memory, &[]), &mut [], Some(&mut written)))?;
    drop(written);

    let (mut round, mut took, mut share) = (1, Duration::from_secs(3600), 1.0);
    loop {
        round += 1;
        let began = Instant::now();
        before += tokio::task::block_in_place(|| changes(&carriers, round, &memory, &mut follows))?;
        let now = began.elapsed();
        undisturbed(client, &machine, Phase::Running).await?;
        ensure!(!record.wish().exists(), "somebody asked for it to stay");
        ensure!(!heart.is_lost(), "the new server does not answer any more");
        say::step(&format!("round {round} took {:.3} s", now.as_secs_f64()));
        match next(round, took, now) {
            Next::Last => break,
            Next::Slower if share > 0.1 => {
                share = f64::max(share * 0.6, 0.1);
                original.throttle(share).await?;
                record.say(format!("{} writes faster than the line carries, and is slowed down to {:.0} % for a moment", machine.name, share * 100.0));
            }
            _ => {}
        }
        took = now;
    }

    // From here on it is held still, and every step counts. A line that says nothing is given up sooner.
    carriers.patience(LOST)?;
    let copied = since.elapsed();
    record.now(Step::Holds, format!("{} is held still for its last changes", machine.name))?;
    trial::at("old-holds", &record.line());
    let held = Instant::now();
    record.times();
    client.machine(id.as_str()).pause().wait().await.context("virtax does not hold it still")?;
    say::step("it is paused");
    record.took("paused");
    trial::at("old-paused", &record.line());
    // What comes for it now waits for its new place.
    record.line().gather();
    // First what comes by the front, so that none of it is taken for something that came to this server itself.
    if let Some(passage) = &passage {
        passage.served().after(Some(&record.line()))?;
    }
    record.line().forward(true)?;
    let state = original.save().await?;
    say::step("its state is taken");
    record.took("state taken");
    let last = tokio::task::block_in_place(|| changes(&carriers, round + 1, &memory, &mut follows))?;
    say::step(&format!("its last changes are there: {}", say::size(last)));
    record.took("last changes laid there");
    trial::at("old-sent", &record.line());
    let mut proof = Vec::new();
    // For tests: it is held still for longer, and both servers compare all of it.
    if std::env::var_os("FERRY_PROVE").is_some() {
        proof = fingerprints(client, &machine, &here, record, &memory, &follows).await?;
    }
    ensure!(!heart.is_lost(), "the new server does not answer any more");
    drop(heart);
    tokio::task::block_in_place(|| {
        let (sends, reads) = &mut *locked(&talk);
        if !proof.is_empty() {
            reads.patience(Duration::from_secs(120))?;
        }
        if let Some(passage) = &passage {
            // None can come by the front any more without the new server seeing it.
            sends.say(&Old::Fronted(passage.known()?))?;
        }
        sends.say(&Old::Last { proof })?;
        sends.whole(Kind::State, &state)?;
        sends.flush()?;
        trial::at("old-given", &record.line());
        loop {
            match reads.words()? {
                New::Ready => return Ok(()),
                New::Alive => {}
                New::Refuse(why) | New::Never(why) => bail!("the new server does not take it: {why}"),
                other => bail!("the new server says {other:?} out of turn"),
            }
        }
    })?;
    say::step("the new server has all of it");
    record.took("new server ready");
    // What nobody else has touched since is what the new server has.
    undisturbed(client, &machine, Phase::Paused).await?;
    record.took("asked virtax whether nobody touched it");
    record.measured = Some(Measured { copied: copied.as_secs_f64(), held: 0.0, before, last, rounds: round + 1 });
    // Once this is written it never runs here again by itself. Only then does the new server hear that it may.
    record.now(Step::Gone, format!("{} is given to the new server", machine.name))?;
    record.took("written that it is gone");
    trial::at("old-gone", &record.line());
    record.line().is_gone(true)?;
    let runs = tokio::task::block_in_place(|| go(&mut locked(&talk), record.who, &record.line()));
    if runs.is_err() {
        record.line().let_go();
    }
    if let Ok(true) = runs {
        let held = held.elapsed();
        record.took("told, and it runs there");
        if let Some(measured) = &mut record.measured {
            measured.held = held.as_secs_f64();
        }
        ran(record)?;
    }
    drop(carriers);
    Ok(())
}

/// Gives the new server a line of its own to the front that the machine stands behind.
fn led(record: &Record, passage: &mut Passage) -> Result<()> {
    passage.change(|one| one.by = Some(record.number))?;
    let (mut sends, mut reads) = reached(record)?;
    let refused = |answer| match answer {
        New::Refuse(why) | New::Never(why) => anyhow!("nothing of it was copied. The new server does not take it: {why}"),
        other => anyhow!("the new server says {other:?} out of turn"),
    };
    sends.say(&Old::Front(passage.carried()))?;
    let server = match reads.words()? {
        New::Key(server) => server,
        other => return Err(refused(other)),
    };
    let seat = match passage.asks(&Asks::Lets { server }).context("nothing of it was copied, as it stands behind a front")? {
        Says::Seat(seat) => seat,
        other => bail!("nothing of it was copied. The front does not let the new server in: {other:?}"),
    };
    sends.say(&Old::Seat(seat))?;
    reads.patience(Duration::from_secs(30))?;
    match reads.words()? {
        New::Reaches => Ok(()),
        other => Err(refused(other)),
    }
}

/// The machine's state as it is now, for which it has to be held still for a moment. That is kept first: if ferry is killed in
/// that moment, the next one lets the machine go on.
async fn looked_at(record: &mut Record, client: &Client, machine: &Machine, original: &Original) -> Result<Vec<u8>> {
    let handle = client.machine(&machine.id);
    record.now(Step::Holds, format!("{} is held still for a moment, to see what it needs", machine.name))?;
    let since = Instant::now();
    handle.pause().wait().await.context("virtax does not hold it still")?;
    trial::at("old-looks", &record.line());
    let state = original.save().await?;
    handle.resume().wait().await.context("virtax does not let it go on")?;
    say::step(&format!("it was held still for {:.3} s to look at it", since.elapsed().as_secs_f64()));
    record.now(Step::Copies, format!("{} runs, and the new server is asked whether it can go on there", machine.name))?;
    Ok(state)
}

/// Asks the new server whether a machine in this state could go on there, and says that it can. That it cannot, and what
/// helps, is an error.
fn asks(record: &Record, state: &[u8]) -> Result<String> {
    let here = processor::here()?;
    let machine = processor::of(&state::read(state)?)?;
    let (mut sends, mut reads) = reached(record)?;
    sends.say(&Old::Asks { version: wire::VERSION, name: record.name.clone(), here: here.clone() })?;
    sends.whole(Kind::State, state)?;
    sends.flush()?;
    reads.patience(Duration::from_secs(60))?;
    let answer = reads.words().context("the new server does not answer: does it have the same version of ferry?")?;
    verdict(&record.name, &machine, answer)
}

/// What the new server's answer means for the machine, which was shown the processor `machine`.
fn verdict(name: &str, machine: &Processor, answer: New) -> Result<String> {
    let is_ready = is_ready(machine);
    match answer {
        New::Fits { on, signature } => {
            let how = if is_ready { "it was made ready to travel" } else { "all that its processor was shown to have is there" };
            // Linux looks once, when it starts, which faults of its processor it has to guard against.
            let guards = match signature == machine.signature {
                true => "",
                false => ". Its kernel keeps the guards against faults of processors that it chose for its old one, until it is started anew",
            };
            Ok(format!("{name} can move as it is, to {on}: {how}{guards}"))
        }
        New::Lacks { on, lacks, ready } => {
            let list = |of: &[String]| of.iter().map(|one| format!("\n  - {one}")).collect::<String>();
            let helps = match (is_ready, ready.is_empty()) {
                (false, true) => format!(
                    "Make it ready first: `ferry ready {name}` restarts it once. Then say the same `ferry move` again, the new server still waits"
                ),
                (false, false) => format!("`ferry ready` would not help, as a machine made ready needs what is not there either:{}", list(&ready)),
                // Before 0.6.0 a machine made ready was shown one thing more, which some servers hide.
                (true, true) => format!("It was made ready by an older ferry. Say `ferry ready {name}` once more, which restarts it. Then say the same `ferry move` again, the new server still waits"),
                (true, false) => "It was made ready already, and can go to another server only".to_owned(),
            };
            bail!("nothing of it was copied. It cannot go on on the new server, {on}, for want of:{}\n{helps}", list(&lacks))
        }
        New::Refuse(why) | New::Never(why) => bail!("nothing of it was copied. The new server does not take it: {why}"),
        other => bail!("the new server says {other:?} out of turn"),
    }
}

/// The fingerprints of the memory and the disks of the machine, which is paused: its disks as virtax itself copies them.
async fn fingerprints(
    client: &Client,
    machine: &Machine,
    here: &virtax::Worker,
    record: &Record,
    memory: &Memory,
    follows: &[(String, Follow)],
) -> Result<Vec<String>> {
    let mut all = vec![tokio::task::block_in_place(|| memory.fingerprint())?];
    let mut dock = Dock::open().await?;
    let mut traces = Traces::new(client);
    let (_, held) = copy(client, machine, here, &mut dock, &mut traces, record.number).await?;
    for (name, _) in follows {
        let volume = held.disks.iter().find(|(disk, _)| disk == name).with_context(|| format!("the copy has no disk {name}"))?;
        let mut disk = Storage::here()?.attach(&volume.1, name).await?;
        all.push(tokio::task::block_in_place(|| disk.fingerprint())?);
        disk.close().await?;
    }
    traces.remove_machines().await?;
    dock.emptied().await;
    drop(dock);
    traces.remove().await?;
    Ok(all)
}

/// Whether the machine is as ferry left it: virtax's own moves ask the kernel for the pages it wrote as ferry does, and what
/// one is told the other never hears. Such a move may also have been called off again since.
pub(crate) async fn undisturbed(client: &Client, before: &Machine, phase: Phase) -> Result<()> {
    let now = client.machine(&before.id).get().await?;
    ensure!(
        now.moving.is_none() && now.arriving.is_none() && now.on == before.on && now.called_off == before.called_off,
        "virtax itself began to move the machine meanwhile; try again when it has"
    );
    ensure!(now.phase == phase && now.wanted == phase, "somebody asked virtax for something else with the machine meanwhile: it is {:?}", now.wanted);
    Ok(())
}

pub(crate) fn ran(record: &mut Record) -> Result<()> {
    // Who wished that it stays came too late, and does not mean what comes after.
    let _ = std::fs::remove_file(record.wish());
    let held = record.measured.as_ref().map_or(0.0, |measured| measured.held);
    let said = if held > 0.0 { format!(", and was held still for {held:.2} s") } else { String::new() };
    record.now(Step::Runs, format!("{} runs on the new server{said}. This server sends on what still comes for it here, and has to stay on until its old connections end", record.name))?;
    trial::at("old-runs", &record.line());
    Ok(())
}

/// Tells the new server that the machine is its own. True when it runs there, false when it never will.
pub(crate) fn go(talk: &mut (Sends, Reads), who: u64, line: &ferry_way::Line) -> Result<bool> {
    let (sends, reads) = talk;
    sends.say(&Old::Go { who })?;
    // Right behind it, so that it is there when the machine goes on.
    line.let_go();
    trial::at("old-told", line);
    reads.patience(Duration::from_secs(70))?;
    loop {
        match reads.words()? {
            New::Runs => return Ok(true),
            New::Never(_) => return Ok(false),
            New::Alive => {}
            other => bail!("the new server says {other:?} out of turn"),
        }
    }
}

/// Says that the machine is given away until the new server has heard it, however long that takes. Meanwhile it runs
/// nowhere or there, and never here. Answers why it goes on here after all: it never ran there and never will, or somebody
/// who knows has said so.
pub(crate) async fn given(record: &mut Record) -> Result<Option<String>> {
    let mut quiet = Instant::now();
    // After a restart of the server the way may not be there yet. To be heard comes first.
    super::keep_way(record);
    loop {
        if record.is_wished("take back") {
            let _ = std::fs::remove_file(record.wish());
            return Ok(Some("somebody here took it back".to_owned()));
        }
        let heard = tokio::task::block_in_place(|| go(&mut call(record)?, record.who, &record.line()));
        match heard {
            Ok(true) => {
                ran(record)?;
                return Ok(None);
            }
            Ok(false) => return Ok(Some("the new server never let it go on, and never will".to_owned())),
            Err(_) if quiet.elapsed() > Duration::from_secs(10) => {
                record.say(format!(
                    "the new server does not answer, and may have let {0} go on already. It is held still here until the new server answers. If that server is lost for good, take the machine back with `ferry moves --take-back {0}`",
                    record.name
                ));
                quiet = Instant::now() + Duration::from_secs(50);
            }
            Err(_) => {}
        }
        tokio::time::sleep(Duration::from_millis(200)).await;
    }
}

/// Stays until somebody asks for the end of it, or for the moment from which this server can be switched off.
async fn sends_on(record: &mut Record, client: &Client) -> Result<()> {
    let id = record.machine.clone().context("the move has no machine")?;
    let mut passage = Passage::of_move(record.number)?;
    if let Some(passage) = &mut passage {
        passage.change(|one| one.gone = true)?;
    }
    expected(record, passage.as_ref());
    let (mut waits, mut asked, mut looked) = (String::new(), Asked::new(), false);
    let broken = loop {
        // Decided before, by a ferry that was killed since: the new server may have taken its line away by now.
        if let Some(broken) = ended(record) {
            break broken;
        }
        if record.is_wished("end") {
            break record.line().through().map_or(0, |all| all.len());
        }
        let off = record.is_wished("off");
        // Once in any case: many that virtax knows of have ended long ago, and are not to be counted.
        if off || !looked {
            looked = true;
            match tokio::task::block_in_place(|| needs(record, passage.as_ref(), &mut asked)) {
                Err(error) if !off => eprintln!("ferry: it is not known what goes on through this server: {error:#}"),
                Ok(_) if !off => {}
                needs => {
                    let needs = needs?;
                    if needs.is_empty() {
                        break 0;
                    }
                    let said = format!("{} still needs this server: {}", record.name, needs.join("; "));
                    if said != waits {
                        record.say(said.clone());
                        waits = said;
                    }
                }
            }
        }
        tokio::time::sleep(Duration::from_millis(500)).await;
    };
    record.wished(&format!("{ENDED}{broken}"))?;
    // Stopped before the way ends: until then nobody hears it, whatever it does.
    if let Some(left) = client.machines().list().await?.into_iter().find(|one| one.id.as_str() == id)
        && left.phase != Phase::Stopped
    {
        client.machine(id.as_str()).stop().force().wait().await.context("the old one is not stopped")?;
    }
    let since = Instant::now();
    let mut heard = false;
    while !heard && since.elapsed() < Duration::from_secs(30) {
        let answer = tokio::task::block_in_place(|| -> Result<New> {
            let (mut sends, mut reads) = call(record)?;
            sends.say(&Old::Over { who: record.who })?;
            reads.words()
        });
        heard = answer.is_ok();
        if !heard {
            tokio::time::sleep(Duration::from_millis(500)).await;
        }
    }
    if let Some(passage) = &passage {
        tokio::task::block_in_place(|| passage.forget());
    }
    let there = if heard { "" } else { ". The new server did not hear it: say `ferry moves --end` there as well" };
    let breaks = match broken {
        0 => String::new(),
        1 => ". 1 connection that went through here is broken by that".to_owned(),
        more => format!(". {more} connections that went through here are broken by that"),
    };
    record.now(
        Step::Over,
        format!(
            "Nothing of {0} goes through this server any more, and as far as {0} goes it can be switched off now{breaks}. What {0} left here is stopped, an old copy; to remove it say `vx machine remove {id}`{there}",
            record.name
        ),
    )
}

/// The wish that a ferry leaves for the next one once the forwarding ends, with how many connections that breaks.
const ENDED: &str = "ended ";

fn ended(record: &Record) -> Option<usize> {
    std::fs::read_to_string(record.wish()).ok()?.strip_prefix(ENDED)?.parse().ok()
}

/// Counts every connection that began here before the machine went, also one that has said nothing since. What came by the
/// front does not need this server.
fn expected(record: &Record, passage: Option<&Passage>) {
    let seeds = (|| -> Result<()> {
        let address = record.address.context("the machine has no address")?;
        let (fronted, others) = match passage.map(Passage::served) {
            Some(served) => (served.known()?, served.others()?),
            None => Default::default(),
        };
        let flows: Vec<_> = Known::note(address)?.flows().into_iter().chain(others).filter(|flow| !fronted.contains(flow)).collect();
        record.line().expects(&flows)
    })();
    if let Err(error) = seeds {
        eprintln!("ferry: connections that say nothing are not counted: {error:#}");
    }
}

/// When the machine was asked last about each connection, by who is at the other end and both ports.
type Asked = HashMap<(Ipv4Addr, u16, u16), Instant>;

/// Whether the machine is to be asked about a connection now, that has been silent for so long. It is asked once, and again when
/// no answer came. One that has answered may only be ending, and is left alone for as long as that takes.
fn is_due(asked: Option<Duration>, quiet: Duration) -> bool {
    match asked {
        None => true,
        Some(ago) if quiet >= ago => ago > Duration::from_secs(1),
        Some(ago) => ago > ASK_AGAIN,
    }
}

/// What still needs this server, in words; nothing when it can be switched off.
fn needs(record: &Record, passage: Option<&Passage>, asked: &mut Asked) -> Result<Vec<String>> {
    let mut needs: Vec<String> = passage.and_then(Passage::needs).into_iter().collect();
    let key = |one: &Through| (one.far, one.far_port, one.near_port);
    let mut all = record.line().through()?;
    let due: Vec<Through> =
        all.iter().filter(|one| one.protocol == TCP && is_due(asked.get(&key(one)).map(Instant::elapsed), one.quiet)).copied().collect();
    if !due.is_empty() {
        record.line().knocks(&due)?;
        asked.extend(due.iter().map(|one| (key(one), Instant::now())));
        // Those that the machine has not any more are gone by then.
        std::thread::sleep(Duration::from_secs(1));
        all = record.line().through()?;
    }
    // In an order that does not change, so that the same is said once.
    all.sort_by_key(key);
    needs.extend(all.iter().take(5).map(ToString::to_string));
    if all.len() > 5 {
        needs.push(format!("and {} more", all.len() - 5));
    }
    Ok(needs)
}

/// Captures the machine and has the worker hand a copy of it to the dock, whose disks are as they were at that moment.
pub(crate) async fn copy(
    client: &Client,
    machine: &Machine,
    here: &virtax::Worker,
    dock: &mut Dock,
    traces: &mut Traces,
    number: u32,
) -> Result<(virtax::Point, ferry_dock::Held)> {
    let name = super::label(number);
    let point = client.machine(&machine.id).capture().name(&name).label("ferry", &name).await?;
    traces.point(&point.id);
    let point = cluster::kept(client, &point.id).await?;
    let (mut boot, mut blocks) = (None, Vec::new());
    for of in &point.disks {
        let copying = client.disk(&of.disk).copy().name(&name).label("ferry", &name).wait();
        let copy = cluster::within(cluster::MAKING, "the cluster does not copy a disk", copying).await?;
        traces.disk(&copy.id);
        match of.name.as_str() {
            "boot" => boot = Some(copy.id),
            name => blocks.push(virtax::Block::new(name, copy.id)),
        }
    }
    let boot = boot.context("the machine has no disk called boot")?;
    let mut copy = client.machines().create_from_point(&point.id, boot).name(&name).label("ferry", &name).on(&here.name);
    for block in blocks {
        copy = copy.block(block);
    }
    for net in machine.shape.nets() {
        copy = copy.net(Net::new(&net.name, &net.network));
    }
    let copy = copy.await.context("the cluster does not make a copy of the machine to read")?;
    traces.machine(&copy.id);
    let held = dock.expect(copy.id.as_str()).await?;
    Ok((point, held))
}

/// The first connection to the new server. The line is there at once, but its other end may not have heard of this one yet.
fn reached(record: &Record) -> Result<(Sends, Reads)> {
    let since = Instant::now();
    loop {
        match call(record) {
            Ok(both) => return Ok(both),
            Err(error) if since.elapsed() > Duration::from_secs(30) => return Err(error),
            Err(_) => std::thread::sleep(Duration::from_millis(200)),
        }
    }
}

/// Offers the machine, and waits until there is a place for it.
pub(crate) fn offered(record: &Record, offer: Offer, state: &[u8], assets: &[u8]) -> Result<(Sends, Reads)> {
    tokio::task::block_in_place(|| {
        let (mut sends, mut reads) = reached(record)?;
        sends.say(&Old::Offer(Box::new(offer)))?;
        sends.whole(Kind::State, state)?;
        sends.whole(Kind::Assets, assets)?;
        sends.flush()?;
        reads.patience(Duration::from_secs(180))?;
        match reads.words()? {
            New::Take => {}
            New::Refuse(why) | New::Never(why) => bail!("the new server does not take it: {why}"),
            other => bail!("the new server says {other:?} out of turn"),
        }
        reads.patience(LOST)?;
        Ok((sends, reads))
    })
}

/// Asks the new server every moment whether it is there.
pub(crate) struct Heart {
    ended: Arc<AtomicBool>,
    lost: Arc<AtomicBool>,
    thread: Option<std::thread::JoinHandle<()>>,
}

impl Heart {
    pub(crate) fn beats(talk: &Arc<Talk>) -> Self {
        let (ended, lost) = (Arc::new(AtomicBool::new(false)), Arc::new(AtomicBool::new(false)));
        let thread = std::thread::spawn({
            let (talk, ended, lost) = (Arc::clone(talk), Arc::clone(&ended), Arc::clone(&lost));
            move || {
                while !ended.load(Ordering::Acquire) {
                    let asked = (|| -> Result<()> {
                        let (sends, reads) = &mut *locked(&talk);
                        sends.say(&Old::Alive)?;
                        ensure!(matches!(reads.words()?, New::Alive), "it says something else");
                        Ok(())
                    })();
                    if asked.is_err() {
                        lost.store(true, Ordering::Release);
                        return;
                    }
                    std::thread::park_timeout(ALIVE);
                }
            }
        });
        Self { ended, lost, thread: Some(thread) }
    }

    pub(crate) fn is_lost(&self) -> bool {
        self.lost.load(Ordering::Acquire)
    }
}

impl Drop for Heart {
    fn drop(&mut self) {
        self.ended.store(true, Ordering::Release);
        if let Some(thread) = self.thread.take() {
            thread.thread().unpark();
            let _ = thread.join();
        }
    }
}

/// Where the pieces of a machine are read.
pub(crate) trait Source: Sync {
    fn memory(&self, from: u64, into: &mut [u8]) -> Result<()>;
    fn disk(&self, part: usize, from: u64, into: &mut [u8]) -> Result<()>;
}

/// A machine that is here: its memory, and a copy of its disks.
struct Here<'a>(&'a Memory, &'a [Mutex<Disk>]);

impl Source for Here<'_> {
    fn memory(&self, from: u64, into: &mut [u8]) -> Result<()> {
        self.0.read(from, into)
    }
    fn disk(&self, part: usize, from: u64, into: &mut [u8]) -> Result<()> {
        locked(&self.1[part]).read(from, into)
    }
}

#[derive(Clone, Copy)]
pub(crate) enum Piece {
    Memory(u64, u64),
    Disk(usize, u64, u64),
}

pub(crate) fn pieces(from: u64, size: u64) -> impl Iterator<Item = (u64, u64)> {
    (from..from + size).step_by(PIECE as usize).map(move |at| (at, PIECE.min(from + size - at)))
}

/// One round: what the machine wrote since the last.
fn changes(carriers: &Carriers, round: u32, memory: &Memory, follows: &mut [(String, Follow)]) -> Result<u64> {
    let runs = memory.written()?;
    let pieces: Vec<Piece> =
        runs.iter().flat_map(|&(from, size)| pieces(from, size)).map(|(from, size)| Piece::Memory(from, size)).collect();
    carriers.round(round, &pieces, &Here(memory, &[]), follows, None)
}

/// The connections that carry the machine.
pub(crate) struct Carriers(Vec<Talk>);

impl Carriers {
    pub(crate) fn open(record: &Record) -> Result<Self> {
        (0..CARRIERS)
            .map(|number| {
                let (mut sends, reads) = call(record)?;
                reads.patience(Duration::from_secs(60))?;
                sends.say(&Old::Carrier { number })?;
                Ok(Mutex::new((sends, reads)))
            })
            .collect::<Result<_>>()
            .map(Self)
    }

    pub(crate) fn patience(&self, patience: Duration) -> Result<()> {
        self.0.iter().try_for_each(|talk| locked(talk).1.patience(patience))
    }

    /// Sends one round and waits until all of it is laid. Answers how many bytes went over the line. The disks' logs all go
    /// over one connection: what was written later has to come later. In the first round zeros are left out, as the new
    /// place has nothing else yet.
    pub(crate) fn round(
        &self,
        round: u32,
        pieces: &[Piece],
        source: &dyn Source,
        follows: &mut [(String, Follow)],
        written: Option<&mut File>,
    ) -> Result<u64> {
        let (next, sent) = (AtomicUsize::new(0), AtomicU64::new(0));
        let mut follows = Some((follows, written));
        std::thread::scope(|scope| {
            let running: Vec<_> = self
                .0
                .iter()
                .map(|talk| {
                    let follows = follows.take();
                    let (next, sent) = (&next, &sent);
                    scope.spawn(move || -> Result<()> {
                        let (sends, reads) = &mut *locked(talk);
                        let mut count = 0;
                        if let Some((follows, written)) = follows {
                            let mut send = |part, write: Written<'_>| {
                                count += write_sent(sends, part, write)?;
                                Ok(())
                            };
                            if let Some(written) = written {
                                again(written, &mut send)?;
                            }
                            for (part, (_, follow)) in follows.iter_mut().enumerate() {
                                let part = u8::try_from(part)?;
                                follow.more(|write| send(part, write))?;
                            }
                        }
                        let mut buffer = vec![0; PIECE as usize];
                        while let Some(piece) = pieces.get(next.fetch_add(1, Ordering::Relaxed)) {
                            let (kind, part, from, size) = match *piece {
                                Piece::Memory(from, size) => (Kind::Memory, 0, from, size),
                                Piece::Disk(part, from, size) => (Kind::Disk, part, from, size),
                            };
                            let into = &mut buffer[..usize::try_from(size)?];
                            match kind {
                                Kind::Disk => source.disk(part, from, into)?,
                                _ => source.memory(from, into)?,
                            }
                            for (at, holds) in (from..).step_by(FRAME).zip(into.chunks(FRAME)) {
                                let zeros = holds.iter().all(|byte| *byte == 0);
                                if zeros && round == 0 {
                                    continue;
                                }
                                let kind = match kind {
                                    Kind::Disk if zeros => Kind::DiskZeros,
                                    _ if zeros => Kind::MemoryZeros,
                                    kind => kind,
                                };
                                let frame = Frame { kind, part: u8::try_from(part)?, at, size: u32::try_from(holds.len())? };
                                count += sends.frame(&frame, if zeros { &[] } else { holds })?;
                            }
                        }
                        sends.mark(round.into())?;
                        reads.mark(round.into())?;
                        sent.fetch_add(count, Ordering::Relaxed);
                        Ok(())
                    })
                })
                .collect();
            running.into_iter().try_for_each(|thread| thread.join().map_err(|_| anyhow!("a thread died"))?)
        })?;
        Ok(sent.into_inner())
    }
}

/// Sends one write of a disk.
fn write_sent(sends: &mut Sends, part: u8, write: Written<'_>) -> Result<u64> {
    let mut sent = 0;
    match write {
        Written::Bytes(at, bytes) => {
            for (at, holds) in (at..).step_by(FRAME).zip(bytes.chunks(FRAME)) {
                sent += sends.frame(&Frame { kind: Kind::Disk, part, at, size: u32::try_from(holds.len())? }, holds)?;
            }
        }
        Written::Zeros(at, size) => {
            let end = at + size;
            for at in (at..end).step_by(1 << 30) {
                let size = u32::try_from((end - at).min(1 << 30))?;
                sent += sends.frame(&Frame { kind: Kind::DiskZeros, part, at, size }, &[])?;
            }
        }
    }
    Ok(sent)
}

/// What is written to the disks while the machine is copied, read along and kept in a file.
/// A look at the disks' logs that takes longer is worth a word.
const SLOW_LOOK: Duration = Duration::from_secs(1);

pub(crate) struct Aside {
    ended: Arc<AtomicBool>,
    reads: std::thread::JoinHandle<Result<(Follows, File)>>,
}

pub(crate) type Follows = Vec<(String, Follow)>;

impl Aside {
    pub(crate) fn begins(mut follows: Follows) -> Result<Self> {
        let ended = Arc::new(AtomicBool::new(false));
        let mut into = BufWriter::new(super::record::nameless()?);
        let reads = std::thread::spawn({
            let ended = Arc::clone(&ended);
            move || loop {
                let (last, began) = (ended.load(Ordering::Acquire), Instant::now());
                for (part, (_, follow)) in follows.iter_mut().enumerate() {
                    let part = u8::try_from(part)?;
                    if let Err(error) = follow.more(|write| keep(&mut into, part, write)) {
                        eprintln!("ferry: the disks' logs are not read any more, {:.1} s after this look began: {error:#}", began.elapsed().as_secs_f64());
                        return Err(error);
                    }
                }
                if began.elapsed() > SLOW_LOOK {
                    crate::say::step(&format!("a look at the disks' logs took {:.1} s", began.elapsed().as_secs_f64()));
                }
                if last {
                    let mut file = into.into_inner().map_err(|error| anyhow!("what is written meanwhile is not kept: {error}"))?;
                    file.rewind()?;
                    return Ok((follows, file));
                }
                std::thread::park_timeout(Duration::from_millis(200));
            }
        });
        Ok(Self { ended, reads })
    }

    /// Everything that was written until now, and what reads on from there.
    pub(crate) fn end(self) -> Result<(Follows, File)> {
        self.ended.store(true, Ordering::Release);
        self.reads.thread().unpark();
        self.reads.join().map_err(|_| anyhow!("a thread died"))?
    }
}

/// Keeps one write: the disk, the kind, where, how much, and the bytes.
fn keep(into: &mut impl Write, part: u8, write: Written<'_>) -> Result<()> {
    let (kind, at, size, holds): (u8, u64, u64, &[u8]) = match write {
        Written::Bytes(at, bytes) => (1, at, bytes.len() as u64, bytes),
        Written::Zeros(at, size) => (2, at, size, &[]),
    };
    into.write_all(&[part, kind])?;
    into.write_all(&at.to_le_bytes())?;
    into.write_all(&size.to_le_bytes())?;
    into.write_all(holds).context("what is written meanwhile is not kept")
}

/// Hands on what was kept, in its order.
pub(crate) fn again(from: &mut File, take: &mut impl FnMut(u8, Written<'_>) -> Result<()>) -> Result<()> {
    let end = from.metadata()?.len();
    let (mut from, mut at) = (BufReader::new(from), 0);
    while at < end {
        let mut head = [0; 18];
        from.read_exact(&mut head)?;
        let word = |at: usize| u64::from_le_bytes(std::array::from_fn(|byte| head[at + byte]));
        let (place, size) = (word(2), word(10));
        at += head.len() as u64;
        if head[1] == 1 {
            let mut holds = vec![0; usize::try_from(size)?];
            from.read_exact(&mut holds)?;
            at += size;
            take(head[0], Written::Bytes(place, &holds))?;
        } else {
            take(head[0], Written::Zeros(place, size))?;
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn after(rounds: &[u64]) -> Vec<Next> {
        let mut before = 3_600_000;
        let decide = |(round, now): (usize, &u64)| {
            let decided = next(round as u32 + 1, Duration::from_millis(before), Duration::from_millis(*now));
            before = *now;
            decided
        };
        rounds.iter().enumerate().map(decide).collect()
    }

    #[test]
    fn a_connection_that_is_ending_is_not_kept_from_it_by_asking() {
        let seconds = Duration::from_secs;
        assert!(is_due(None, seconds(0)));
        // No answer yet: asked again soon. An answer: not before its last minute is over.
        assert!(!is_due(Some(Duration::from_millis(500)), seconds(9)) && is_due(Some(seconds(2)), seconds(9)));
        assert!(!is_due(Some(seconds(2)), seconds(1)) && !is_due(Some(seconds(70)), seconds(69)) && is_due(Some(seconds(76)), seconds(75)));
    }

    #[test]
    fn a_machine_that_lacks_something_there_is_not_sent_and_hears_what_helps() {
        let machine = Processor { signature: 7, ..Processor::default() };
        let said = |answer| verdict("shop", &machine, answer);
        let lacks = |ready: &[&str]| New::Lacks { on: "X".into(), lacks: vec!["avx512f".into()], ready: ready.iter().map(|one| (*one).into()).collect() };
        let helps = said(lacks(&[])).unwrap_err().to_string();
        assert!(helps.contains("nothing of it was copied") && helps.contains("- avx512f") && helps.contains("`ferry ready shop`"), "{helps}");
        let not = said(lacks(&["avx2"])).unwrap_err().to_string();
        assert!(not.contains("would not help") && not.contains("- avx2"), "{not}");
        assert!(said(New::Refuse("no".into())).is_err() && said(New::Ready).is_err());
        let name = |part: u32, says: &[u8]| {
            let word = |at: usize| u32::from_le_bytes(std::array::from_fn(|byte| says.get(part as usize * 16 + at * 4 + byte).copied().unwrap_or(0)));
            ferry_bill::CpuidLeaf(0x8000_0002 + part, 0, std::array::from_fn(word))
        };
        let ours = b"x86-64-v3 (made ready to travel by ferry)";
        let before = Processor { leaves: (0..3).map(|part| name(part, ours)).collect(), ..Processor::default() };
        assert!(is_ready(&before));
        let again = verdict("shop", &before, lacks(&[])).unwrap_err().to_string();
        assert!(again.contains("`ferry ready shop` once more"), "{again}");
        assert!(verdict("shop", &before, lacks(&["avx2"])).unwrap_err().to_string().contains("another server only"));
        let fits = |signature| said(New::Fits { on: "X".into(), signature }).unwrap();
        assert!(!fits(7).contains("guards") && fits(8).contains("guards"));
    }

    #[test]
    fn what_is_kept_aside_comes_again_as_it_was() {
        let mut file = tempfile::tempfile().unwrap();
        let bytes: Vec<u8> = (0..5000u32).map(|n| n as u8).collect();
        let writes = [(0, Written::Bytes(512, &bytes[..512])), (1, Written::Zeros(0, 1 << 33)), (0, Written::Bytes(0, &bytes))];
        writes.iter().for_each(|(part, write)| keep(&mut file, *part, *write).unwrap());
        file.rewind().unwrap();
        let mut came = 0;
        again(&mut file, &mut |part, write| {
            assert_eq!((part, write), writes[came]);
            came += 1;
            Ok(())
        })
        .unwrap();
        assert_eq!(came, 3);
    }

    #[test]
    fn a_machine_is_held_still_once_it_does_not_get_shorter_and_slowed_down_only_when_it_is_long() {
        use Next::{Another, Last, Slower};
        assert_eq!(after(&[120]), [Last]);
        assert_eq!(after(&[900, 300, 170, 165]), [Another, Another, Another, Last]);
        assert_eq!(after(&[4000, 3900, 2000, 1900, 500, 480]), [Another, Slower, Another, Slower, Another, Last]);
        assert_eq!(next(ROUNDS, Duration::from_secs(9), Duration::from_secs(9)), Last);
    }
}
