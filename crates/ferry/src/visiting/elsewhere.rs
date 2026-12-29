//! From the tab to another cluster. To the new server this is a move like any other (`crate::moving`). The old server sends
//! it the shadow in place of a machine that runs here, round after round, and then what has changed since. Only for the last
//! round does the tab hold the machine still.

use std::collections::BTreeSet;
use std::os::unix::fs::FileExt as _;
use std::str::FromStr as _;
use std::sync::mpsc::Receiver;
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use anyhow::{Context as _, Result, anyhow, bail, ensure};
use ferry_dock::assets_file;
use virtax::{Client, Phase};

use super::card::{Card, To, into_port};
use super::record::{Step, Visit};
use super::shadow::{PAGE, Shadow};
use super::stay::{last_round, on_time};
use super::tab::{End, Heard, Tab, locked};
use crate::moving::old::{Carriers, Heart, Next, Piece, Source, given, go, next, offered, pieces, ran, undisturbed};
use crate::moving::record::{Measured, Record, Step as Moving};
use crate::moving::wire::{self, Kind, New, Offer, Old};
use crate::moving::{Invitation, begin, from_environment, random, trial};
use crate::say;

/// About how long the new server takes from the last round until the machine runs there.
const HANDING: Duration = Duration::from_millis(250);

impl Source for Shadow {
    fn memory(&self, from: u64, into: &mut [u8]) -> Result<()> {
        Ok(Shadow::memory(self).0.read_exact_at(into, from)?)
    }

    fn disk(&self, part: usize, from: u64, into: &mut [u8]) -> Result<()> {
        self.read_disk(part, from, into)
    }
}

type Changed = (BTreeSet<u32>, BTreeSet<(u32, u32)>);

/// What has changed, as pieces: pages that lie side by side go together.
fn changed(all: &Changed) -> Vec<Piece> {
    let runs = |numbers: Vec<u32>| {
        let mut runs: Vec<(u64, u64)> = Vec::new();
        for at in numbers.into_iter().map(|number| u64::from(number) * PAGE as u64) {
            match runs.last_mut() {
                Some((from, size)) if *from + *size == at && *size < 256 << 10 => *size += PAGE as u64,
                _ => runs.push((at, PAGE as u64)),
            }
        }
        runs
    };
    let memory = runs(all.0.iter().copied().collect()).into_iter().map(|(from, size)| Piece::Memory(from, size));
    let disks: BTreeSet<u32> = all.1.iter().map(|(disk, _)| *disk).collect();
    let blocks = disks.into_iter().flat_map(|disk| {
        let of: Vec<u32> = all.1.iter().filter(|(one, _)| *one == disk).map(|(_, block)| *block).collect();
        runs(of).into_iter().map(move |(from, size)| Piece::Disk(disk as usize, from, size))
    });
    memory.chain(blocks).collect()
}

/// Takes the machine from the tab to the server that `to` invites it to. Answers why it did not go there, or nothing when it
/// did. As long as it is not given away it stays where it is: in the tab if that has not been told to stop, and else at its last
/// whole round here. After that only the new server, or somebody who knows, can say where it is: an error then ends ferry, and
/// the next one goes on with that very question.
pub async fn goes(
    visit: &mut Visit,
    client: &Client,
    tab: &Arc<Tab>,
    shadow: &Arc<Shadow>,
    card: &Arc<Card>,
    heard: &Receiver<Heard>,
    (to, port): (&str, Option<u16>),
) -> Result<Option<anyhow::Error>> {
    let Invitation { number, at, new, old } = match Invitation::from_str(to) {
        Ok(invitation) => invitation,
        Err(why) => return Ok(Some(anyhow!(why))),
    };
    if Record::read(number).is_ok() {
        return Ok(Some(anyhow!("this was used before: say `ferry receive` on the new server again")));
    }
    let machine = client.machine(visit.machine.as_str()).get().await?;
    let mut record = Record {
        number,
        old: true,
        step: Moving::Copies,
        name: visit.name.clone(),
        machine: Some(visit.machine.clone()),
        own: old,
        other: new,
        port: port.unwrap_or(0),
        at: Some(at),
        network: None,
        api: from_environment("VIRTAX_API")?,
        api_key: from_environment("VIRTAX_API_KEY")?,
        port_here: visit.port_here.clone(),
        address: visit.address,
        begun: true,
        who: random()?,
        told: false,
        said: String::new(),
        began: crate::moving::record::now(),
        measured: None,
        steps: Vec::new(),
        since: None,
    };
    // The visit says it first. A move that no visit knows of, nobody would ever end, and its machine could go nowhere any more.
    visit.goes_to = Some(number);
    visit.keep()?;
    trial::at("else-kept", &visit.line());
    record.keep()?;
    let done = sent(visit, client, &machine, &mut record, tab, shadow, card, heard).await;
    match (done, record.step) {
        (Err(error), Moving::Copies | Moving::Holds) => {
            stayed(visit, &mut record, &format!("{error:#}"))?;
            Ok(Some(error))
        }
        (done, _) => {
            if let Err(error) = done {
                eprintln!("ferry: {error:#}");
            }
            gone(visit, &mut record).await
        }
    }
}

