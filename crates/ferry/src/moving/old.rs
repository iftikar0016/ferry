//! The old server of a move: it copies the machine while it runs, holds it still for the last changes, gives it away, and
//! then sends on what still comes for it here.

use std::net::TcpStream;
use std::sync::atomic::{AtomicBool, AtomicU64, AtomicUsize, Ordering};
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};
use std::time::{Duration, Instant};

use anyhow::{Context as _, Result, anyhow, bail, ensure};
use ferry_dock::blocks::{Disk, Storage};
use ferry_dock::follow::{Before, Follow, Written};
use ferry_dock::memory::Memory;
use ferry_dock::{Dock, Original, assets_file, state};
use virtax::{Client, Machine, MachineId, Net, Phase};

use super::record::{Measured, Record, Step};
use super::wire::{self, CARRIERS, FRAME, Frame, Kind, New, Offer, Old, Reads, Sends, both};
use super::{ALIVE, LOST, trial};
use crate::cluster::{self, Traces};
use crate::{push, say};

/// The machine is held still once a round takes less than this: the last one is about as long.
const SHORT: Duration = Duration::from_millis(150);
/// Or less than this, once the rounds do not get shorter any more.
const ENOUGH: Duration = Duration::from_millis(600);
/// The most rounds before it is held still all the same.
const ROUNDS: u32 = 60;

/// What comes after a round.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Next {
    Another,
    /// Another, with the machine's processors let run for less of the time: it writes faster than the line carries.
    Slower,
    /// The last, with the machine held still.
    Last,
}

