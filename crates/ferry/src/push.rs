//! Pushing: a running machine is captured, read whole while it runs on, and becomes a link.

use std::collections::BTreeMap;
use std::path::PathBuf;
use std::sync::{Arc, Mutex, PoisonError};
use std::time::{Duration, Instant, UNIX_EPOCH};

use anyhow::{Context as _, Result, bail};
use ferry_bill::{
    Bill, Block, First, Head, Key, Link, Machine as Carried, Net as CarriedNet, PAGE, PackRef, PageAt, PartKind, Run,
};
use ferry_dock::blocks::{Disk, Storage};
use ferry_dock::learn::{Learned, Reads, Source, learn};
use ferry_dock::memory::Memory;
use ferry_dock::{Dock, Held, assets_file, processor, state};
use ferry_store::Store;
use serde::Serialize;
use virtax::{Client, EnvValue, Machine, Net, Phase, Point, WhenItEnds, Worker};

use crate::cluster::{self, Traces};
use crate::load::{Loaded, Loader};
use crate::{egress, links, page, say};

/// What to push, and where to.
#[derive(clap::Args)]
pub struct Push {
    /// The machine, by its name or id
    machine: String,
    /// Where to put it: a folder, or a repository of a container registry with a tag, as oci://ghcr.io/me/shop:tuesday
    to: String,
    /// The machine's name in the link; its own name when left out
    #[arg(long = "as", value_name = "NAME")]
    name: Option<String>,
    /// What visitors will ask its web servers for after the first page, such as 8080/state: a page then has it sooner
    #[arg(long = "visit", value_name = "PORT/PATH", value_parser = visit)]
    visits: Vec<(u16, String)>,
    /// Does not ask before making the link
    #[arg(long)]
    yes: bool,
    /// Says what was done as one line of JSON
    #[arg(long)]
    json: bool,
}

fn visit(said: &str) -> Result<(u16, String), String> {
    let (port, path) = said.split_once('/').ok_or("a port and a path, as 8080/state")?;
    if path.contains(|one: char| one.is_whitespace() || one.is_control()) {
        return Err("a path has no spaces".to_owned());
    }
    Ok((port.parse().map_err(|_| format!("{port} is no port"))?, format!("/{path}")))
}

#[derive(Serialize)]
struct Done {
    link: String,
    push: u32,
    /// Seconds from the capture to the link.
    took: f64,
    #[serde(flatten)]
    loaded: Loaded,
}

pub async fn push(args: Push) -> Result<()> {
    let client = cluster::connect().await?;
    let machine = cluster::machine(&client, &args.machine).await?;
    let here = cluster::worker_here(&client).await?;
    cluster::is_here(&machine, &here.name)?;
    if !matches!(machine.phase, Phase::Running | Phase::Paused) {
        bail!("{} does not run yet", machine.name);
    }
    let name = args.name.unwrap_or_else(|| links::name_of(&machine.name, machine.id.as_str()));
    let store = Arc::new(Store::at(&links::place(&args.to))?);
    // The same place and name keep the same key, so that a link stays good and the next push finds its pieces.
    let kept = links::kept(&args.to, &name)?;
    let link = Link::new(&args.to, &name, kept.unwrap_or_else(Key::fresh))?;
    let before = match store.bill(&link.name)? {
        None => None,
        Some(sealed) => Some(Bill::open(&link.key, &sealed).with_context(|| {
            format!("{} holds another machine called {name} already; push with --as and another name", args.to)
        })?),
    };
    say::may_push(&machine.name, args.yes)?;
    links::keep(&args.to, &link)?;

    let since = Instant::now();
    let mut traces = Traces::new(&client);
    let pushed = tokio::select! {
        pushed = carry(&client, &machine, &here, &store, &link, before, &args.visits, &mut traces) => pushed,
        _ = tokio::signal::ctrl_c() => Err(anyhow::anyhow!("stopped; the link leads to nothing new")),
    };
    let removed = traces.remove().await.context("not everything ferry made in the cluster is removed");
    let (push, loaded) = pushed?;
    removed?;
    let took = since.elapsed().as_secs_f64();
    if args.json {
        println!("{}", serde_json::to_string(&Done { link: link.to_string(), push, took, loaded })?);
    } else {
        eprintln!(
            "{} holds {}; {} were new, {} sent, {took:.1} s",
            machine.name,
            say::size(loaded.held),
            say::size(loaded.new),
            say::size(loaded.sent)
        );
        if loaded.first > 0 {
            eprintln!("A page needs {} of it to go on", say::size(loaded.first));
        }
        println!("{link}");
    }
    Ok(())
}

