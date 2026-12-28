//! A server's end of a front, for one machine: the encrypted line there, the packet programs at the machine's port, and what
//! the front has to hear. A machine that moves brings it along: its new server gets a line of its own to the front before
//! anything of the machine is held still.

use std::net::{Ipv4Addr, SocketAddr, TcpStream};
use std::path::PathBuf;
use std::time::{Duration, Instant};

use anyhow::{Context as _, Result, bail, ensure};
use ferry_way::{Seat, Served};
use serde::{Deserialize, Serialize};

use super::{Asks, Open, Says, VERSION, WORDS, alone, folder, forgotten, installed, listed};
use crate::moving::record::{Record, Step, write};
use crate::moving::wire::{Carried, both};
use crate::moving::{LOST, port_of, random, trial};

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Passage {
    pub id: u32,
    /// The front's number for the machine, and this server's seat there.
    pub number: u32,
    pub seat: u16,
    /// This end's key and the front's public one, and where the front is reached.
    own: [u8; 32],
    front: [u8; 32],
    at: SocketAddr,
    pub name: String,
    /// The machine's id here once it has one, the name of its network card, and its address.
    pub machine: Option<String>,
    pub card: String,
    pub address: Option<Ipv4Addr>,
    pub doors: Vec<Open>,
    /// The how manieth place of the machine this server is, and whether the front knows that it is here.
    pub turn: u64,
    pub told: bool,
    /// The move that brings the machine here or takes it away, until that is over.
    pub by: Option<u32>,
    /// It has gone from here.
    pub gone: bool,
}

fn file(id: u32) -> PathBuf {
    folder().join(format!("{id:08x}.behind"))
}

impl Passage {
    pub fn new(id: u32, number: u32, front: [u8; 32], at: SocketAddr, own: [u8; 32], name: &str, doors: Vec<Open>) -> Self {
        Self { id, number, seat: 0, own, front, at, name: name.to_owned(), machine: None, card: String::new(), address: None, doors, turn: 1, told: false, by: None, gone: false }
    }

    /// One for a machine that comes by the move `by`, as its old server told of it.
    pub fn comes(carried: Carried, by: u32) -> Result<Self> {
        let Carried { number, front, at, name, doors, turn } = carried;
        let passage = Self { turn: turn + 1, by: Some(by), ..Self::new((random()? >> 32) as u32, number, front, at, ferry_way::fresh_key(), &name, doors) };
        passage.keep()?;
        Ok(passage)
    }

    pub fn carried(&self) -> Carried {
        Carried { number: self.number, front: self.front, at: self.at, name: self.name.clone(), doors: self.doors.clone(), turn: self.turn }
    }

    pub fn public(&self) -> [u8; 32] {
        ferry_way::public(self.own)
    }

    pub fn keep(&self) -> Result<()> {
        write(&file(self.id), &serde_json::to_vec_pretty(self)?).context("the way by the front cannot be written down")
    }

    pub fn read(id: u32) -> Result<Option<Self>> {
        match std::fs::read(file(id)) {
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => Ok(None),
            read => Ok(Some(serde_json::from_slice(&read?).with_context(|| format!("{} is damaged", file(id).display()))?)),
        }
    }

    pub fn all() -> Result<Vec<Self>> {
        let mut all = Vec::new();
        let entries = match std::fs::read_dir(folder()) {
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => return Ok(all),
            entries => entries?,
        };
        for entry in entries.flatten() {
            let id = entry.file_name().to_str().and_then(|name| u32::from_str_radix(name.strip_suffix(".behind")?, 16).ok());
            if let Some(id) = id
                && let Some(one) = Self::read(id)?
            {
                all.push(one);
            }
        }
        all.sort_by_key(|one| one.id);
        Ok(all)
    }

    /// Has it changed, whatever others have written there since it was read. One that was forgotten meanwhile stays so.
    pub fn change(&mut self, does: impl FnOnce(&mut Self)) -> Result<()> {
        let _alone = alone("lock")?;
        let Some(mut now) = Self::read(self.id)? else { return Ok(()) };
        does(&mut now);
        now.keep()?;
        *self = now;
        Ok(())
    }

    /// The one of the machine with this id here, as long as it has not gone.
    pub fn of(machine: &str) -> Result<Option<Self>> {
        Ok(Self::all()?.into_iter().find(|one| one.machine.as_deref() == Some(machine) && !one.gone))
    }

    pub fn of_move(number: u32) -> Result<Option<Self>> {
        Ok(Self::all()?.into_iter().find(|one| one.by == Some(number)))
    }

    /// The one somebody means by the machine's name or id.
    pub fn meant(by: &str) -> Result<Option<Self>> {
        let mut found: Vec<Self> = Self::all()?.into_iter().filter(|one| !one.gone && (one.name == by || one.machine.as_deref() == Some(by))).collect();
        ensure!(found.len() < 2, "{} machines are called {by}: say the id of one", found.len());
        Ok(found.pop())
    }

