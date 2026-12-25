//! Making ready: a machine is started once more, with a processor that nearly every server has.
//!
//! A machine is shown all its server's processor can do when it starts, and from then on it can go on only where all
//! of that is. Hosts differ more than one thinks: two of the same maker and year, in two clouds, hide different things.

use std::time::Duration;

use anyhow::{Context as _, Result, bail};
use ferry_dock::Dock;
use virtax::Phase;

use crate::cluster;
use crate::say;

/// What to make ready.
#[derive(clap::Args)]
pub struct Ready {
    /// The machine, by its name or id
    machine: String,
    /// How long it is given to shut down by itself, in seconds
    #[arg(long, default_value_t = 30)]
    grace: u64,
}

pub async fn ready(args: Ready) -> Result<()> {
    let client = cluster::connect().await?;
    let machine = cluster::machine(&client, &args.machine).await?;
    let here = cluster::worker_here(&client).await?;
    if let Some(on) = &machine.on
        && *on != here.name
    {
        bail!("{} runs on the worker {on}: run ferry there", machine.name);
    }
    if machine.phase == Phase::Hibernated {
        bail!("{} is hibernated, and would go on with the processor it had: wake and stop it first", machine.name);
    }
    let handle = client.machine(&machine.id);
    if machine.phase != Phase::Stopped {
        eprintln!("{} restarts now", machine.name);
        handle.stop().grace(Duration::from_secs(args.grace)).wait().await?;
        say::step("it is stopped");
    }
    let mut dock = Dock::open().await?;
    dock.make_ready().await?;
    say::step("its monitor waits");
    handle.start().await?;
    dock.expect(machine.id.as_str()).await?;
    let runs = cluster::running(&client, &machine.id, Duration::from_secs(120)).await;
    say::step("it runs");
    dock.hand_over().context("the machine runs, but its worker does not reach it")?;
    drop(dock);
    let runs = runs?;
    eprintln!("{} runs again, and can go on almost anywhere from here", runs.name);
    println!("{}", runs.id);
    Ok(())
}
