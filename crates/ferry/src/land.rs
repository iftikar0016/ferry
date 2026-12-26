//! Landing: a carried machine goes on in this cluster.
//!
//! The cluster is asked for an empty machine of the same shape, which the worker hands to the dock. Ferry lays the
//! carried memory and disks into it, and the cluster captures it: what the dock answers as the state of its
//! processors is the carried one. That leaves an ordinary virtax point, and the machine that starts from it is an
//! ordinary virtax machine, run by virtax's own monitor.

use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use anyhow::{Context as _, Result, anyhow, bail};
use ferry_bill::{Bill, Link, PAGE, PIECE, Part, PartKind, open_first};
use ferry_dock::arriving::{Arriving, Shown};
use ferry_dock::blocks::{Disk, Storage};
use ferry_dock::memory::{Memory, Over};
use ferry_dock::{Dock, Filled, Held, Runs, assets_file, processor, state};
use ferry_store::Store;
use serde::Serialize;
use virtax::{
    Block, Bytes, Client, Machine, MachineId, Most, NetworkId, Point, Size, WhenItEnds, Worker,
};

use crate::cluster::{self, Traces};
use crate::egress;
use crate::say::{self, Progress};
use crate::unload::{Pace, Target, bring, bring_at};

/// How long a landed machine is given to run.
const STARTING: Duration = Duration::from_secs(120);

/// What to land.
#[derive(clap::Args)]
pub struct Land {
    /// The link
    link: Link,
    /// The machine's name here; the name it had when left out
    #[arg(long = "as", value_name = "NAME")]
    name: Option<String>,
    /// The network it is put on, by name or id; needed only when the cluster has several
    #[arg(long)]
    network: Option<String>,
    /// The address its first card is given, as it had in its old cluster
    #[arg(long, hide = true)]
    address: Option<String>,
    /// Keeps the point it started from, to start more machines from
    #[arg(long)]
    keep_point: bool,
    /// Lets the machine run while its memory still arrives
    #[arg(long)]
    early: bool,
    /// Does not ask when the link does not say what the machine may send to the outside
    #[arg(long)]
    yes: bool,
    /// Says what was done as one line of JSON
    #[arg(long)]
    json: bool,
}

/// Where a carried machine cannot go on, and why. Nothing was changed.
#[derive(Debug)]
pub struct Refused(pub Vec<String>);

impl std::fmt::Display for Refused {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "this machine cannot go on on this worker. It needs what is not here:")?;
        self.0.iter().try_for_each(|lack| write!(f, "\n  - {lack}"))
    }
}

impl std::error::Error for Refused {}

#[derive(Serialize)]
struct Done {
    machine: String,
    name: String,
    point: Option<String>,
    fetched: u64,
    /// Seconds from the start until everything was laid, and until the machine ran.
    laid: f64,
    took: f64,
    /// Seconds from the start until it ran early, and how long it was then held still once.
    early: Option<f64>,
    held: Option<f64>,
}

/// Reads the bill a link leads to.
pub fn bill(link: &Link) -> Result<(Store, Bill)> {
    let store = Store::at(&link.base)?;
    let sealed = store
        .bill(&link.name)?
        .with_context(|| format!("there is no machine called {} at {}", link.name, link.base))?;
    let bill = Bill::open(&link.key, &sealed)?;
    Ok((store, bill))
}

/// The whole of a small part, such as the state.
pub fn whole(store: &Store, link: &Link, bill: &Bill, part: &Part) -> Result<Vec<u8>> {
    let bytes = Mutex::new(vec![0; usize::try_from(part.size)?]);
    let lay = |at: u64, piece: &[u8]| {
        let at = usize::try_from(at)?;
        let mut bytes = bytes.lock().map_err(|_| anyhow!("a thread died"))?;
        bytes[at..at + piece.len()].copy_from_slice(piece);
        Ok(())
    };
    bring(store, &link.key, bill, &[Target { part, lay: &lay }], &|_| {})?;
    bytes.into_inner().map_err(|_| anyhow!("a thread died"))
}

/// Whether the machine can go on on this worker, asked before anything but its state is fetched. Answers the state it goes
/// on with.
pub fn fits(bill: &Bill, state: &[u8]) -> Result<Vec<u8>> {
    let lacks = processor::lacks(&bill.head.processor, &processor::here()?);
    if !lacks.is_empty() {
        return Err(Refused(lacks).into());
    }
    let processor::Tried { refused, empty } = processor::try_on(&state::read(state)?)?;
    if !refused.is_empty() {
        return Err(Refused(refused).into());
    }
    if !empty.is_empty() {
        say::step(&format!("{} registers are left out: they say nothing, and are not known here", empty.len()));
    }
    state::without(state, &empty)
}