/// Captures `machine`, has the worker hand a copy of it to the dock, and loads that. The machine itself runs on.
async fn carry(
    client: &Client,
    machine: &Machine,
    here: &Worker,
    store: &Arc<Store>,
    link: &Link,
    before: Option<Bill>,
    visits: &[(u16, String)],
    traces: &mut Traces,
) -> Result<(u32, Loaded)> {
    let mut dock = Dock::open().await?;
    say::step("the dock is open");
    let point = client.machine(&machine.id).capture().name("ferry").label("ferry", "push").await?;
    traces.point(&point.id);
    say::step("captured");
    // The cluster copies a point's disks only once the point is kept in its pool.
    let point = cluster::kept(client, &point.id).await?;
    say::step("its point is kept");
    let mut blocks = Vec::new();
    let mut boot = None;
    for of in &point.disks {
        let copying = client.disk(&of.disk).copy().name("ferry").label("ferry", "push").wait();
        let copy = cluster::within(cluster::MAKING, "the cluster does not copy a disk", copying).await?;
        traces.disk(&copy.id);
        match of.name.as_str() {
            "boot" => boot = Some(copy.id),
            name => blocks.push(virtax::Block::new(name, copy.id)),
        }
    }
    let boot = boot.context("the machine has no disk called boot")?;
    say::step("its disks are copied");
    let mut copy = client
        .machines()
        .create_from_point(&point.id, boot)
        .name("ferry")
        .label("ferry", "push")
        .on(&here.name);
    for block in blocks {
        copy = copy.block(block);
    }
    for net in machine.shape.nets() {
        copy = copy.net(Net::new(&net.name, &net.network));
    }
    let copy = copy.await.context("the cluster does not make a copy of the machine to read")?;
    traces.machine(&copy.id);
    let held = dock.expect(copy.id.as_str()).await?;
    say::step("the copy is in the dock");

    let mut bill = Bill { head: head(machine, here, &point, before.as_ref())?, parts: Vec::new() };
    let mut loader = Loader::new(Arc::clone(store), link.key.clone(), before.as_ref());
    let loaded = read(&held, visits, &mut bill, &mut loader).await;
    say::step("read whole");
    // The copy goes first: while it is there, its disks and its memory are the dock's.
    traces.remove_machines().await?;
    dock.emptied().await;
    drop(dock);
    say::step("the copy is gone");
    loaded?;

    let (store, link) = (Arc::clone(store), link.clone());
    tokio::task::spawn_blocking(move || {
        let (packs, loaded) = loader.finish(&mut bill.parts)?;
        bill.head.packs = packs;
        let first = bill.head.first.iter().map(|first| &first.pack);
        let files: Vec<PackRef> = bill.head.packs.iter().chain(first).cloned().collect();
        page::lay(&store)?;
        store.keep_bill(&link.name, &bill.seal(&link.key), &files)?;
        say::step("sent");
        Ok((bill.head.push, loaded))
    })
    .await?
}

/// How long a copy of the machine may run to show what it needs first, and how many pages of that are kept.
const LEARNS: Duration = Duration::from_secs(40);
/// How fast the clocks of the copies go.
const PACES: [f64; 3] = [1.0, 2.0, 4.0];
const MOST_FIRST: usize = 12_000;

