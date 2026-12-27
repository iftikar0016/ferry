//! Experiments with a real virtax for the way home of a visit. Not part of ferry.
//!
//!   lab home MACHINE        paused, saved, stopped, started into the dock, filled as it was, handed to virtax and let go on
//!   lab dies MACHINE WHEN   the same, and killed at `held`, `paused` or `filled`
//!   lab copy MACHINE        a copy of its disk that no machine has: can it be read, and is it the same
use std::time::{Duration, Instant};

use anyhow::{Context as _, Result};
use ferry_dock::blocks::Storage;
use ferry_dock::memory::Memory;
use ferry_dock::{Dock, Original, assets_file, state};

fn die() -> ! {
    eprintln!("killed here");
    // SAFETY: a signal to this process itself.
    unsafe { libc::kill(libc::getpid(), libc::SIGKILL) };
    unreachable!()
}

#[tokio::main]
async fn main() -> Result<()> {
    if std::env::args().nth(1).as_deref() == Some(ferry_dock::POST) { ferry_dock::post() }
    if std::env::args().nth(1).as_deref() == Some(ferry_dock::GUARD) { ferry_dock::guard(std::env::args().nth(2).unwrap_or_default().parse()?) }
    let words: Vec<String> = std::env::args().skip(1).collect();
    let (what, id, when) = (words[0].as_str(), words[1].as_str(), words.get(2).map_or("", String::as_str));
    let client = virtax::Client::from_env().await?;
    let began = Instant::now();
    let step = |what: &str| eprintln!("{:7.3} s  {what}", began.elapsed().as_secs_f64());
    let original = Original::of(id).await?;
    eprintln!("disks {:?}", original.disks);
    let machine = client.machine(id);
    machine.pause().wait().await?;
    step("paused");
    let saved = original.save().await?;
    step("saved");
    if what == "copy" {
        for (name, volume) in &original.disks {
            let copy = client.disk(volume.as_str()).copy().name("lab").wait().await?;
            step(&format!("copied {name} to {}", copy.id));
            let mut disk = Storage::here()?.attach(copy.id.as_str(), name).await?;
            step(&format!("attached, {} bytes", disk.size()));
            let mut some = vec![0; 4 << 20];
            disk.read(0, &mut some)?;
            step(&format!("read, {} bytes of them are not 0", some.iter().filter(|byte| **byte != 0).count()));
            disk.write(1 << 20, &some[..4096])?;
            disk.close().await?;
            step("written and closed");
            client.disk(copy.id.as_str()).remove().await?;
        }
        machine.resume().wait().await?;
        return Ok(());
    }
    let memory = Memory::of(&format!("virtax-{id}"))?;
    let mut holds = vec![0; memory.size() as usize];
    memory.read(0, &mut holds)?;
    step("its memory is read");
    let mut dock = Dock::open().await?;
    step("the dock is open");
    machine.stop().force().wait().await?;
    step("stopped");
    let held_since = Instant::now();
    machine.start().await?;
    step("asked to start");
    let held = dock.expect(id).await?;
    step("held");
    if when == "held" { die() }
    while machine.get().await?.phase != virtax::Phase::Running { tokio::time::sleep(Duration::from_millis(5)).await; }
    step("virtax says it runs");
    machine.pause().wait().await?;
    step("virtax takes it for paused");
    if when == "paused" { die() }
    let new = Memory::of(&held.memory)?;
    for (at, piece) in (0u64..).step_by(1 << 20).zip(holds.chunks(1 << 20)) {
        if piece.iter().any(|byte| *byte != 0) { new.put(at, piece)?; }
    }
    step("filled");
    if when == "filled" { die() }
    let seen = state::read(&saved)?;
    let assets = (!seen.assets.is_empty()).then(|| (seen.assets.clone(), assets_file(&seen.assets)));
    dock.settle(&held, saved, assets.as_ref()).await.context("not settled")?;
    drop(dock);
    step("virtax has it");
    machine.resume().wait().await?;
    step(&format!("it runs, {:.3} s after it was stopped", held_since.elapsed().as_secs_f64()));
    tokio::time::sleep(Duration::from_millis(100)).await;
    Ok(())
}