pub async fn land(args: Land) -> Result<()> {
    let since = Instant::now();
    let link = args.link.clone();
    let (store, bill, bytes) = tokio::task::spawn_blocking(move || -> Result<_> {
        let (store, bill) = bill(&link)?;
        let part = bill.part(PartKind::State, "").context("the bill names no state")?;
        let state = whole(&store, &link, &bill, part)?;
        let state = fits(&bill, &state)?;
        Ok((store, Arc::new(bill), state))
    })
    .await??;
    say::step("it can go on here");
    let unsaid = egress::unsaid(&bill.head.machine);
    if !unsaid.is_empty() {
        say::may_reach_everything(&bill.head.machine.name, &unsaid, args.yes)?;
    }
    let client = cluster::connect().await?;
    let here = cluster::worker_here(&client).await?;
    let network = cluster::network(&client, args.network.as_deref()).await?;
    let name = args.name.clone().unwrap_or_else(|| bill.head.machine.name.clone());

    let mut traces = Traces::new(&client);
    let landing = Landing {
        client: &client,
        here: &here,
        store: &store,
        link: &args.link,
        bill: &bill,
        network,
        name: &name,
        address: args.address.as_deref(),
        since,
    };
    let landed = tokio::select! {
        landed = landing.land(bytes, args.early, args.keep_point, &mut traces) => landed,
        _ = tokio::signal::ctrl_c() => Err(anyhow!("stopped; the machine is not here")),
    };
    let removed = traces.remove().await.context("not everything ferry made in the cluster is removed");
    let Landed { machine, point, fetched, laid, took, early } = landed?;
    removed?;
    for left in bill.head.machine.run.iter().flat_map(|run| &run.left) {
        eprintln!("stayed behind in its old cluster: {left}. What of it is in the machine's memory came along");
    }
    let done = Done {
        machine: machine.id.to_string(),
        name,
        point: args.keep_point.then(|| point.id.to_string()),
        fetched,
        laid: laid.as_secs_f64(),
        took: took.as_secs_f64(),
        early: early.map(|(began, _)| began.as_secs_f64()),
        held: early.map(|(_, held)| took.saturating_sub(held).as_secs_f64()),
    };
    if args.json {
        println!("{}", serde_json::to_string(&done)?);
    } else {
        eprintln!("{} goes on here after {:.1} s; {} fetched", done.name, done.took, say::size(fetched));
        println!("{}", done.machine);
        if let Some(point) = &done.point {
            println!("{point}");
        }
    }
    Ok(())
}

struct Landed {
    machine: Machine,
    point: Point,
    fetched: u64,
    laid: Duration,
    took: Duration,
    /// When it began to run early, and when it was held still after that.
    early: Option<(Duration, Duration)>,
}

struct Landing<'a> {
    client: &'a Client,
    here: &'a Worker,
    store: &'a Store,
    link: &'a Link,
    bill: &'a Arc<Bill>,
    network: NetworkId,
    name: &'a str,
    address: Option<&'a str>,
    since: Instant,
}

