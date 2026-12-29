//! The new server of a move: it makes a place for the machine, lays what comes into it, and lets it go on once it is told
//! that the machine is its own.
//!
//! The place is an ordinary machine of this cluster, paused. When all of it has come, virtax's own monitor takes it, still
//! paused, and from then on nothing of it needs ferry. So to let it go on is to resume it, and that can be asked for again
//! after ferry was killed.

use std::net::{Shutdown, TcpListener, TcpStream};
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Condvar, Mutex, PoisonError};
use std::time::{Duration, Instant};

use anyhow::{Context as _, Result, anyhow, bail, ensure};
use ferry_bill::Processor;
use ferry_dock::blocks::{Disk, Storage};
use ferry_dock::memory::Memory;
use ferry_dock::{Dock, Held, assets_file, processor, state};
use virtax::{Client, MachineId, NetworkId, Phase};

use super::record::{Record, Step};
use super::wire::{self, CARRIERS, Kind, New, Offer, Old, Reads, Sends, both};
use super::{ALIVE, LOST, trial};
use crate::cluster::{self, Traces};
use crate::fronting::passage::Passage;
use crate::fronting::{Asks, Says};
use crate::land::{Empty, write_whole};
use crate::{egress, say};

/// The rounds up to this one are large: the whole machine, and what it wrote while that came.
const LARGE: u64 = 1;

/// Has this server's disk finish what it has to write. Later, while the machine is held still, a few words have to be safe on
/// it before the machine may go on, and they would wait for all of the machine before them.
pub(crate) fn written_out() {
    if let Ok(folder) = std::fs::File::open("/var/lib") {
        // SAFETY: a plain system call on this descriptor.
        unsafe { libc::syncfs(std::os::fd::AsRawFd::as_raw_fd(&folder)) };
    }
}

/// How long the cluster is given to let the machine go on.
const RESUMING: Duration = Duration::from_secs(60);
/// How long the old server may be silent before somebody here is told what can be done without it.
const SILENT: Duration = Duration::from_secs(30);

/// Does what is left of the move, from whatever step it was at, and ends when nothing is.
pub async fn go_on(mut record: Record) -> Result<()> {
    let line = record.line();
    // Laid anew only when it is not there: packets of a machine that moved go over it.
    if !line.is_laid() {
        line.lay(&record.ends())?;
    }
    if !record.begun {
        record.begun = true;
        record.keep()?;
    }
    if record.step == Step::Copies {
        // It was killed while the machine came. Of what came nothing ran, and the old server still has it.
        give_up(&mut record, "ferry was ended here while the machine came").await?;
    }
    let listener = TcpListener::bind((line.here(), wire::PORT)).context("cannot listen on the line")?;
    listener.set_nonblocking(true)?;
    let mut since = Instant::now();
    loop {
        // Whatever went wrong before: a machine that is this server's goes on, with the old server or without it.
        if record.step == Step::Go {
            runs(&mut record).await?;
        }
        if record.step == Step::Runs {
            super::keep_way(&record);
        }
        let stream = loop {
            wishes(&mut record).await?;
            if record.is_over() {
                super::clean_up(&record);
                return Ok(());
            }
            if record.step == Step::Ready && since.elapsed() > SILENT {
                record.say(format!(
                    "{0} is here, held still, and the old server says nothing. It may have let it go on there. If that server is lost for good, let it go on here with `ferry moves --take-over {0}`",
                    record.name
                ));
                since = Instant::now() + Duration::from_secs(600);
            }
            match listener.accept() {
                Ok((stream, _)) => break stream,
                Err(error) if error.kind() == std::io::ErrorKind::WouldBlock => {
                    // Before the machine is here every moment counts; after that nobody is in a hurry.
                    let pause = if record.step == Step::Ready { 20 } else { 200 };
                    tokio::time::sleep(Duration::from_millis(pause)).await;
                }
                Err(error) => return Err(error.into()),
            }
        };
        stream.set_nonblocking(false)?;
        let (sends, reads) = both(stream, LOST)?;
        // An error is a line that was cut, or an old server that has nothing to say now. It comes again.
        let visited = visit(&mut record, &listener, sends, reads).await;
        since = Instant::now();
        if record.step == Step::Copies {
            let why = visited.err().map_or_else(|| "the old server said no more".to_owned(), |error| format!("{error:#}"));
            give_up(&mut record, &why).await?;
        }
    }
}

