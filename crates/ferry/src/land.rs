//! Landing: a carried machine goes on in this cluster.
//!
//! The cluster is asked for an empty machine of the same shape, which the worker hands to the dock. Ferry lays the
//! carried memory and disks into it, and the cluster captures it: what the dock answers as the state of its
//! processors is the carried one. That leaves an ordinary virtax point, and the machine that starts from it is an
//! ordinary virtax machine, run by virtax's own monitor.

use std::path::Path;
use std::sync::Mutex;
use std::time::{Duration, Instant};

use anyhow::{Context as _, Result, anyhow, bail};
use ferry_bill::{Bill, Link, Part, PartKind};
use ferry_dock::blocks::{Disk, Storage};
use ferry_dock::memory::Memory;
use ferry_dock::{Dock, Filled, Held, assets_file, processor, state};
use ferry_store::Store;
use serde::Serialize;
use virtax::{Block, Bytes, Client, Machine, Most, Net, NetworkId, Point, Size, WhenItEnds, Worker};

use crate::cluster::{self, Traces};
use crate::say::{self, Progress};
use crate::unload::{Target, bring};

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
    /// Keeps the point it started from, to start more machines from
    #[arg(long)]
    keep_point: bool,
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

/// Whether the machine can go on on this worker, asked before anything but its state is fetched.
pub fn fits(bill: &Bill, state: &[u8]) -> Result<()> {
    let lacks = processor::lacks(&bill.head.processor, &processor::here()?);
    if !lacks.is_empty() {
        return Err(Refused(lacks).into());
    }
    let refused = processor::try_on(&state::read(state)?)?;
    match refused.is_empty() {
        true => Ok(()),
        false => Err(Refused(refused).into()),
    }
}

pub async fn land(args: Land) -> Result<()> {
    let since = Instant::now();
    let link = args.link.clone();
    let (store, bill, bytes) = tokio::task::spawn_blocking(move || -> Result<_> {
        let (store, bill) = bill(&link)?;
        let part = bill.part(PartKind::State, "").context("the bill names no state")?;
        let state = whole(&store, &link, &bill, part)?;
        fits(&bill, &state)?;
        Ok((store, bill, state))
    })
    .await??;
    say::step("it can go on here");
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
        since,
    };
    let landed = tokio::select! {
        landed = landing.land(bytes, args.keep_point, &mut traces) => landed,
        _ = tokio::signal::ctrl_c() => Err(anyhow!("stopped; the machine is not here")),
    };
    let removed = traces.remove().await.context("not everything ferry made in the cluster is removed");
    let (machine, point, fetched, laid, took) = landed?;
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

struct Landing<'a> {
    client: &'a Client,
    here: &'a Worker,
    store: &'a Store,
    link: &'a Link,
    bill: &'a Bill,
    network: NetworkId,
    name: &'a str,
    since: Instant,
}

impl Landing<'_> {
    async fn land(
        &self,
        state: Vec<u8>,
        keep_point: bool,
        traces: &mut Traces,
    ) -> Result<(Machine, Point, u64, Duration, Duration)> {
        let mut dock = Dock::open().await?;
        say::step("the dock is open");
        let empty = self.empty(traces).await?;
        let held = dock.expect(empty.id.as_str()).await?;
        say::step("an empty machine is in the dock");
        let (assets, fetched) = self.fill(&held).await?;
        let laid = self.since.elapsed();
        say::step("filled");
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
        Ok((machine, point, fetched, laid, took))
    }

    /// Asks the cluster for an empty machine of the carried one's shape, on this worker.
    async fn empty(&self, traces: &mut Traces) -> Result<Machine> {
        let carried = &self.bill.head.machine;
        let mut boot = None;
        let mut blocks = Vec::new();
        for block in &carried.blocks {
            let making = self
                .client
                .disks()
                .create(Bytes::new(block.size))
                .name(self.name)
                .label("ferry", "land")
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
                    $creating.name(format!("{}-empty", self.name)).label("ferry", "land").on(&self.here.name);
                for block in blocks {
                    creating = creating.block(block);
                }
                for net in &carried.nets {
                    creating = creating.net(Net::new(&net.name, &self.network));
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

    /// Fetches everything and lays it into the empty machine.
    async fn fill(&self, held: &Held) -> Result<(Option<(String, std::path::PathBuf)>, u64)> {
        let memory = Memory::of(&held.memory)?;
        let part = |kind, name: &str| {
            self.bill.part(kind, name).with_context(|| format!("the bill names no {kind:?} {name}"))
        };
        let carried = part(PartKind::Memory, "")?;
        if memory.size() != carried.size {
            bail!(
                "the cluster gave the machine {} of memory where it had {}",
                say::size(memory.size()),
                say::size(carried.size)
            );
        }
        let storage = Storage::here()?;
        let mut disks: Vec<(&Part, Mutex<Disk>)> = Vec::new();
        for (name, volume) in &held.disks {
            disks.push((part(PartKind::Disk, name)?, Mutex::new(storage.attach(volume, name).await?)));
        }
        let assets = self.bill.parts.iter().find(|part| part.kind == PartKind::Assets);

        let fetched = tokio::task::block_in_place(|| -> Result<u64> {
            let mut fetched = 0;
            if let Some(assets) = assets {
                let path = assets_file(&assets.name);
                if !path.exists() {
                    write_whole(&path, &whole(self.store, self.link, self.bill, assets)?)?;
                    fetched += assets.rows.iter().map(|row| u64::from(row.place.len)).sum::<u64>();
                }
            }
            let lay_memory = |at: u64, piece: &[u8]| memory.lay(at, piece);
            type Lay<'a> = Box<dyn Fn(u64, &[u8]) -> Result<()> + Sync + 'a>;
            let lay_disks: Vec<Lay<'_>> = disks
                .iter()
                .map(|(_, disk)| {
                    Box::new(move |at: u64, piece: &[u8]| {
                        disk.lock().map_err(|_| anyhow!("a thread that wrote the disk died"))?.write(at, piece)
                    }) as Lay<'_>
                })
                .collect();
            let mut targets = vec![Target { part: carried, lay: &lay_memory }];
            targets.extend(disks.iter().zip(&lay_disks).map(|((part, _), lay)| Target { part, lay }));
            let of = targets
                .iter()
                .flat_map(|target| &target.part.rows)
                .map(|row| u64::from(row.place.len))
                .sum();
            let progress = Progress::new("fetched", of);
            let brought = bring(self.store, &self.link.key, self.bill, &targets, &|more| progress.add(more));
            progress.end();
            Ok(fetched + brought?)
        })?;
        for (_, disk) in disks {
            disk.into_inner().map_err(|_| anyhow!("a thread that wrote the disk died"))?.close().await?;
        }
        Ok((assets.map(|assets| (assets.name.clone(), assets_file(&assets.name))), fetched))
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
        for net in &carried.nets {
            let mut given = Net::new(&net.name, &self.network);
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

/// Writes a file so that nobody finds half of it.
fn write_whole(path: &Path, bytes: &[u8]) -> Result<()> {
    let making = path.with_extension("ferry");
    if let Some(folder) = path.parent() {
        std::fs::create_dir_all(folder)?;
    }
    std::fs::write(&making, bytes)?;
    std::fs::rename(&making, path).with_context(|| format!("cannot write {}", path.display()))
}