impl Landing<'_> {
    async fn land(
        &self,
        state: Vec<u8>,
        early: bool,
        keep_point: bool,
        traces: &mut Traces,
    ) -> Result<Landed> {
        let mut dock = Dock::open().await?;
        say::step("the dock is open");
        if early {
            dock.goes_early();
        }
        let empty = self.empty(traces).await?;
        let held = dock.expect(empty.id.as_str()).await?;
        say::step("an empty machine is in the dock");
        // It lives until the machine runs in virtax's own hands: then it is ended with everything it needed.
        let (state, assets, fetched, laid, runs) = if early {
            let (state, assets, fetched, began, still, runs) = self.run_early(&dock, &held, &empty.id, state).await?;
            (state, assets, fetched, self.since.elapsed(), Some((began, still, runs)))
        } else {
            let (assets, fetched) = self.fill(&held).await?;
            (state, assets, fetched, self.since.elapsed(), None)
        };
        say::step("filled");
        if early {
            // Virtax remembers what it was asked for meanwhile, and would do it now, in the middle of this.
            let now = self.client.machine(&empty.id).get().await?;
            if now.wanted != virtax::Phase::Running || now.moving.is_some() {
                bail!(
                    "somebody asked virtax to hold, hibernate, stop or move {} while it was still arriving. It is not here, and nothing of it was kept: land it again",
                    now.name
                );
            }
        }
        dock.fill(Filled { state, assets });
        let point = self
            .client
            .machine(&empty.id)
            .capture()
            .name(self.name)
            .label("ferry", "land")
            .await?;
        traces.point(&point.id);
        say::step("captured");
        // The cluster copies a point's disks only once the point is kept in its pool.
        let point = cluster::kept(self.client, &point.id).await?;
        say::step("its point is kept");

        let machine = self.start(&point, traces).await?;
        let machine = cluster::running(self.client, &machine.id, STARTING).await?;
        let took = self.since.elapsed();
        say::step("it runs");
        traces.keep_machine(&machine.id);
        traces.remove_machines().await?;
        dock.emptied().await;
        if keep_point {
            traces.keep_point(&point.id);
        }
        let early = runs.as_ref().map(|(began, still, _)| (*began, *still));
        drop(runs);
        Ok(Landed { machine, point, fetched, laid, took, early })
    }

    /// Lets the machine run in the dock as soon as its disks are here and what it needs first of its memory, while the
    /// rest arrives. Then holds it still and lays what it changed into the worker's own memory, so that all goes on as
    /// if it had never run here. Until then virtax can take nothing of it.
    async fn run_early(
        &self,
        dock: &Dock,
        held: &Held,
        id: &MachineId,
        state: Vec<u8>,
    ) -> Result<(Vec<u8>, Option<(String, PathBuf)>, u64, Duration, Duration, Early)> {
        let carried = self.bill.part(PartKind::Memory, "").context("the bill names no memory")?;
        let arriving = Arriving::new(self.memory(held)?, carried.rows.iter().map(|row| row.at).collect());
        let assets = self.assets()?;
        let first = self.lay_first(&arriving)?;
        say::step("what it needs first is here");
        let disks = self.disks(held, None).await?;
        say::step("its disks are here");

        let name = format!("ferry-{}", std::process::id());
        let shown = Shown::new(&arriving, Path::new(&format!("/run/{name}")))?;
        let over = Over::new(&name, &shown.file(), arriving.memory().size())?;
        let mut early = Early { runs: None, _waits: GivesUp(Arc::clone(&arriving)), over, _shown: shown };

        // It needs pages from its first moment on, so all that fetches is at work before it starts. These are threads of
        // their own: when the landing ends, nobody waits for what a lost line still owes them.
        let (failing, mut failed) = tokio::sync::mpsc::unbounded_channel();
        for _ in 0..WANTERS {
            let (arriving, failing) = (Arc::clone(&arriving), failing.clone());
            let (link, bill) = (self.link.clone(), Arc::clone(self.bill));
            std::thread::spawn(move || {
                let brings = || -> Result<()> {
                    let store = Store::at(&link.base)?;
                    while let Some(piece) = arriving.wanted() {
                        bring_one(&store, &link, &bill, piece, &arriving)?;
                    }
                    Ok(())
                };
                if let Err(error) = brings() {
                    let _ = failing.send(error);
                }
            });
        }
        let (done, mut rest) = tokio::sync::oneshot::channel();
        {
            let (arriving, link, bill) = (Arc::clone(&arriving), self.link.clone(), Arc::clone(self.bill));
            std::thread::spawn(move || {
                let brings = || -> Result<u64> {
                    let store = Store::at(&link.base)?;
                    let part = bill.part(PartKind::Memory, "").context("the bill names no memory")?;
                    let lay = |at: u64, piece: &[u8]| arriving.lay(at, &whole_pages(piece));
                    let turn = || arriving.let_pass();
                    bring_at(Pace::beside(&turn), &store, &link.key, &bill, &[Target { part, lay: &lay }], &|_| {})
                };
                match brings() {
                    Ok(more) => {
                        let _ = done.send(more);
                    }
                    Err(error) => {
                        let _ = failing.send(error);
                        // The channel stays open: that it is lost is said by the error alone.
                        std::mem::forget(done);
                    }
                }
            });
        }
        let lost = "the rest of the machine does not arrive; it is not here, and nothing of it was kept";
        let runs = tokio::select! {
            runs = dock.run_early(held, early.over.name(), state, assets.as_ref()) => runs?,
            Some(error) = failed.recv() => return Err(error.context(lost)),
        };
        let runs = early.runs.insert(runs);
        let began = self.since.elapsed();
        eprintln!("{}-empty runs already, after {:.1} s; the rest arrives", self.name, began.as_secs_f64());
        let more = tokio::select! {
            more = &mut rest => more.context("the thread that fetches died")?,
            Some(error) = failed.recv() => return Err(error.context(lost)),
            () = runs.ended() => bail!("the machine ended while it was still arriving"),
        };
        anyhow::ensure!(arriving.is_whole(), "not all of its memory has arrived");
        say::step("all of it is here");
        // Over a fast line that is before the cluster has heard that the machine runs, and it captures none that does not.
        // Until then the machine runs on.
        cluster::running(self.client, id, STARTING).await?;
        let still = self.since.elapsed();
        let state = runs.hold().await?;
        say::step("held still");
        let changed = tokio::task::block_in_place(|| -> Result<u64> {
            let changed = arriving.memory().copy(early.over.memory(), &early.over.changed()?)?;
            say::step("what it changed is laid");
            // For tests: every page of both is compared, which holds the machine still for longer.
            if std::env::var_os("FERRY_PROVE").is_some() {
                let differed = arriving.memory().become_like(early.over.memory())?;
                anyhow::ensure!(differed == 0, "{differed} pages were not laid as they are");
                say::step("proved: both memories are the same");
            }
            Ok(changed)
        })?;
        say::step(&format!("{changed} pages were changed"));
        Ok((state, assets, first + disks + more, began, still, early))
    }

    /// Asks the cluster for an empty machine of the carried one's shape, on this worker.
    async fn empty(&self, traces: &mut Traces) -> Result<Machine> {
        let carried = &self.bill.head.machine;
        let nets = carried.nets.iter().map(|net| egress::net(net, &self.network)).collect::<Result<_>>()?;
        let asked = Empty { client: self.client, here: self.here, carried, disks: self.name, label: "land", nets };
        asked.ask(&format!("{}-empty", self.name), traces).await
    }

    /// Fetches everything and lays it into the empty machine.
    async fn fill(&self, held: &Held) -> Result<(Option<(String, PathBuf)>, u64)> {
        let memory = self.memory(held)?;
        let assets = self.assets()?;
        let fetched = self.disks(held, Some(&memory)).await?;
        Ok((assets, fetched))
    }

    /// The memory the worker made for the machine.
    fn memory(&self, held: &Held) -> Result<Memory> {
        let memory = Memory::of(&held.memory)?;
        let carried = self.bill.part(PartKind::Memory, "").context("the bill names no memory")?;
        if memory.size() != carried.size {
            bail!(
                "the cluster gave the machine {} of memory where it had {}",
                say::size(memory.size()),
                say::size(carried.size)
            );
        }
        Ok(memory)
    }

    /// Fetches the assets the machine sees, when the worker does not have them.
    fn assets(&self) -> Result<Option<(String, PathBuf)>> {
        let Some(assets) = self.bill.parts.iter().find(|part| part.kind == PartKind::Assets) else {
            return Ok(None);
        };
        let path = assets_file(&assets.name);
        if !path.exists() {
            let bytes = tokio::task::block_in_place(|| whole(self.store, self.link, self.bill, assets))?;
            write_whole(&path, &bytes)?;
        }
        Ok(Some((assets.name.clone(), path)))
    }

    /// Fetches the pages the machine needs first and lays those of its memory.
    fn lay_first(&self, arriving: &Arriving) -> Result<u64> {
        let part = self.bill.parts.iter().position(|part| part.kind == PartKind::Memory);
        let part = u32::try_from(part.context("the bill names no memory")?)?;
        tokio::task::block_in_place(|| {
            let mut fetched = 0;
            for first in &self.bill.head.first {
                let sealed = self.store.read(&first.pack.digest, 0, first.pack.size)?;
                let bytes = open_first(&self.link.key, &first.name, &sealed)?;
                fetched += first.pack.size;
                let count = first.pages as usize;
                let (places, pages) = bytes[4..].split_at(count * 8);
                for (place, page) in places.chunks_exact(8).zip(pages.chunks_exact(PAGE)) {
                    let (of, at) = place.split_at(4);
                    if u32::from_le_bytes(of.try_into()?) == part {
                        arriving.lay(u64::from(u32::from_le_bytes(at.try_into()?)) * PAGE as u64, page)?;
                    }
                }
            }
            Ok(fetched)
        })
    }

    /// Fetches the disks and lays them into the worker's volumes, and `memory` with them when it is given.
    async fn disks(&self, held: &Held, memory: Option<&Memory>) -> Result<u64> {
        let part = |kind, name: &str| {
            self.bill.part(kind, name).with_context(|| format!("the bill names no {kind:?} {name}"))
        };
        let storage = Storage::here()?;
        let mut disks: Vec<(&Part, Mutex<Disk>)> = Vec::new();
        for (name, volume) in &held.disks {
            disks.push((part(PartKind::Disk, name)?, Mutex::new(storage.attach(volume, name).await?)));
        }
        let fetched = tokio::task::block_in_place(|| -> Result<u64> {
            type Lay<'a> = Box<dyn Fn(u64, &[u8]) -> Result<()> + Sync + 'a>;
            let lay_memory = memory.map(|memory| move |at: u64, piece: &[u8]| memory.lay(at, piece));
            let lay_disks: Vec<Lay<'_>> = disks
                .iter()
                .map(|(_, disk)| {
                    Box::new(move |at: u64, piece: &[u8]| {
                        disk.lock().map_err(|_| anyhow!("a thread that wrote the disk died"))?.write(at, piece)
                    }) as Lay<'_>
                })
                .collect();
            let mut targets = Vec::new();
            if let Some(lay) = &lay_memory {
                targets.push(Target { part: part(PartKind::Memory, "")?, lay });
            }
            targets.extend(disks.iter().zip(&lay_disks).map(|((part, _), lay)| Target { part, lay }));
            let of = targets
                .iter()
                .flat_map(|target| &target.part.rows)
                .map(|row| u64::from(row.place.len))
                .sum();
            let progress = Progress::new("fetched", of);
            let brought = bring(self.store, &self.link.key, self.bill, &targets, &|more| progress.add(more));
            progress.end();
            brought
        })?;
        for (_, disk) in disks {
            disk.into_inner().map_err(|_| anyhow!("a thread that wrote the disk died"))?.close().await?;
        }
        Ok(fetched)
    }

    /// Starts the machine from the point, as anyone would.
    async fn start(&self, point: &Point, traces: &mut Traces) -> Result<Machine> {
        let carried = &self.bill.head.machine;
        let mut boot = None;
        let mut blocks = Vec::new();
        for of in &point.disks {
            let copying = self.client.disk(&of.disk).copy().name(self.name).wait();
            let copy = cluster::within(cluster::MAKING, "the cluster does not copy a disk", copying).await?;
            traces.disk(&copy.id);
            match of.name.as_str() {
                "boot" => boot = Some(copy.id),
                name => blocks.push(Block::new(name, copy.id)),
            }
        }
        let boot = boot.context("the point has no disk called boot")?;
        let mut creating = self
            .client
            .machines()
            .create_from_point(&point.id, boot)
            .name(self.name)
            .on(&self.here.name);
        for block in blocks {
            creating = creating.block(block);
        }
        for (number, net) in carried.nets.iter().enumerate() {
            let mut given = egress::net(net, &self.network)?;
            if let Some(address) = self.address.filter(|_| number == 0) {
                given = given.address(address);
            }
            for name in &net.names {
                given = given.found_as(name);
            }
            creating = creating.net(given);
        }
        let machine = creating.await?;
        traces.machine(&machine.id);
        Ok(machine)
    }
}

