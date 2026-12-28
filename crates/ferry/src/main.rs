//! ferry: a running virtax machine becomes a link.

mod cluster;
mod egress;
mod fronting;
mod land;
mod links;
mod load;
mod moving;
mod page;
mod push;
mod ready;
mod root;
mod save;
mod say;
mod serve;
mod uninstall;
mod unload;
mod visiting;

use std::process::ExitCode;

use anyhow::{Context as _, Result};
use clap::{Parser, Subcommand};
use ferry_bill::{Link, PartKind};

/// A running virtax machine becomes a link. In another virtax cluster it goes on at full speed, and in a browser
/// anyone can step inside it.
#[derive(Parser)]
#[command(version, max_term_width = 100)]
struct Ferry {
    #[command(subcommand)]
    does: Does,
}

#[derive(Subcommand)]
enum Does {
    /// Makes a machine ready to travel: restarts it with a processor that nearly every server has
    Ready(ready::Ready),
    /// Makes a link of a running machine, which runs on
    Push(push::Push),
    /// Lets the machine of a link go on in this cluster
    Land(land::Land),
    /// Moves a machine to another cluster: it keeps its address, and what is open to it goes on
    Move(moving::Move),
    /// Waits for a machine that is moved here from another cluster
    Receive(moving::Receive),
    /// Says which machines move from here and to here, and ends the forwarding of one that has moved
    Moves(moving::Moves),
    /// Makes this server a front: clients connect to it, and it sends them to whatever server a machine is on
    Front(fronting::Front),
    /// Puts a machine behind a front, so that its old server can be switched off after a move while its clients stay connected
    Behind(fronting::Behind),
    /// Says which machines stand behind a front, and takes one away from there
    Fronts(fronting::Fronts),
    /// Lets a machine itself go into a browser tab for a while: it keeps its address, and what is open to it goes on
    Visit(visiting::Goes),
    /// Says which machines are on a visit, and calls one home
    Visits(visiting::Visits),
    /// Says what a link holds
    Look {
        /// The link
        link: Link,
        /// Everything the bill says, as JSON
        #[arg(long)]
        json: bool,
    },
    /// Says whether the machine of a link can go on on this worker, and changes nothing
    Fits {
        /// The link
        link: Link,
    },
    /// Writes the machine of a link into a folder, as whole files
    Save(save::Save),
    /// Says what this worker's processors can show a machine, as JSON
    Processor,
    /// Serves a folder of machines to browsers and other clusters
    Serve(serve::Serve),
    /// Removes ferry from this server
    Uninstall(uninstall::Uninstall),
}

impl Does {
    /// Whether it reaches into the worker, or into what only root may change.
    fn needs_root(&self) -> bool {
        matches!(
            self,
            Self::Ready(_)
                | Self::Push(_)
                | Self::Land(_)
                | Self::Move(_)
                | Self::Receive(_)
                | Self::Moves(_)
                | Self::Front(_)
                | Self::Behind(_)
                | Self::Fronts(_)
                | Self::Visit(_)
                | Self::Visits(_)
                | Self::Fits { .. }
                | Self::Processor
                | Self::Uninstall(_)
        )
    }
}

/// The exit code of a clear refusal, apart from a failure.
const REFUSED: u8 = 3;