    /// The connections that came by the front, in hex.
    pub fn known(&self) -> Result<Vec<String>> {
        Ok(self.served().known()?.iter().map(|flow| flow.iter().map(|byte| format!("{byte:02x}")).collect()).collect())
    }

    /// Has them known here too.
    pub fn learns(&self, flows: &[String]) -> Result<()> {
        let flow = |text: &String| -> Result<[u8; 12]> {
            ensure!(text.len() == 24 && text.is_ascii(), "the old server says something this ferry does not know");
            let mut flow = [0; 12];
            for (at, byte) in flow.iter_mut().enumerate() {
                *byte = u8::from_str_radix(&text[2 * at..2 * at + 2], 16)?;
            }
            Ok(flow)
        };
        self.served().learns(&flows.iter().map(flow).collect::<Result<Vec<_>>>()?)
    }

    /// Starts the service that keeps this up.
    pub fn installs(&self) -> Result<()> {
        installed(&self.unit(), &format!("ferry front of {}", self.name), &[super::KEEPS, &self.id.to_string()], "After=virtax-worker.service\n")
    }

    pub fn unit(&self) -> String {
        format!("ferry-behind-{:08x}", self.id)
    }

    /// Where clients reach the machine.
    pub fn reached(&self) -> String {
        self.at.ip().to_string()
    }

    fn seat(&self) -> Seat {
        Seat(self.seat)
    }

    pub fn served(&self) -> Served {
        Served { id: self.id, number: self.number, seat: self.seat() }
    }

    pub fn lays(&self) -> Result<()> {
        self.served().lay(self.own, self.front, self.at)
    }

    /// Asks the front something.
    pub fn asks(&self, asks: &Asks) -> Result<Says> {
        let stream = TcpStream::connect_timeout(&(self.seat().front(), WORDS).into(), LOST).with_context(|| format!("the front at {} is not reached", self.at))?;
        let (mut sends, mut reads) = both(stream, LOST)?;
        sends.say(asks)?;
        reads.words()
    }

    /// Asks the front until it answers, for a moment: a line that was only just laid takes one.
    pub fn asks_long(&self, asks: &Asks) -> Result<Says> {
        let since = Instant::now();
        loop {
            match self.asks(asks) {
                Err(error) if since.elapsed() > Duration::from_secs(15) => return Err(error),
                Err(_) => std::thread::sleep(Duration::from_millis(200)),
                said => return said,
            }
        }
    }

    /// Puts the machine behind the front. Nothing of it is left when that fails.
    pub fn opens(&mut self) -> Result<()> {
        let done = (|| {
            self.keep()?;
            self.lays()?;
            self.ways(None, false)?;
            let asks = Asks::Opens { version: VERSION, name: self.name.clone(), machine: self.address.context("the machine has no address")?, doors: self.doors.clone() };
            match self.asks_long(&asks)? {
                Says::Done => {}
                Says::No(why) => bail!("the front says no: {why}"),
                other => bail!("the front says {other:?} out of turn"),
            }
            self.told = true;
            self.keep()
        })();
        if done.is_err() {
            self.removed();
        }
        done
    }

    /// Has the machine's packets go by the front as they have to at this moment, whatever was there before. `record` is the move
    /// that `by` names, if there is one, and `anew` says that its own programs have just been put there.
    pub fn ways(&self, record: Option<&Record>, anew: bool) -> Result<()> {
        let _alone = alone("ways")?;
        if !file(self.id).exists() {
            return Ok(());
        }
        let (served, machine, address) = (self.served(), self.machine.as_deref(), self.address);
        let (Some(machine), Some(address)) = (machine, address) else { return Ok(()) };
        let (line, is_new) = (record.map(Record::line), record.is_some_and(|record| !record.old));
        let mut anew = anew && is_new;
        if !served.is_laid() {
            self.lays()?;
            anew = true;
        }
        if let Some(line) = &line
            && line.is_laid()
            && !line.has_relay()
        {
            line.lay_relay()?;
            anew |= is_new;
        }
        let port = match record.and_then(|record| record.port_here.clone()) {
            Some(port) => port,
            None => port_of(machine, &self.card)?,
        };
        // At the new server these have to come before the move's own in the machine's way out, and so after them to their places.
        if anew || !served.has_way() || !served.is_at(&port) {
            served.lead(&port, address, line.as_ref().filter(|_| is_new))?;
        }
        if let Some(record) = record.filter(|record| record.old && matches!(record.step, Step::Gone | Step::Runs)) {
            served.after(Some(&record.line()))?;
        }
        Ok(())
    }

    /// The machine goes on here after all. Whether it had been given away, and the front was told of another server, is known for
    /// sure to nobody by now: so the front hears in any case that it is here, by a turn after the new server's.
    pub fn stays(&mut self) -> Result<()> {
        if self.served().has_way() {
            self.served().after(None)?;
        }
        self.change(|one| {
            (one.by, one.gone) = (None, false);
            (one.turn, one.told) = (one.turn + 2, false);
        })
    }