/// The same question for a ferry that comes after one that was killed.
pub async fn goes_on(visit: &mut Visit, number: u32) -> Result<()> {
    let Ok(mut record) = Record::read(number) else {
        visit.goes_to = None;
        return visit.keep();
    };
    if matches!(record.step, Moving::Copies | Moving::Holds) {
        stayed(visit, &mut record, "ferry was ended here")
    } else if record.step == Moving::Stays {
        if !record.told {
            // Its service may not have begun yet, and nobody else tells the new server.
            begin(&record)?;
        }
        visit.goes_to = None;
        visit.keep()
    } else {
        gone(visit, &mut record).await.map(drop)
    }
}

/// It did not go there. The new server hears that, for as long as it takes, and the visit has the machine's port again.
fn stayed(visit: &mut Visit, record: &mut Record, why: &str) -> Result<()> {
    record.line().leave();
    if visit.line().has_way() {
        visit.line().is_gone(true)?;
    }
    record.now(Moving::Stays, format!("{} did not go there: {why}", record.name))?;
    trial::at("else-stays", &visit.line());
    begin(record)?;
    visit.goes_to = None;
    visit.keep()
}

/// It is given away. Until the new server says that it runs there, everything of the visit is kept: should somebody take the
/// machine back, it goes on here as it was at the end of the visit, and not as virtax holds it.
async fn gone(visit: &mut Visit, record: &mut Record) -> Result<Option<anyhow::Error>> {
    if record.step == Moving::Gone
        && let Some(why) = given(record).await?
    {
        stayed(visit, record, &why)?;
        return Ok(Some(anyhow!(why)));
    }
    // From here on its old server only sends on what still comes for it, and the move's own service sees to that.
    begin(record)?;
    visit.now(Step::Over, format!("{} went from the tab to another cluster: see `ferry moves`", visit.name))?;
    Ok(None)
}