fn main() -> ExitCode {
    if std::env::args_os().nth(1).is_some_and(|first| first == ferry_dock::POST) {
        ferry_dock::post();
    }
    if std::env::args_os().nth(1).is_some_and(|first| first == ferry_dock::GUARD) {
        if let Some(pid) = std::env::args().nth(2).and_then(|pid| pid.parse().ok()) {
            ferry_dock::guard(pid);
        }
        return ExitCode::FAILURE;
    }
    let first = std::env::args_os().nth(1);
    if first.as_ref().is_some_and(|first| first == moving::SERVICE || first == visiting::SERVICE) {
        let does = if first.is_some_and(|first| first == moving::SERVICE) { moving::service } else { visiting::service };
        let number = std::env::args().nth(2).and_then(|number| number.parse().ok());
        return match number.map(does) {
            Some(Ok(())) => ExitCode::SUCCESS,
            Some(Err(error)) => {
                eprintln!("ferry: {error:#}");
                ExitCode::FAILURE
            }
            None => ExitCode::FAILURE,
        };
    }
    if let Some(which) = first.as_ref().and_then(|first| first.to_str()).filter(|first| [fronting::STANDS, fronting::KEEPS, fronting::SILENT].contains(first)) {
        let number = std::env::args().nth(2).and_then(|number| number.parse().ok());
        return match number.map(|number| fronting::service(which, number)) {
            Some(Ok(())) => ExitCode::SUCCESS,
            Some(Err(error)) => {
                eprintln!("ferry: {error:#}");
                ExitCode::FAILURE
            }
            None => ExitCode::FAILURE,
        };
    }
    let ferry = Ferry::parse();
    if ferry.does.needs_root() && !root::is() {
        let error = root::become_it();
        eprintln!("ferry: this needs root, and sudo does not start: {error}");
        return ExitCode::FAILURE;
    }
    match run(ferry) {
        Ok(()) => ExitCode::SUCCESS,
        Err(error) => {
            eprintln!("ferry: {error:#}");
            match error.downcast_ref::<land::Refused>() {
                Some(_) => ExitCode::from(REFUSED),
                None => ExitCode::FAILURE,
            }
        }
    }
}

fn run(ferry: Ferry) -> Result<()> {
    let runtime = tokio::runtime::Builder::new_multi_thread().enable_all().build()?;
    match ferry.does {
        Does::Ready(args) => runtime.block_on(ready::ready(args)),
        Does::Push(args) => runtime.block_on(push::push(args)),
        Does::Land(args) => runtime.block_on(land::land(args)),
        Does::Move(args) => runtime.block_on(moving::move_(args)),
        Does::Receive(args) => runtime.block_on(moving::receive(args)),
        Does::Moves(args) => runtime.block_on(moving::moves(args)),
        Does::Front(args) => fronting::front(args),
        Does::Behind(args) => runtime.block_on(fronting::behind(args)),
        Does::Fronts(args) => fronting::fronts(args),
        Does::Visit(args) => runtime.block_on(visiting::visit(args)),
        Does::Visits(args) => runtime.block_on(visiting::visits(args)),
        Does::Look { link, json } => look(&link, json),
        Does::Fits { link } => {
            let (store, bill) = land::bill(&link)?;
            let part = bill.part(PartKind::State, "").context("the bill names no state")?;
            land::fits(&bill, &land::whole(&store, &link, &bill, part)?)?;
            println!("{} can go on here", bill.head.machine.name);
            Ok(())
        }
        Does::Processor => {
            println!("{}", serde_json::to_string(&ferry_dock::processor::here()?)?);
            Ok(())
        }
        Does::Save(args) => save::save(args),
        Does::Serve(args) => serve::serve(args),
        Does::Uninstall(args) => uninstall::uninstall(args),
    }
}

fn look(link: &Link, json: bool) -> Result<()> {
    let (_, bill) = land::bill(link)?;
    if json {
        println!("{}", serde_json::to_string_pretty(&bill.head)?);
        return Ok(());
    }
    let (head, machine) = (&bill.head, &bill.head.machine);
    println!("{} ({}), push {}", machine.name, machine.kind, head.push);
    println!("  {} processors, {} of memory, virtax {}", machine.cpus, say::size(machine.memory), head.virtax);
    println!("  ran on {}", head.processor.model);
    for part in &bill.parts {
        let held = part.rows.len() as u64 * ferry_bill::PIECE as u64;
        let kind = match part.kind {
            PartKind::Memory => "memory".to_owned(),
            PartKind::Disk => format!("disk {}", part.name),
            PartKind::State => "processors and devices".to_owned(),
            PartKind::Assets => "virtax's own files".to_owned(),
        };
        println!("  {kind}: {} of {}", say::size(held.min(part.size)), say::size(part.size));
    }
    let packs: u64 = head.packs.iter().map(|pack| pack.size).sum();
    println!("  {} in {} packs", say::size(packs), head.packs.len());
    if let Some(first) = head.first.first() {
        println!("  {} of it to go on in a page", say::size(first.pack.size));
    }
    for left in machine.run.iter().flat_map(|run| &run.left) {
        println!("  without {left}");
    }
    Ok(())
}