/// What somebody here has asked for with `ferry moves`, or with Ctrl-C while nothing had come yet.
async fn wishes(record: &mut Record) -> Result<()> {
    match record.step {
        Step::Waits if record.is_wished("stay") => {
            forgets(record.number)?;
            record.told = true;
            record.now(Step::Stays, "Nothing was received")
        }
        Step::Ready if record.is_wished("take over") => {
            record.now(Step::Go, format!("{} is this server's now: somebody here said so", record.name))?;
            runs(record).await
        }
        Step::Runs if record.is_wished("end") => {
            record.line().forward(false).ok();
            record.now(Step::Over, format!("{} has nothing at its old place any more", record.name))
        }
        Step::Stays if record.is_wished("end") => {
            record.told = true;
            record.keep()
        }
        _ => Ok(()),
    }
}

/// One connection of the old server, from its first word to its last.
async fn visit(record: &mut Record, listener: &TcpListener, mut sends: Sends, mut reads: Reads) -> Result<()> {
    loop {
        let words: Old = tokio::task::block_in_place(|| reads.words())?;
        match (words, record.step) {
            (Old::Alive, _) => sends.say(&New::Alive)?,
            // Nothing is begun by that: whoever asks may come again.
            (Old::Asks { version, name, here }, Step::Waits) => {
                let state = tokio::task::block_in_place(|| reads.whole(Kind::State))?;
                let answer = match version == wire::VERSION {
                    true => could(&state, &here).unwrap_or_else(|error| New::Refuse(format!("{error:#}"))),
                    false => New::Refuse(OTHER_VERSION.to_owned()),
                };
                if !matches!(answer, New::Fits { .. }) {
                    record.say(format!("{name} cannot come as it is: its old server says why. This one still waits"));
                }
                sends.say(&answer)?;
            }
            (Old::Front(carried), Step::Waits) => {
                forgets(record.number)?;
                let passage = Passage::comes(carried, record.number)?;
                trial::at("new-key", &record.line());
                sends.say(&New::Key(passage.public()))?;
            }
            (Old::Seat(seat), Step::Waits) => match tokio::task::block_in_place(|| reaches(record.number, seat)) {
                Ok(()) => {
                    trial::at("new-reaches", &record.line());
                    sends.say(&New::Reaches)?;
                }
                Err(error) => sends.say(&New::Refuse(format!("{error:#}")))?,
            },
            (Old::Offer(offer), Step::Waits) => {
                record.who = offer.who;
                record.now(Step::Copies, format!("{} comes from {}", offer.machine.name, record.name))?;
                record.name.clone_from(&offer.machine.name);
                record.keep()?;
                trial::at("new-offered", &record.line());
                if let Err(error) = receive(record, listener, *offer, &mut sends, &mut reads).await {
                    // Whoever asked hears why, if the line still carries it.
                    let _ = sends.say(&New::Refuse(format!("{error:#}")));
                    return Err(error);
                }
                sends.say(&New::Ready)?;
            }
            // Whatever is here came by the first use, and nobody else has a say in it.
            (Old::Offer(_) | Old::Asks { .. }, _) => sends.say(&New::Refuse("this was used before: say `ferry receive` there again".to_owned()))?,
            (Old::Stay { .. }, Step::Waits) => {
                forgets(record.number)?;
                sends.say(&New::Never("nothing has come yet".to_owned()))?;
            }
            (Old::Go { who } | Old::Stay { who } | Old::Over { who }, _) if who != record.who => {
                sends.say(&New::Never("another machine has come by this".to_owned()))?;
            }
            (Old::Go { .. }, Step::Ready | Step::Go | Step::Runs | Step::Over) => {
                if record.step == Step::Ready {
                    record.took("waited for the word");
                    trial::at("new-told", &record.line());
                    // Written before anything runs: a ferry that is killed from here on lets the machine go on all the same.
                    record.now(Step::Go, format!("{} is this server's now", record.name))?;
                    record.took("written that it is this server's");
                }
                if record.step == Step::Go {
                    runs(record).await?;
                }
                sends.say(&New::Runs)?;
            }
            // Somebody has taken it back there, though it runs here.
            (Old::Stay { .. }, Step::Go | Step::Runs | Step::Over) => sends.say(&New::Runs)?,
            (Old::Stay { .. } | Old::Go { .. }, _) => {
                if record.step != Step::Stays {
                    give_up(record, "the old server keeps the machine").await?;
                }
                sends.say(&New::Never(record.said.clone()))?;
                record.told = true;
                record.keep()?;
                return Ok(());
            }
            (Old::Over { .. }, Step::Runs | Step::Over) => {
                // Written first: a ferry that is killed in between would send to a line that nobody is at any more.
                record.now(Step::Over, format!("{} has nothing at its old place any more", record.name))?;
                sends.say(&New::Over)?;
                // The answer goes over a line that is taken away next.
                tokio::time::sleep(Duration::from_secs(2)).await;
                return Ok(());
            }
            (Old::Over { .. } | Old::Last { .. } | Old::Carrier { .. } | Old::Front(_) | Old::Seat(_) | Old::Fronted(_), _) => bail!("the old server says something out of turn"),
        }
    }
}