/// Reads every part of the held machine into the bill.
async fn read(held: &Held, visits: &[(u16, String)], bill: &mut Bill, loader: &mut Loader) -> Result<()> {
    let bytes = held.state.as_deref().context("virtax handed the machine over without its state")?;
    let state = state::read(bytes)?;
    bill.head.processor = processor::of(&state)?;
    let assets = match state.assets.as_str() {
        "" => Vec::new(),
        name => {
            let path = assets_file(name);
            std::fs::read(&path).with_context(|| format!("cannot read {}", path.display()))?
        }
    };
    let assets = Arc::new(assets);
    let memory = Arc::new(Memory::of(&held.memory)?);
    let storage = Storage::here()?;
    let mut disks = Vec::new();
    for (name, volume) in &held.disks {
        let disk = storage.attach(volume, name).await?;
        disks.push((name.clone(), disk.size(), Arc::new(Mutex::new(disk))));
    }

    // Copies run while the machine is read. Pages know one processor alone so far.
    let mut learning = Vec::new();
    if let Some(program) = learner().filter(|_| bill.head.machine.cpus == 1) {
        for pace in PACES {
            let mut sources = vec![
                Source { name: String::new(), size: memory.size(), reads: from_memory(&memory) },
                Source { name: String::new(), size: assets.len() as u64, reads: from_bytes(&assets) },
            ];
            sources.extend(disks.iter().map(|(name, size, disk)| Source {
                name: name.clone(),
                size: *size,
                reads: from_disk(disk),
            }));
            let (program, state, visits) = (program.clone(), bytes.to_vec(), visits.to_vec());
            learning
                .push(tokio::spawn(async move { learn(&program, &state, sources, pace, visits, LEARNS).await }));
        }
    }

    // Which part of the bill each source of the learner is.
    let mut numbers = vec![u32::MAX; 2];
    let part = loader.part(PartKind::State, "", bytes.len() as u64, from_bytes(&Arc::new(bytes.to_vec())))?;
    bill.parts.push(part);
    if !assets.is_empty() {
        numbers[1] = u32::try_from(bill.parts.len())?;
        bill.parts.push(loader.part(PartKind::Assets, &state.assets, assets.len() as u64, from_bytes(&assets))?);
    }
    numbers[0] = u32::try_from(bill.parts.len())?;
    let part = tokio::task::block_in_place(|| {
        loader.part(PartKind::Memory, "", memory.size(), from_memory(&memory))
    })?;
    bill.parts.push(part);
    say::step("its memory is read");
    for (name, size, disk) in &disks {
        numbers.push(u32::try_from(bill.parts.len())?);
        let part = tokio::task::block_in_place(|| loader.part(PartKind::Disk, name, *size, from_disk(disk)))
            .with_context(|| format!("the disk {name} is not read"))?;
        bill.parts.push(part);
        if let Some(block) = bill.head.machine.blocks.iter_mut().find(|block| block.name == *name) {
            block.size = *size;
        }
    }
    say::step("its disks are read");

    let (mut learned, mut failed) = (Vec::new(), None);
    for learning in learning {
        match learning.await? {
            Ok(one) => {
                if let Some(trouble) = &one.trouble {
                    say::step(&format!("a copy was not tried to the end: {trouble}"));
                }
                for how in &one.asked {
                    say::step(&format!("in a copy, {how}"));
                }
                say::step(&format!("a copy touched {} pages, {} until its shell was open", one.pages.len(), one.opened));
                learned.push(one);
            }
            Err(error) => failed = Some(error),
        }
    }
    if !learned.is_empty() {
        bill.head.first = first(loader, bytes, &learned, &numbers)?;
        say::step("what it needs first is learned");
    } else if let Some(error) = failed {
        // Without it the link works as well, and only starts more slowly in a page.
        eprintln!("What {} needs first is not learned: {error:#}", bill.head.machine.name);
    }
    for (_, _, disk) in disks {
        if let Some(disk) = Arc::into_inner(disk) {
            disk.into_inner().unwrap_or_else(PoisonError::into_inner).close().await?;
        }
    }
    Ok(())
}

/// The program that learns, where it is installed.
fn learner() -> Option<PathBuf> {
    page::parts().map(|parts| parts.join("ferry-learn")).filter(|path| path.exists())
}

fn from_bytes(of: &Arc<Vec<u8>>) -> Reads {
    let of = Arc::clone(of);
    Box::new(move |at, into| {
        let at = usize::try_from(at)?;
        into.copy_from_slice(of.get(at..at + into.len()).context("there is no more of it")?);
        Ok(())
    })
}

fn from_memory(memory: &Arc<Memory>) -> Reads {
    let memory = Arc::clone(memory);
    Box::new(move |at, into| memory.read(at, into))
}