#[allow(clippy::too_many_arguments)]
async fn sent(
    visit: &mut Visit,
    client: &Client,
    machine: &virtax::Machine,
    record: &mut Record,
    tab: &Arc<Tab>,
    shadow: &Arc<Shadow>,
    card: &Arc<Card>,
    heard: &Receiver<Heard>,
) -> Result<()> {
    let line = record.line();
    line.lay(&record.ends())?;
    let offer = Offer {
        version: wire::VERSION,
        who: record.who,
        machine: visit.carried.clone().context("the visit does not say what the machine is")?,
        address: visit.address.context("the machine has no address")?,
        range: visit.range.clone(),
        card: visit.card.clone(),
        disks: visit.disks.iter().map(|(name, _)| name.clone()).collect(),
        memory: visit.memory,
        assets: visit.assets.clone(),
    };
    let assets = if visit.assets.is_empty() { Vec::new() } else { std::fs::read(assets_file(&visit.assets))? };
    let talk = Arc::new(Mutex::new(offered(record, offer, &shadow.state()?, &assets)?));
    let port = visit.port_here.clone().context("the machine has no port here")?;
    line.lead(&port, visit.address.context("the machine has no address")?)?;
    // Both ways have a program at the port that lets nothing out but what comes from the machine's new place, and the first
    // of them takes the sign away by which the second would know it. So from now on this is the first one's to see to.
    line.is_gone(true)?;
    visit.line().is_gone(false)?;
    let carriers = Carriers::open(record)?;
    let heart = Heart::beats(&talk);
    trial::at("else-offered", &line);
    visit.say(format!("{} is sent to the new server while it runs in the tab", visit.name));

    // Everything that is there now, and from now on what every round changes.
    let began = Instant::now();
    locked(&tab.rounds).since = Some(Changed::default());
    let mut all: Vec<Piece> = pieces(0, visit.memory).map(|(from, size)| Piece::Memory(from, size)).collect();
    for (part, (_, size)) in visit.disks.iter().enumerate() {
        all.extend(pieces(0, *size).map(|(from, size)| Piece::Disk(part, from, size)));
    }
    let mut before = tokio::task::block_in_place(|| carriers.round(0, &all, &**shadow, &mut [], None))?;
    let (mut round, mut took) = (0, Duration::from_secs(3600));
    loop {
        round += 1;
        let since = Instant::now();
        let now = locked(&tab.rounds).since.replace(Changed::default()).unwrap_or_default();
        before += tokio::task::block_in_place(|| carriers.round(round, &changed(&now), &**shadow, &mut [], None))?;
        match heard.try_recv() {
            Ok(Heard::Gone(why)) => bail!(why),
            Ok(Heard::Last(end)) => {
                tab.ends();
                visit.ended = Some(end);
                bail!("it has switched itself off");
            }
            _ => {}
        }
        undisturbed(client, machine, Phase::Paused).await?;
        ensure!(!heart.is_lost(), "the new server does not answer any more");
        say::step(&format!("round {round} took {:.3} s", since.elapsed().as_secs_f64()));
        if next(round, took, since.elapsed()) == Next::Last || round > 20 {
            break;
        }
        took = since.elapsed();
    }

    carriers.patience(crate::moving::LOST)?;
    let copied = began.elapsed().as_secs_f64();
    record.now(Moving::Holds, format!("{} is held still for its last changes", visit.name))?;
    let held = Instant::now();
    record.times();
    // What comes for it from now on waits at the line to its new place.
    card.turns(To::Waits(Vec::new()));
    line.gather();
    line.forward(true)?;
    let ended = tokio::task::block_in_place(|| last_round(tab, heard));
    record.took("last round of the tab");
    match ended {
        Ok(End::GoesHome) => {}
        Ok(end) => {
            visit.ended = Some(end);
            bail!("it has switched itself off");
        }
        Err(error) => {
            if let Some(end) = shadow.mend()? {
                visit.ended = Some(end);
                bail!("it has switched itself off");
            }
            visit.say(format!("{} goes on from the last whole round its tab told: {error:#}", visit.name));
        }
    }
    trial::at("else-last", &line);
    let now = locked(&tab.rounds).since.take().unwrap_or_default();
    let last = tokio::task::block_in_place(|| carriers.round(round + 1, &changed(&now), &**shadow, &mut [], None))?;
    record.took("last changes laid there");
    drop(heart);
    let state = on_time(visit, shadow, &shadow.state()?, HANDING)?;
    tokio::task::block_in_place(|| {
        let (sends, reads) = &mut *locked(&talk);
        sends.say(&Old::Last { proof: Vec::new() })?;
        sends.whole(Kind::State, &state)?;
        sends.flush()?;
        loop {
            match reads.words()? {
                New::Ready => return Ok(()),
                New::Alive => {}
                New::Refuse(why) | New::Never(why) => bail!("the new server does not take it: {why}"),
                other => bail!("the new server says {other:?} out of turn"),
            }
        }
    })?;
    record.took("new server ready");
    trial::at("else-ready", &line);
    undisturbed(client, machine, Phase::Paused).await?;
    record.measured = Some(Measured { copied, held: 0.0, before, last, rounds: round + 2 });
    // Once this is written it never runs here again by itself. Only then does the new server hear that it may.
    record.now(Moving::Gone, format!("{} is given to the new server", visit.name))?;
    record.took("written that it is gone");
    trial::at("else-gone", &line);
    let runs = tokio::task::block_in_place(|| go(&mut locked(&talk), record.who, &line));
    if runs.is_err() {
        line.let_go();
    }
    if let Ok(true) = runs {
        record.took("told, and it runs there");
        if let Some(measured) = &mut record.measured {
            measured.held = held.elapsed().as_secs_f64();
        }
        visit.measured.went = held.elapsed().as_secs_f64();
        ran(record)?;
    }
    // What came for it meanwhile goes after it now.
    card.turns(To::Port(into_port(&port)?));
    tokio::task::block_in_place(|| tab.leaves(&serde_json::json!({ "why": "it went to another cluster", "home": true, "held": visit.measured.went })));
    Ok(())
}