/// Takes its seat at the front that the machine stands behind, and sees whether the front is reached from here.
fn reaches(number: u32, seat: u16) -> Result<()> {
    let mut passage = Passage::of_move(number)?.context("the old server says something out of turn")?;
    passage.change(|one| one.seat = seat)?;
    passage.lays()?;
    match passage.asks_long(&Asks::Where).context("this machine stands behind a front, and has to be reached by it here too")? {
        Says::At { .. } => Ok(()),
        other => bail!("the front does not let this server in: {other:?}"),
    }
}

/// Forgets the front of a machine that did not come.
fn forgets(number: u32) -> Result<()> {
    if let Some(passage) = Passage::of_move(number)? {
        passage.forget();
    }
    Ok(())
}

/// Lets the machine go on. It is asked for as often as it takes: nobody else runs it, and nobody will.
async fn runs(record: &mut Record) -> Result<()> {
    let client = cluster::connect().await?;
    let id = MachineId::from(record.machine.clone().context("no machine was made for it")?);
    record.took("reached virtax");
    // What it sends belongs to what began at its old place, unless it begins here.
    super::keep_way(record);
    let _ = record.line().forward(true);
    loop {
        let machine = client.machine(&id);
        let resumed = tokio::time::timeout(RESUMING, machine.resume().wait()).await;
        match resumed {
            Ok(Ok(_)) => break,
            Ok(Err(error)) if machine.get().await.is_ok_and(|now| now.phase == Phase::Running) => {
                say::step(&format!("it runs already: {error}"));
                break;
            }
            Ok(Err(error)) => record.say(format!("{} does not go on yet: {error}", record.name)),
            Err(_) => record.say(format!("{} does not go on yet", record.name)),
        }
        tokio::time::sleep(Duration::from_millis(300)).await;
    }
    record.took("virtax let it go on");
    trial::at("new-resumed", &record.line());
    record.now(Step::Runs, format!("{} runs here", record.name))?;
    trial::at("new-runs", &record.line());
    Ok(())
}