fn from_disk(disk: &Arc<Mutex<Disk>>) -> Reads {
    let disk = Arc::clone(disk);
    Box::new(move |at, into| disk.lock().unwrap_or_else(PoisonError::into_inner).read(at, into))
}

/// Has the state and the pages that any copy touched sent in files of their own: what it takes until a shell is open,
/// and what was touched after that. Each is in order, so that it presses well.
fn first(loader: &mut Loader, state: &[u8], learned: &[Learned], numbers: &[u32]) -> Result<Vec<First>> {
    let (mut opened, mut looked): (BTreeMap<PageAt, &[u8]>, BTreeMap<PageAt, &[u8]>) = Default::default();
    opened.extend(state.chunks(PAGE).zip(0..).map(|(holds, at)| (PageAt { part: 0, at }, holds)));
    for one in learned {
        let named = |page: &(u32, u32)| {
            Some((PageAt { part: *numbers.get(page.0 as usize)?, at: page.1 }, one.holds(*page)?))
        };
        let (before, after) = one.pages.split_at(one.opened.min(one.pages.len()));
        opened.extend(before.iter().filter_map(named).take(MOST_FIRST));
        looked.extend(after.iter().filter_map(named).take(MOST_FIRST));
    }
    looked.retain(|page, _| !opened.contains_key(page));
    [opened, looked]
        .into_iter()
        .filter(|pages| !pages.is_empty())
        .map(|pages| loader.first(&pages.into_iter().collect::<Vec<_>>()))
        .collect()
}

/// What the bill says of the machine before a single piece is read.
pub fn head(machine: &Machine, here: &Worker, point: &Point, before: Option<&Bill>) -> Result<Head> {
    let shape = &point.shape;
    let taken = point.made.and_then(|made| made.duration_since(UNIX_EPOCH).ok()).unwrap_or_default();
    let most = shape.most.clone().unwrap_or_default();
    Ok(Head {
        ferry: env!("CARGO_PKG_VERSION").to_owned(),
        virtax: here.build.clone().unwrap_or_default(),
        taken: u64::try_from(taken.as_millis())?,
        push: before.map_or(0, |before| before.head.push) + 1,
        machine: Carried {
            name: machine.name.clone(),
            kind: shape.kind.to_string(),
            cpus: shape.cpus,
            memory: shape.memory.get(),
            most_cpus: most.cpus.unwrap_or(0),
            most_memory: most.memory.map_or(0, virtax::Bytes::get),
            blocks: shape
                .blocks()
                .map(|block| Block { name: block.name.clone(), size: 0, mount_at: block.mount_at.clone() })
                .collect(),
            nets: shape
                .nets()
                .map(|net| {
                    Ok(CarriedNet {
                        name: net.name.clone(),
                        names: net.names.clone(),
                        egress: Some(egress::carried(&net.egress)?),
                    })
                })
                .collect::<Result<_>>()?,
            run: point.inside.as_ref().map(run),
        },
        ..Head::default()
    })
}

/// What the machine runs when it boots. What belongs to the cluster and not to the machine stays behind, named.
fn run(inside: &virtax::Inside) -> Run {
    let environment = &inside.environment;
    let mut left: Vec<String> = Vec::new();
    let mut env = Vec::new();
    for (name, value) in &environment.env {
        match value {
            EnvValue::Text(text) => env.push((name.clone(), text.clone())),
            EnvValue::Secret(secret) => left.push(format!("the variable {name}, a secret kept in {secret}")),
        }
    }
    left.extend(environment.env_from.iter().map(|store| format!("the variables from the secret store {store}")));
    left.extend(environment.files.iter().map(|file| format!("the file {}, a secret", file.path)));
    left.extend(inside.services.iter().map(|uses| format!("the guest service {}", uses.service)));
    Run {
        command: inside.run.command.clone(),
        args: inside.run.args.clone(),
        workdir: inside.run.workdir.clone(),
        user: inside.run.user.clone(),
        when_it_ends: inside.run.when_it_ends.as_ref().map(|when| {
            match when {
                WhenItEnds::Restart => "restart",
                WhenItEnds::RestartOnFailure => "restart-on-failure",
                _ => "stop",
            }
            .to_owned()
        }),
        stop_signal: inside.run.stop_signal.clone(),
        env,
        left,
    }
}