/// An empty machine of the shape of a carried one.
pub struct Empty<'a> {
    pub client: &'a Client,
    pub here: &'a Worker,
    pub carried: &'a ferry_bill::Machine,
    /// What its disks are called, and the label by which all of it is known for ferry's.
    pub disks: &'a str,
    pub label: &'a str,
    pub nets: Vec<virtax::Net>,
}

impl Empty<'_> {
    /// Asks the cluster for it, under the name `name`, on this worker.
    pub async fn ask(&self, name: &str, traces: &mut Traces) -> Result<Machine> {
        let carried = self.carried;
        let mut boot = None;
        let mut blocks = Vec::new();
        for block in &carried.blocks {
            let making = self
                .client
                .disks()
                .create(Bytes::new(block.size))
                .name(self.disks)
                .label("ferry", self.label)
                .wait();
            let lacks = format!("the cluster finds no room for a disk of {}", say::size(block.size));
            let disk = cluster::within(cluster::MAKING, &lacks, making).await?;
            traces.disk(&disk.id);
            match block.name.as_str() {
                "boot" => boot = Some(disk.id),
                name => {
                    let mut given = Block::new(name, disk.id);
                    given.mount_at.clone_from(&block.mount_at);
                    blocks.push(given);
                }
            }
        }
        let boot = boot.context("the carried machine has no disk called boot")?;
        let mut most = Most::new();
        if carried.most_cpus > 0 {
            most = most.cpus(carried.most_cpus);
        }
        if carried.most_memory > 0 {
            most = most.memory(Bytes::new(carried.most_memory));
        }
        let size = Size::new(carried.cpus, Bytes::new(carried.memory)).most(most);
        macro_rules! shaped {
            ($creating:expr) => {{
                let mut creating =
                    $creating.name(name).label("ferry", self.label).on(&self.here.name);
                for block in blocks {
                    creating = creating.block(block);
                }
                for net in &self.nets {
                    creating = creating.net(net.clone());
                }
                creating.await
            }};
        }
        let machine = match (carried.kind.as_str(), &carried.run) {
            ("oci", Some(run)) => {
                let mut creating = self
                    .client
                    .machines()
                    .create_oci(boot, size)
                    .command(run.command.clone())
                    .args(run.args.clone());
                if let Some(workdir) = &run.workdir {
                    creating = creating.workdir(workdir);
                }
                if let Some(user) = &run.user {
                    creating = creating.user(user);
                }
                if let Some(signal) = &run.stop_signal {
                    creating = creating.stop_signal(signal);
                }
                creating = match run.when_it_ends.as_deref() {
                    Some("restart") => creating.when_it_ends(WhenItEnds::Restart),
                    Some("restart-on-failure") => creating.when_it_ends(WhenItEnds::RestartOnFailure),
                    _ => creating,
                };
                for (name, value) in &run.env {
                    creating = creating.env(name, value.as_str());
                }
                shaped!(creating)
            }
            ("efi", _) => shaped!(self.client.machines().create_efi(boot, size)),
            (kind, _) => bail!("ferry does not know how to make a machine of the kind {kind:?}"),
        }
        .context("the cluster does not make room for the machine")?;
        traces.machine(&machine.id);
        Ok(machine)
    }
}