/// Removes everything that was made for a machine that does not come.
async fn give_up(record: &mut Record, why: &str) -> Result<()> {
    ensure!(matches!(record.step, Step::Copies | Step::Ready), "the machine is this server's, and stays");
    super::tidy(&cluster::connect().await?, record.number).await.context("what was made for the machine is not removed")?;
    tokio::task::block_in_place(|| forgets(record.number))?;
    record.now(Step::Stays, why)
}

/// What holds the machine while it comes.
struct Place {
    memory: Memory,
    disks: Vec<Mutex<Disk>>,
}

async fn receive(
    record: &mut Record,
    listener: &TcpListener,
    offer: Offer,
    sends: &mut Sends,
    reads: &mut Reads,
) -> Result<()> {
    ensure!(offer.version == wire::VERSION, OTHER_VERSION);
    let (first, assets) = tokio::task::block_in_place(|| Ok::<_, anyhow::Error>((reads.whole(Kind::State)?, reads.whole(Kind::Assets)?)))?;
    let empty = fits(&first)?;
    let assets = keep_assets(&offer.assets, &assets)?;

    let client = cluster::connect().await?;
    let here = cluster::worker_here(&client).await?;
    let network = network(&client, record.network.as_deref(), &offer).await?;
    let mut nets = Vec::new();
    for net in &offer.machine.nets {
        let mut given = egress::net(net, &network)?.address(offer.address.to_string());
        for name in &net.names {
            given = given.found_as(name);
        }
        nets.push(given);
    }
    let mut dock = Dock::open().await?;
    let mut traces = Traces::new(&client);
    let name = offer.machine.name.clone();
    let asked = Empty { client: &client, here: &here, carried: &offer.machine, disks: &name, label: &super::label(record.number), nets };
    let came = async {
        let machine = asked.ask(&name, &mut traces).await?;
        record.machine = Some(machine.id.to_string());
        record.address = Some(offer.address);
        record.keep()?;
        trial::at("new-made", &record.line());
        let held = dock.expect(machine.id.as_str()).await?;
        let port = held.ports.iter().find(|(card, _)| *card == offer.card);
        let port = port.context("virtax gives the machine no port here")?.1.clone();
        record.line().lead(&port, offer.address)?;
        record.port_here = Some(port);
        record.keep()?;
        let mut passage = Passage::of_move(record.number)?;
        if let Some(passage) = &mut passage {
            passage.change(|one| (one.machine, one.card, one.address) = (record.machine.clone(), offer.card.clone(), Some(offer.address)))?;
            passage.ways(Some(record), false)?;
            // It says there that the machine is here, once it is.
            passage.installs()?;
        }
        // Virtax then expects it paused, and leaves it so once its own monitor has it.
        cluster::running(&client, &machine.id, RESUMING).await?;
        client.machine(&machine.id).pause().wait().await.context("virtax does not hold the empty machine still")?;
        let place = Arc::new(place(&held, &offer).await?);
        sends.say(&New::Take)?;

        let carriers = carriers(listener)?;
        trial::at("new-placed", &record.line());
        let laying = Laying::begin(carriers, &place)?;
        let last = last(sends, reads, passage.as_ref()).await;
        let laid = tokio::task::block_in_place(|| laying.end(last.is_ok()));
        // What broke a connection says more than that it broke.
        let (state, proof) = match (last, laid) {
            (Ok(last), Ok(())) => last,
            (_, Err(error)) | (Err(error), Ok(())) => return Err(error),
        };
        record.times();
        trial::at("new-came", &record.line());
        let place = Arc::into_inner(place).context("somebody still lays pages")?;
        let proof = proof.as_slice();
        if let [memory, disks @ ..] = proof {
            tokio::task::block_in_place(|| -> Result<()> {
                ensure!(place.memory.fingerprint()? == *memory, "the memory did not come as it was");
                for (disk, was) in place.disks.iter().zip(disks) {
                    let is = disk.lock().map_err(|_| anyhow!("a thread that wrote the disk died"))?.fingerprint()?;
                    ensure!(is == *was, "a disk did not come as it was");
                }
                Ok(())
            })?;
            record.say(format!("proved: the memory and {} disk came byte for byte", disks.len()));
        }
        let settling = async {
            for disk in place.disks {
                disk.into_inner().map_err(|_| anyhow!("a thread that wrote the disk died"))?.close().await?;
            }
            let closed = Instant::now();
            // The old server gives the machine up once it hears that all of it is here. What came while it ran was written out
            // then, and this is the little that is left: a power cut may not take it any more. Virtax takes the machine meanwhile.
            let safe = tokio::task::spawn_blocking(move || {
                written_out();
                closed.elapsed()
            });
            dock.settle(&held, state::without(&state, &empty)?, assets.as_ref()).await?;
            let settled = closed.elapsed();
            say::step(&format!("virtax has it after {:.3} s, and its disks are safe after {:.3} s", settled.as_secs_f64(), safe.await?.as_secs_f64()));
            Ok::<_, anyhow::Error>(closed)
        };
        // The old server holds the machine still meanwhile, and gives up when it hears nothing.
        tokio::pin!(settling);
        loop {
            tokio::select! {
                settled = &mut settling => break record.took_until("disks closed", settled?),
                () = tokio::time::sleep(ALIVE) => sends.say(&New::Alive)?,
            }
        }
        Ok(machine.id)
    }
    .await;
    match came {
        Ok(id) => {
            traces.keep_machine(&id);
            drop(dock);
            record.took("in virtax's own monitor");
            trial::at("new-settled", &record.line());
            record.now(Step::Ready, format!("{name} is here, held still"))?;
            record.took("written that it is here");
            trial::at("new-ready", &record.line());
            Ok(())
        }
        Err(error) => {
            // The machine goes first: while it is there, its disks and its memory are the dock's.
            let removed = traces.remove().await;
            dock.emptied().await;
            drop(dock);
            // Then there is nothing to remove any more.
            if removed.is_ok() {
                record.machine = None;
            }
            Err(error)
        }
    }
}