/// Decides that by how long this round took and the one before it.
fn next(round: u32, before: Duration, now: Duration) -> Next {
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

type Talk = Mutex<(Sends, Reads)>;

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
    if record.step == Step::Copies && !record.begun {
        record.begun = true;
        record.keep()?;
        trial::at("old-begun", &line);
        if let Err(error) = moves(&mut record, &client).await {
            // Nothing that failed before the machine was given away takes it from here.
            if record.step != Step::Gone {
                return stays(&mut record, &client, &format!("{error:#}")).await;
            }
        }
    }
    match record.step {
        // It was killed in the middle, before the machine was given away.
        Step::Copies | Step::Holds => return stays(&mut record, &client, "ferry was ended here before the machine was gone").await,
        Step::Gone => {
            if !given(&mut record).await? {
                return stays(&mut record, &client, "the new server never let it go on").await;
            }
        }
        _ => {}
    }
    if record.step == Step::Runs {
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
    if let Ok(original) = Original::of(id.as_str()).await {
        let _ = original.throttle(1.0).await;
    }
    // Only what ferry paused is resumed.
    if matches!(record.step, Step::Holds | Step::Gone) {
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
    tidy(client, record.number).await;
    // The new server is told, so that it does not wait. It lets nothing go on without a word from here in any case.
    for _ in 0..10 {
        let told = tokio::task::block_in_place(|| -> Result<()> {
            let (mut sends, mut reads) = call(record)?;
            sends.say(&Old::Stay)?;
            let _: New = reads.words()?;
            Ok(())
        });
        if told.is_ok() {
            break;
        }
        tokio::time::sleep(Duration::from_millis(500)).await;
    }
    super::clean_up(record);
    Ok(())
}

fn label(number: u32) -> String {
    format!("move-{number:08x}")
}

/// Removes what a ferry that was killed left in the cluster.
async fn tidy(client: &Client, number: u32) {
    let mut traces = Traces::new(client);
    let ours = |labels: &std::collections::BTreeMap<String, String>| labels.get("ferry") == Some(&label(number));
    let all = async {
        for machine in client.machines().list().await?.iter().filter(|one| ours(&one.labels)) {
            traces.machine(&machine.id);
        }
        for point in client.points().list().await?.iter().filter(|one| ours(&one.labels)) {
            traces.point(&point.id);
        }
        traces.remove().await
    };
    if let Err(error) = all.await {
        eprintln!("ferry: not everything ferry made in the cluster is removed: {error:#}");
    }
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
    let memory = Memory::of(&format!("virtax-{id}"))?;
    // From here on everything it writes is noted: its memory's marks begin anew, and its disks' logs with the capture.
    let layers = Before::look()?;
    memory.written()?;

    let mut dock = Dock::open().await?;
    let mut traces = Traces::new(client);
    let copied = copy(client, &machine, &here, &mut dock, &mut traces, record).await;
    let result = async {
        let (point, held) = copied?;
        let mut follows = Vec::new();
        for (name, volume) in &original.disks {
            follows.push((name.clone(), Follow::since_the_capture(volume, &layers)?));
        }
        let first = held.state.clone().context("virtax handed the copy over without its state")?;
        let seen = state::read(&first)?;
        let assets = match seen.assets.as_str() {
            "" => Vec::new(),
            name => std::fs::read(assets_file(name)).context("the files virtax shows the machine are not here")?,
        };
        let storage = Storage::here()?;
        let mut disks = Vec::new();
        for (name, _) in &follows {
            let volume = held.disks.iter().find(|(disk, _)| disk == name).with_context(|| format!("the copy has no disk {name}"))?;
            disks.push(Mutex::new(storage.attach(&volume.1, name).await?));
        }
        let mut carried = push::head(&machine, &here, &point, None)?.machine;
        for (name, disk) in follows.iter().map(|(name, _)| name).zip(&disks) {
            if let Some(block) = carried.blocks.iter_mut().find(|block| block.name == *name) {
                block.size = locked(disk).size();
            }
        }
        let offer = Offer {
            version: wire::VERSION,
            machine: carried,
            address,
            range,
            card: nets[0].name.clone(),
            disks: follows.iter().map(|(name, _)| name.clone()).collect(),
            memory: memory.size(),
            assets: seen.assets,
        };
        let talk = Arc::new(Mutex::new(offered(record, offer, &first, &assets)?));
        record.line().lead(&super::port_of(&id, &nets[0].name)?, address)?;
        record.port_here = Some(super::port_of(&id, &nets[0].name)?);
        record.address = Some(address);
        record.keep()?;
        let carriers = Carriers::open(record)?;
        trial::at("old-offered", &record.line());
        let heart = Heart::beats(&talk);

        record.say(format!("{} is copied while it runs", machine.name));
        let since = Instant::now();
        let mut pieces: Vec<Piece> = pieces(0, memory.size()).map(|(from, size)| Piece::Memory(from, size)).collect();
        for (part, disk) in disks.iter().enumerate() {
            pieces.extend(self::pieces(0, locked(disk).size()).map(|(from, size)| Piece::Disk(part, from, size)));
        }
        let all = tokio::task::block_in_place(|| carriers.round(0, &pieces, &memory, &disks, &mut []))?;
        for disk in disks {
            disk.into_inner().unwrap_or_else(PoisonError::into_inner).close().await?;
        }
        trial::at("old-copied", &record.line());
        Ok::<_, anyhow::Error>((talk, carriers, heart, since, all, follows))
    }
    .await;
    // The copy goes before the machine is held still, and whether all went well or not.
    let removed = traces.remove_machines().await;
    dock.emptied().await;
    drop(dock);
    let (talk, carriers, heart, since, mut before, mut follows) = result?;
    removed?;
    traces.remove().await.context("not everything ferry made in the cluster is removed")?;

    let (mut round, mut took, mut share) = (0, Duration::from_secs(3600), 1.0);
    loop {
        round += 1;
        let began = Instant::now();
        before += tokio::task::block_in_place(|| changes(&carriers, round, &memory, &mut follows))?;
        let now = began.elapsed();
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
    drop(heart);
    carriers.patience(LOST)?;
    let copied = since.elapsed();
    record.now(Step::Holds, format!("{} is held still for its last changes", machine.name))?;
    trial::at("old-holds", &record.line());
    let held = Instant::now();
    client.machine(id.as_str()).pause().wait().await.context("virtax does not hold it still")?;
    say::step("it is paused");
    trial::at("old-paused", &record.line());
    // What comes for it now waits for its new place.
    record.line().gather();
    record.line().forward(true)?;
    let state = original.save().await?;
    say::step("its state is taken");
    let last = tokio::task::block_in_place(|| changes(&carriers, round + 1, &memory, &mut follows))?;
    say::step(&format!("its last changes are there: {}", say::size(last)));
    trial::at("old-sent", &record.line());
    let mut proof = Vec::new();
    // For tests: it is held still for longer, and both servers compare all of it.
    if std::env::var_os("FERRY_PROVE").is_some() {
        let _beats = Heart::beats(&talk);
        proof = fingerprints(client, &machine, &here, record, &memory, &follows).await?;
    }
    tokio::task::block_in_place(|| {
        let (sends, reads) = &mut *locked(&talk);
        if !proof.is_empty() {
            reads.patience(Duration::from_secs(120))?;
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
    record.measured = Some(Measured { copied: copied.as_secs_f64(), held: 0.0, before, last, rounds: round + 1 });
    // Once this is written it never runs here again by itself. Only then does the new server hear that it may.
    record.now(Step::Gone, format!("{} is given to the new server", machine.name))?;
    trial::at("old-gone", &record.line());
    record.line().is_gone(true)?;
    let runs = tokio::task::block_in_place(|| go(&mut locked(&talk), &record.line()));
    if runs.is_err() {
        record.line().let_go();
    }
    if let Ok(true) = runs {
        let held = held.elapsed();
        if let Some(measured) = &mut record.measured {
            measured.held = held.as_secs_f64();
        }
        ran(record)?;
    }
    drop(carriers);
    Ok(())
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
    let (_, held) = copy(client, machine, here, &mut dock, &mut traces, record).await?;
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

fn ran(record: &mut Record) -> Result<()> {
    let held = record.measured.as_ref().map_or(0.0, |measured| measured.held);
    let said = if held > 0.0 { format!(", and was held still for {held:.2} s") } else { String::new() };
    record.now(Step::Runs, format!("{} runs on the new server{said}. This server sends on what still comes for it here, and has to stay on until its old connections end", record.name))?;
    trial::at("old-runs", &record.line());
    Ok(())
}

/// Tells the new server that the machine is its own. True when it runs there, false when it never will.
fn go(talk: &mut (Sends, Reads), line: &ferry_way::Line) -> Result<bool> {
    let (sends, reads) = talk;
    sends.say(&Old::Go)?;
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
/// nowhere or there, and never here. False when it never will run there.
async fn given(record: &mut Record) -> Result<bool> {
    let mut quiet = Instant::now();
    record.line().is_gone(true)?;
    record.line().forward(true)?;
    record.line().let_go();
    loop {
        let heard = tokio::task::block_in_place(|| go(&mut call(record)?, &record.line()));
        match heard {
            Ok(true) => {
                ran(record)?;
                return Ok(true);
            }
            Ok(false) => return Ok(false),
            Err(_) if quiet.elapsed() > Duration::from_secs(10) => {
                record.say(format!(
                    "the new server does not answer, and may have let {} go on already. It is held still here until the new server answers. If that server is lost for good, take the machine back with `ferry moves --take-back {}`",
                    record.name, record.name
                ));
                quiet = Instant::now() + Duration::from_secs(50);
            }
            Err(_) => {}
        }
        if record.wish().exists() && std::fs::read(record.wish())? == b"take back" {
            return Ok(false);
        }
        tokio::time::sleep(Duration::from_millis(200)).await;
    }
}

/// Stays until somebody asks for the end of it.
async fn sends_on(record: &mut Record, client: &Client) -> Result<()> {
    while !record.wish().exists() {
        tokio::time::sleep(Duration::from_millis(500)).await;
    }
    for _ in 0..10 {
        let told = tokio::task::block_in_place(|| {
            let (mut sends, _reads) = call(record)?;
            sends.say(&Old::Over)
        });
        if told.is_ok() {
            break;
        }
        tokio::time::sleep(Duration::from_millis(500)).await;
    }
    // Stopped before the way ends: until then nobody hears it, whatever it does.
    let id = record.machine.clone().context("the move has no machine")?;
    if client.machine(id.as_str()).get().await.is_ok_and(|now| now.phase != Phase::Stopped) {
        client.machine(id.as_str()).stop().force().wait().await.context("the old one is not stopped")?;
    }
    record.now(Step::Over, format!("Nothing is sent on any more. What {} left here is stopped; remove it with `vx machine remove {id}`", record.name))
}

/// Captures the machine and has the worker hand a copy of it to the dock, whose disks are as they were at that moment.
async fn copy(
    client: &Client,
    machine: &Machine,
    here: &virtax::Worker,
    dock: &mut Dock,
    traces: &mut Traces,
    record: &Record,
) -> Result<(virtax::Point, ferry_dock::Held)> {
    let name = label(record.number);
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

/// Offers the machine, and waits until there is a place for it.
fn offered(record: &Record, offer: Offer, state: &[u8], assets: &[u8]) -> Result<(Sends, Reads)> {
    tokio::task::block_in_place(|| {
        let since = Instant::now();
        // The line is there at once, but the other end may not have heard of this one yet.
        let (mut sends, mut reads) = loop {
            match call(record) {
                Ok(both) => break both,
                Err(error) if since.elapsed() > Duration::from_secs(30) => return Err(error),
                Err(_) => std::thread::sleep(Duration::from_millis(200)),
            }
        };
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
struct Heart {
    ended: Arc<AtomicBool>,
    lost: Arc<AtomicBool>,
    thread: Option<std::thread::JoinHandle<()>>,
}

impl Heart {
    fn beats(talk: &Arc<Talk>) -> Self {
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

    fn is_lost(&self) -> bool {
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

#[derive(Clone, Copy)]
enum Piece {
    Memory(u64, u64),
    Disk(usize, u64, u64),
}

fn pieces(from: u64, size: u64) -> impl Iterator<Item = (u64, u64)> {
    (from..from + size).step_by(PIECE as usize).map(move |at| (at, PIECE.min(from + size - at)))
}

/// One round: what the machine wrote since the last.
fn changes(carriers: &Carriers, round: u32, memory: &Memory, follows: &mut [(String, Follow)]) -> Result<u64> {
    let runs = memory.written()?;
    let pieces: Vec<Piece> =
        runs.iter().flat_map(|&(from, size)| pieces(from, size)).map(|(from, size)| Piece::Memory(from, size)).collect();
    carriers.round(round, &pieces, memory, &[], follows)
}

/// The connections that carry the machine.
struct Carriers(Vec<Talk>);

impl Carriers {
    fn open(record: &Record) -> Result<Self> {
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

    fn patience(&self, patience: Duration) -> Result<()> {
        self.0.iter().try_for_each(|talk| locked(talk).1.patience(patience))
    }

    /// Sends one round and waits until all of it is laid. Answers how many bytes went over the line. The disks' logs all go
    /// over one connection: what was written later has to come later. In the first round zeros are left out, as the new
    /// place has nothing else yet.
    fn round(
        &self,
        round: u32,
        pieces: &[Piece],
        memory: &Memory,
        disks: &[Mutex<Disk>],
        follows: &mut [(String, Follow)],
    ) -> Result<u64> {
        let (next, sent) = (AtomicUsize::new(0), AtomicU64::new(0));
        let mut follows = Some(follows);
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
                        for (part, (_, follow)) in follows.into_iter().flatten().enumerate() {
                            let part = u8::try_from(part)?;
                            follow.more(|write| {
                                match write {
                                    Written::Bytes(at, bytes) => count += parts(sends, Kind::Disk, part, at, bytes)?,
                                    Written::Zeros(at, size) => {
                                        let end = at + size;
                                        for at in (at..end).step_by(1 << 30) {
                                            let size = u32::try_from((end - at).min(1 << 30))?;
                                            count += sends.frame(&Frame { kind: Kind::DiskZeros, part, at, size }, &[])?;
                                        }
                                    }
                                }
                                Ok(())
                            })?;
                        }
                        let mut buffer = vec![0; PIECE as usize];
                        while let Some(piece) = pieces.get(next.fetch_add(1, Ordering::Relaxed)) {
                            let (kind, part, from, size) = match *piece {
                                Piece::Memory(from, size) => (Kind::Memory, 0, from, size),
                                Piece::Disk(part, from, size) => (Kind::Disk, part, from, size),
                            };
                            let into = &mut buffer[..usize::try_from(size)?];
                            match kind {
                                Kind::Disk => locked(&disks[part]).read(from, into)?,
                                _ => memory.read(from, into)?,
                            }
                            for (at, holds) in (from..).step_by(FRAME).zip(into.chunks(FRAME)) {
                                let zeros = holds.iter().all(|byte| *byte == 0);
                                if zeros && round == 0 {
                                    continue;
                                }
                                let kind = if zeros { Kind::MemoryZeros } else { kind };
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

fn parts(sends: &mut Sends, kind: Kind, part: u8, at: u64, bytes: &[u8]) -> Result<u64> {
    let mut sent = 0;
    for (at, holds) in (at..).step_by(FRAME).zip(bytes.chunks(FRAME)) {
        sent += sends.frame(&Frame { kind, part, at, size: u32::try_from(holds.len())? }, holds)?;
    }
    Ok(sent)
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
    fn a_machine_is_held_still_once_it_does_not_get_shorter_and_slowed_down_only_when_it_is_long() {
        use Next::{Another, Last, Slower};
        assert_eq!(after(&[120]), [Last]);
        assert_eq!(after(&[900, 300, 170, 165]), [Another, Another, Another, Last]);
        assert_eq!(after(&[4000, 3900, 2000, 1900, 500, 480]), [Another, Slower, Another, Slower, Another, Last]);
        assert_eq!(next(ROUNDS, Duration::from_secs(9), Duration::from_secs(9)), Last);
    }
}