/// How many pieces a waiting machine is brought at once.
const WANTERS: usize = 4;

/// A machine that runs early and what it stands on, in the order they end: first the machine, then its memory, then the
/// file that comes from. Before the memory can go, whoever waits for a page of it is told that none comes.
struct Early {
    runs: Option<Runs>,
    _waits: GivesUp,
    over: Over,
    _shown: Shown,
}

struct GivesUp(Arc<Arriving>);

impl Drop for GivesUp {
    fn drop(&mut self) {
        self.0.give_up();
    }
}

/// Brings one piece of the memory that the machine waits for.
fn bring_one(store: &Store, link: &Link, bill: &Bill, piece: u32, arriving: &Arriving) -> Result<()> {
    let part = bill.part(PartKind::Memory, "").context("the bill names no memory")?;
    let at = part.rows.binary_search_by_key(&piece, |row| row.at).map_err(|_| anyhow!("no such piece"))?;
    let row = &part.rows[at];
    let pack = &bill.head.packs[row.place.pack as usize].digest;
    let sealed = store.read(pack, u64::from(row.place.from), u64::from(row.place.len))?;
    let plain = link.key.piece(row.name, &sealed).with_context(|| format!("a piece in the pack {pack} is damaged"))?;
    arriving.lay(u64::from(piece) * PIECE as u64, &whole_pages(&plain))
}

/// The same, filled up with zeros to whole pages.
fn whole_pages(piece: &[u8]) -> std::borrow::Cow<'_, [u8]> {
    if piece.len().is_multiple_of(PAGE) {
        return piece.into();
    }
    let mut pages = piece.to_vec();
    pages.resize(piece.len().next_multiple_of(PAGE), 0);
    pages.into()
}

/// Writes a file so that nobody finds half of it.
pub fn write_whole(path: &Path, bytes: &[u8]) -> Result<()> {
    let making = path.with_extension("ferry");
    if let Some(folder) = path.parent() {
        std::fs::create_dir_all(folder)?;
    }
    std::fs::write(&making, bytes)?;
    std::fs::rename(&making, path).with_context(|| format!("cannot write {}", path.display()))
}