const OTHER_VERSION: &str = "the two servers have different versions of ferry";

/// Whether a machine in this state can go on on this worker, asked before anything is made for it. Answers the registers
/// that are left out here.
fn fits(bytes: &[u8]) -> Result<Vec<(u32, u64)>> {
    let (lacks, empty) = lacks(bytes, &processor::here()?)?;
    if !lacks.is_empty() {
        return Err(crate::land::Refused(lacks).into());
    }
    Ok(empty)
}

/// What a machine in this state lacks on this worker, which has `here`, and the registers that are left out here.
fn lacks(bytes: &[u8], here: &Processor) -> Result<(Vec<String>, Vec<(u32, u64)>)> {
    let state = state::read(bytes)?;
    let lacks = processor::lacks(&processor::of(&state)?, here);
    if !lacks.is_empty() {
        return Ok((lacks, Vec::new()));
    }
    let tried = processor::try_on(&state)?;
    Ok((tried.refused, tried.empty))
}

/// Answers a server that asks whether its machine in this state could go on here, and if not, whether it could once it was
/// made ready there: on a server that has `there`.
fn could(state: &[u8], there: &Processor) -> Result<New> {
    let here = processor::here()?;
    let (on, signature) = (here.model.clone(), here.signature);
    let (lacks, _) = lacks(state, &here)?;
    if lacks.is_empty() {
        return Ok(New::Fits { on, signature });
    }
    let mut ready = processor::lacks(&processor::made_ready(there), &here);
    if !processor::counts_at(there.tsc_khz)? {
        ready.push(format!("a clock that can count at {:.1} MHz, as its own does", f64::from(there.tsc_khz) / 1000.0));
    }
    Ok(New::Lacks { on, lacks, ready })
}