    /// Nothing of the front's comes here any more.
    pub fn forget(&self) {
        let _ = self.asks(&Asks::Leaves);
        self.removed();
    }

    fn removed(&self) {
        // Whoever writes it or leads its packets at this moment is done first.
        let _alone = (alone("lock"), alone("ways"));
        let _ = std::fs::remove_file(file(self.id));
        self.served().take_away();
    }

    /// Takes the machine from behind the front.
    pub fn ends(&self) -> Result<()> {
        ensure!(self.by.is_none(), "{} is on its way by a move: see `ferry moves`", self.name);
        let said = self.asks(&Asks::Ends);
        self.removed();
        match said {
            Ok(Says::No(why)) => bail!("{} is not sent for by the front any more, but the front says: {why}", self.name),
            Err(error) => bail!("nothing of the front is left here, but it does not know that: say `ferry fronts --end {}` there as well ({error:#})", self.name),
            Ok(_) => eprintln!("{} stands behind the front no more", self.name),
        }
        Ok(())
    }

    /// Why the front may still need this server, which the machine has left; nothing when it sends to another.
    pub fn needs(&self) -> Option<String> {
        match self.asks(&Asks::Where) {
            Ok(Says::At { seat, .. }) if seat != Some(self.seat) => None,
            Ok(Says::At { .. }) => Some("the front still sends its packets here".to_owned()),
            // It has forgotten this server, or the machine.
            Ok(Says::No(_)) => None,
            Ok(_) | Err(_) => Some("the front does not say where it sends its packets".to_owned()),
        }
    }

    pub fn said(&self) -> String {
        let knows = match (self.gone, self.told) {
            (true, _) => "it has moved away from here",
            (_, true) => "the front sends its packets here",
            _ => "the front has not heard yet that it is here",
        };
        format!("{} is reached at {}, ports {}: {knows}", self.name, self.reached(), listed(&self.doors))
    }
}

/// The service of the passage `id`: keeps its way open, also after the server or the machine was started anew, and tells the
/// front when the machine has come here.
pub fn keeps(id: u32) -> Result<()> {
    // The same trouble is said once.
    let mut trouble = String::new();
    let mut says = |what: String| {
        if what != trouble {
            eprintln!("ferry: {what}");
            trouble = what;
        }
    };
    loop {
        let Some(mut passage) = Passage::read(id)? else {
            forgotten(&format!("ferry-behind-{id:08x}"));
            return Ok(());
        };
        let record = passage.by.map(Record::read).transpose()?;
        let mut pause = Duration::from_millis(500);
        if record.as_ref().is_some_and(Record::is_over) && !passage.gone {
            // Unless the next one has begun meanwhile.
            let over = passage.by;
            passage.change(|one| one.by = one.by.filter(|by| Some(*by) != over))?;
            continue;
        }
        // While a move holds the machine or has taken it away, its own service sees to the packets.
        let moves = record.as_ref().is_some_and(|record| record.old && record.step != Step::Copies);
        let has_come = record.as_ref().is_none_or(|record| record.old || matches!(record.step, Step::Runs));
        if !passage.gone && !moves && has_come {
            let line_is_led = record.as_ref().is_none_or(|record| record.old || record.line().has_way());
            if line_is_led && let Err(error) = passage.ways(record.as_ref(), false) {
                says(format!("{} has no way by the front here yet: {error:#}", passage.name));
            }
        }
        if !passage.told && !moves && has_come {
            pause = Duration::from_millis(100);
            trial::on("new-here", &passage.served().device());
            match passage.asks(&Asks::Here { turn: passage.turn }) {
                Ok(Says::Done) => {
                    let turn = passage.turn;
                    passage.change(|one| one.told = one.turn == turn)?;
                    eprintln!("The front sends to {} here from now on", passage.name);
                }
                Ok(other) => {
                    says(format!("the front does not send to {} here: {other:?}", passage.name));
                    pause = Duration::from_secs(5);
                }
                Err(error) => says(format!("{error:#}")),
            }
        }
        if !passage.told && !has_come {
            pause = Duration::from_millis(50);
        }
        std::thread::sleep(pause);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_way_that_was_forgotten_is_not_brought_back_by_a_late_note() {
        let folder = tempfile::tempdir().unwrap();
        super::super::FOLDER.set(Some(folder.path().to_owned()));
        let mut one = Passage::new(7, 5, [1; 32], "198.51.100.7:7700".parse().unwrap(), [2; 32], "shop", Vec::new());
        one.keep().unwrap();
        let mut late = Passage::read(7).unwrap().unwrap();
        one.change(|one| one.turn = 4).unwrap();
        late.change(|late| late.told = true).unwrap();
        assert_eq!((late.turn, late.told), (4, true), "what the other one wrote is lost");
        std::fs::remove_file(file(7)).unwrap();
        late.change(|late| late.turn = 9).unwrap();
        assert!(Passage::read(7).unwrap().is_none() && Passage::all().unwrap().is_empty());
    }
}