fn keep_assets(name: &str, bytes: &[u8]) -> Result<Option<(String, PathBuf)>> {
    if name.is_empty() {
        return Ok(None);
    }
    ensure!(name.bytes().all(|byte| byte.is_ascii_alphanumeric()), "the assets have a name that is none");
    let path = assets_file(name);
    if !path.exists() {
        write_whole(&path, bytes)?;
    }
    Ok(Some((name.to_owned(), path)))
}

/// The network the machine is put on: the one named, or one that has its address, or a new one like its old one.
async fn network(client: &Client, asked: Option<&str>, offer: &Offer) -> Result<NetworkId> {
    if asked.is_some() {
        return cluster::network(client, asked).await;
    }
    let networks = client.networks().list().await?;
    let has = |range: &Option<String>| range.as_deref().is_some_and(|range| super::within(range, offer.address));
    match (networks.iter().find(|network| has(&network.range)), &offer.range) {
        (Some(network), _) => Ok(network.id.clone()),
        (None, Some(range)) => {
            let made = client.networks().create().name("ferry-move").range(range).await;
            Ok(made.with_context(|| format!("there is no network here with the addresses {range}"))?.id)
        }
        (None, None) => cluster::network(client, None).await,
    }
}

async fn place(held: &Held, offer: &Offer) -> Result<Place> {
    let memory = Memory::of(&held.memory)?;
    ensure!(
        memory.size() == offer.memory,
        "the cluster gave the machine {} of memory where it had {}",
        say::size(memory.size()),
        say::size(offer.memory)
    );
    let storage = Storage::here()?;
    let mut disks = Vec::new();
    for name in &offer.disks {
        let volume = held.disks.iter().find(|(disk, _)| disk == name).with_context(|| format!("there is no disk {name}"))?;
        disks.push(Mutex::new(storage.attach(&volume.1, name).await?));
    }
    Ok(Place { memory, disks })
}

/// Takes the connections that carry the machine, in their order.
fn carriers(listener: &TcpListener) -> Result<Vec<(Sends, Reads)>> {
    tokio::task::block_in_place(|| {
        let mut found: Vec<Option<(Sends, Reads)>> = (0..CARRIERS).map(|_| None).collect();
        let since = Instant::now();
        while found.iter().any(Option::is_none) {
            ensure!(since.elapsed() < LOST, "the old server does not send the machine");
            let stream: TcpStream = match listener.accept() {
                Ok((stream, _)) => stream,
                Err(error) if error.kind() == std::io::ErrorKind::WouldBlock => {
                    std::thread::sleep(Duration::from_millis(5));
                    continue;
                }
                Err(error) => return Err(error.into()),
            };
            stream.set_nonblocking(false)?;
            let (sends, mut reads) = both(stream, Duration::from_secs(60))?;
            let Old::Carrier { number } = reads.words()? else { bail!("the old server says something out of turn") };
            *found.get_mut(number).context("there is no such connection")? = Some((sends, reads));
        }
        Ok(found.into_iter().flatten().collect())
    })
}

/// The threads that lay what the carriers bring, and what ends them.
struct Laying {
    threads: Vec<std::thread::JoinHandle<Result<()>>>,
    lines: Vec<TcpStream>,
    ended: Arc<AtomicBool>,
}

impl Laying {
    /// Lays what each connection brings in a thread of its own.
    fn begin(carriers: Vec<(Sends, Reads)>, place: &Arc<Place>) -> Result<Self> {
        let (together, ended) = (Arc::new(Together::new(carriers.len())), Arc::new(AtomicBool::new(false)));
        let lines = carriers.iter().map(|(_, reads)| reads.line()).collect::<Result<_>>()?;
        let threads = carriers
            .into_iter()
            .map(|(mut sends, mut reads)| {
                let (place, together, ended) = (Arc::clone(place), Arc::clone(&together), Arc::clone(&ended));
                std::thread::spawn(move || {
                    let laid = place.lay(&mut sends, &mut reads, &together);
                    if ended.load(Ordering::Acquire) {
                        return Ok(());
                    }
                    // The old server hears of it by its connection's end.
                    together.failed();
                    laid
                })
            })
            .collect();
        Ok(Self { threads, lines, ended })
    }

    /// Ends the threads. When `all` has come, they have nothing left to lay.
    fn end(self, all: bool) -> Result<()> {
        self.ended.store(all, Ordering::Release);
        for line in &self.lines {
            let _ = line.shutdown(Shutdown::Both);
        }
        let ends: Vec<_> = self.threads.into_iter().map(|thread| thread.join().map_err(|_| anyhow!("a thread died"))?).collect();
        ends.into_iter().collect()
    }
}

impl Place {
    /// Lays one connection's frames until it ends.
    fn lay(&self, sends: &mut Sends, reads: &mut Reads, together: &Together) -> Result<()> {
        let mut holds = Vec::new();
        loop {
            let frame = reads.frame(&mut holds)?;
            let disk = || {
                let disk = self.disks.get(usize::from(frame.part)).context("there is no such disk")?;
                disk.lock().map_err(|_| anyhow!("a thread that wrote the disk died"))
            };
            match frame.kind {
                Kind::Memory => self.memory.put(frame.at, &holds)?,
                Kind::MemoryZeros => {
                    let zeros = vec![0; usize::try_from(frame.size)?];
                    self.memory.put(frame.at, &zeros)?;
                }
                Kind::Disk => disk()?.write(frame.at, &holds)?,
                Kind::DiskZeros => disk()?.zero(frame.at, frame.size.into())?,
                Kind::Mark => {
                    // All of the round is laid once all of them are here.
                    together.wait()?;
                    if frame.at <= LARGE {
                        written_out();
                    }
                    sends.mark(frame.at)?;
                }
                _ => bail!("the old server sends something out of turn"),
            }
        }
    }
}

/// Waits for the old server's last word on the machine, and says meanwhile that somebody is here.
async fn last(sends: &mut Sends, reads: &mut Reads, passage: Option<&Passage>) -> Result<(Vec<u8>, Vec<String>)> {
    tokio::task::block_in_place(|| {
        loop {
            match reads.words()? {
                Old::Alive => sends.say(&New::Alive)?,
                // What of them says something first from here must not leave by any other way.
                Old::Fronted(flows) => passage.context("the machine stands behind no front")?.learns(&flows)?,
                Old::Last { proof } => return Ok((reads.whole(Kind::State)?, proof)),
                Old::Stay { .. } => bail!("the old server keeps the machine"),
                _ => bail!("the old server says something out of turn"),
            }
        }
    })
}

/// Where the threads that lay a round wait for each other. None waits for one that has failed.
struct Together {
    of: usize,
    came: Mutex<(u64, usize, bool)>,
    changed: Condvar,
}

impl Together {
    fn new(of: usize) -> Self {
        Self { of, came: Mutex::new((0, 0, false)), changed: Condvar::new() }
    }

    fn wait(&self) -> Result<()> {
        let mut came = self.came.lock().unwrap_or_else(PoisonError::into_inner);
        let turn = came.0;
        came.1 += 1;
        if came.1 == self.of {
            *came = (turn + 1, 0, came.2);
            self.changed.notify_all();
        }
        while came.0 == turn && !came.2 {
            came = self.changed.wait(came).unwrap_or_else(PoisonError::into_inner);
        }
        // A round that all have come to is whole, whatever has failed since.
        ensure!(came.0 != turn, "another part of the machine did not come");
        Ok(())
    }

    fn failed(&self) {
        self.came.lock().unwrap_or_else(PoisonError::into_inner).2 = true;
        self.changed.notify_all();
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::moving::record::sample;

    /// What the new server answers in this state, one word after the other, and how it stands then.
    fn answers(mut record: Record, asked: Vec<Old>) -> (Vec<New>, Record) {
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let there = TcpStream::connect(listener.local_addr().unwrap()).unwrap();
        let (here, _) = listener.accept().unwrap();
        let asks = std::thread::spawn(move || {
            let (mut sends, mut reads) = both(there, Duration::from_secs(5)).unwrap();
            let ask = |old| {
                sends.say(&old).unwrap();
                if matches!(old, Old::Asks { .. }) {
                    sends.whole(Kind::State, b"none").unwrap();
                    sends.flush().unwrap();
                }
                reads.words().unwrap()
            };
            asked.into_iter().map(ask).collect()
        });
        let (sends, reads) = both(here, Duration::from_secs(5)).unwrap();
        let runtime = tokio::runtime::Builder::new_multi_thread().enable_all().build().unwrap();
        // It ends with an error when the other end closes.
        let _ = runtime.block_on(visit(&mut record, &listener, sends, reads));
        (asks.join().unwrap(), record)
    }

    fn offer(who: u64) -> Old {
        Old::Offer(Box::new(Offer {
            version: wire::VERSION,
            who,
            machine: ferry_bill::Machine::default(),
            address: "10.64.7.2".parse().unwrap(),
            range: None,
            card: "eth0".to_owned(),
            disks: Vec::new(),
            memory: 0,
            assets: String::new(),
        }))
    }

    #[test]
    fn who_only_asks_begins_nothing() {
        let folder = tempfile::tempdir().unwrap();
        crate::moving::record::FOLDER.set(Some(folder.path().to_owned()));
        let mut record = sample(39, Step::Waits);
        record.old = false;
        let asks = |version| Old::Asks { version, name: "shop".to_owned(), here: Processor::default() };
        // The state that follows is none, so the answer is no in any case.
        let (said, after) = answers(record, vec![asks(wire::VERSION), asks(1)]);
        assert!(said.iter().all(|word| matches!(word, New::Refuse(_))), "{said:?}");
        assert!(matches!(&said[1], New::Refuse(why) if why == OTHER_VERSION), "{said:?}");
        assert_eq!((after.step, after.who, after.name.as_str()), (Step::Waits, 0, "shop"));
    }

    #[test]
    fn a_machine_that_came_is_not_touched_by_a_second_use_of_its_invitation() {
        for step in [Step::Ready, Step::Go, Step::Runs, Step::Over] {
            let mut record = sample(40 + step as u32, step);
            (record.old, record.who) = (false, 5);
            let (said, after) = answers(record, vec![offer(6), Old::Stay { who: 6 }, Old::Go { who: 6 }, Old::Over { who: 6 }]);
            assert!(matches!(said[0], New::Refuse(_)), "{step:?}: {said:?}");
            assert!(said[1..].iter().all(|word| matches!(word, New::Never(_))), "{step:?}: {said:?}");
            assert_eq!((after.step, after.who, after.told), (step, 5, false));
        }
    }

    #[test]
    fn a_machine_that_runs_here_is_not_given_up_because_the_old_server_took_it_back() {
        for step in [Step::Go, Step::Runs] {
            let mut record = sample(50 + step as u32, step);
            (record.old, record.who) = (false, 5);
            let (said, after) = answers(record, vec![Old::Stay { who: 5 }]);
            assert_eq!((said, after.step), (vec![New::Runs], step));
        }
    }

    #[test]
    fn nobody_waits_for_a_thread_that_failed() {
        let together = Arc::new(Together::new(3));
        let waits: Vec<_> = (0..3)
            .map(|number| {
                let together = Arc::clone(&together);
                std::thread::spawn(move || {
                    together.wait().unwrap();
                    if number == 0 {
                        together.failed();
                        return true;
                    }
                    together.wait().is_err()
                })
            })
            .collect();
        assert!(waits.into_iter().all(|thread| thread.join().unwrap()));
    }
}
