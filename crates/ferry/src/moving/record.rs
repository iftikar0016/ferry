//! What a server knows of a move, kept on its disk: above all, whose the machine is.
//!
//! The machine is the old server's until that server has written that it is gone. Only then does it tell the new one to let
//! it go on, and from then on it never lets its own go on by itself. So whatever ends in between, a program, the line or a
//! server, there is no moment at which both may run it.

use std::io::Write as _;
use std::net::{Ipv4Addr, SocketAddr};
use std::os::unix::fs::{DirBuilderExt as _, OpenOptionsExt as _};
use std::path::{Path, PathBuf};
use std::time::{Instant, SystemTime, UNIX_EPOCH};

use anyhow::{Context as _, Result, bail};
use ferry_way::{Ends, Line, Side};
use serde::{Deserialize, Serialize};

/// Where they are.
const MOVES: &str = "/var/lib/ferry/moves";

/// How far a move has come, as this server knows it.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum Step {
    /// The new server waits for a machine.
    Waits,
    /// The machine runs at its old place and is copied.
    Copies,
    /// Old server: it holds the machine still for the last changes. The machine is still its own.
    Holds,
    /// New server: it has all of the machine, held still, and may not let it go on before it is told to.
    Ready,
    /// Old server: the machine is given away for good, though nobody may have heard it yet.
    Gone,
    /// New server: it was told to let the machine go on.
    Go,
    /// The machine runs at its new place, and its old one sends on what still comes there.
    Runs,
    /// The old place sends nothing on any more.
    Over,
    /// The move did not happen: the machine is at its old place, and never ran at the new one.
    Stays,
}

/// What was measured, on the old server.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Measured {
    /// Seconds from the first byte until the machine was held still, and how long it was held.
    pub copied: f64,
    pub held: f64,
    /// Bytes that were sent while it ran, and while it was held still.
    pub before: u64,
    pub last: u64,
    pub rounds: u32,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Record {
    pub number: u32,
    pub old: bool,
    pub step: Step,
    /// The machine's name, and its id in this server's cluster once it has one here.
    pub name: String,
    pub machine: Option<String>,
    /// The line: this end's key, the other's public one, the port here, and where the other end is, if that is known.
    pub own: [u8; 32],
    pub other: [u8; 32],
    pub port: u16,
    pub at: Option<SocketAddr>,
    /// The new server: the network the machine is put on, when one was named.
    pub network: Option<String>,
    /// The cluster's API and a key for it, so that a ferry that was killed can go on where it was.
    pub api: String,
    pub api_key: String,
    /// The machine's port on this server and its address, once its packets have a way here.
    pub port_here: Option<String>,
    pub address: Option<Ipv4Addr>,
    /// Whether the service of this move has begun before: then it was killed, and what it did not write down is lost.
    pub begun: bool,
    /// The token of the offer; 0 as long as the new server has none.
    pub who: u64,
    /// Whether the other server knows that the move does not happen. Until then it may hold the machine for nothing.
    pub told: bool,
    /// What to say to whoever looks.
    pub said: String,
    pub began: u64,
    pub measured: Option<Measured>,
    /// How long each step of the handover took here, in seconds and in their order.
    #[serde(default)]
    pub steps: Vec<(String, f64)>,
    /// When the last of them ended.
    #[serde(skip)]
    pub since: Option<Instant>,
}

#[cfg(test)]
thread_local! {
    /// Where a test keeps its moves.
    pub static FOLDER: std::cell::RefCell<Option<PathBuf>> = const { std::cell::RefCell::new(None) };
}

fn folder() -> PathBuf {
    #[cfg(test)]
    if let Some(folder) = FOLDER.with_borrow(Clone::clone) {
        return folder;
    }
    std::env::var_os("FERRY_MOVES").map_or_else(|| MOVES.into(), PathBuf::from)
}

fn file(number: u32) -> PathBuf {
    folder().join(format!("{number:08x}.json"))
}

/// Writes `bytes` so that after this returns they are on the disk, and before it returns the old ones still are.
pub fn write(path: &Path, bytes: &[u8]) -> Result<()> {
    let within = path.parent().context("a file is in a folder")?;
    if !within.exists() {
        std::fs::DirBuilder::new().recursive(true).mode(0o700).create(within)?;
    }
    let making = path.with_extension("making");
    let _ = std::fs::remove_file(&making);
    let mut file = std::fs::OpenOptions::new().write(true).create_new(true).mode(0o600).open(&making)?;
    file.write_all(bytes)?;
    file.sync_all()?;
    std::fs::rename(&making, path)?;
    std::fs::File::open(within)?.sync_all()?;
    Ok(())
}

impl Record {
    /// Says `step` and keeps it. When this returns, it is true for ever: also after the power was gone.
    ///
    /// # Errors
    ///
    /// When it cannot be kept. The step must not be taken then.
    pub fn now(&mut self, step: Step, said: impl Into<String>) -> Result<()> {
        let mut next = self.clone();
        (next.step, next.said) = (step, said.into());
        if let Err(error) = next.keep() {
            // It may stand there all the same, and then whoever reads it after this goes by it. So does this.
            match Self::read(self.number) {
                Ok(there) if there.step == step && self.step != step => {}
                Ok(_) => return Err(error),
                Err(unread) => {
                    eprintln!("ferry: {error:#}; {unread:#}: nothing is done before it can be read");
                    std::process::exit(1);
                }
            }
        }
        *self = next;
        self.log();
        Ok(())
    }

    /// Says something without another step.
    pub fn say(&mut self, said: impl Into<String>) {
        self.said = said.into();
        if let Err(error) = self.keep() {
            eprintln!("ferry: {error:#}");
        }
        self.log();
    }

    fn log(&self) {
        eprintln!("{}", self.said);
        let line = format!("{}\n", self.said);
        let to = std::fs::OpenOptions::new().append(true).create(true).mode(0o600).open(self.words());
        let _ = to.and_then(|mut file| file.write_all(line.as_bytes()));
    }

    /// The handover begins: from here on every step is timed.
    pub fn times(&mut self) {
        (self.steps, self.since) = (Vec::new(), Some(Instant::now()));
    }

    /// A step of the handover is done. What was not begun here, because ferry was killed since, is not timed.
    pub fn took(&mut self, step: &str) {
        if self.since.is_some() {
            self.took_until(step, Instant::now());
        }
    }

    /// The same for a step that was done at `then`.
    pub fn took_until(&mut self, step: &str, then: Instant) {
        if let Some(since) = self.since.replace(then) {
            self.steps.push((step.to_owned(), (then - since).as_secs_f64()));
        }
    }

    /// The steps in words, such as "paused 0.010".
    pub fn times_said(&self) -> String {
        self.steps.iter().map(|(step, took)| format!("{step} {took:.3}")).collect::<Vec<_>>().join(", ")
    }

    /// Whether there is nothing more to do.
    pub fn is_over(&self) -> bool {
        self.step == Step::Over || (self.step == Step::Stays && self.told)
    }

    /// Whether somebody wishes `what`.
    pub fn is_wished(&self, what: &str) -> bool {
        std::fs::read(self.wish()).is_ok_and(|wish| wish == what.as_bytes())
    }

    /// Leaves a wish for the service of this move.
    pub fn wished(&self, what: &str) -> Result<()> {
        write(&self.wish(), what.as_bytes())
    }

    /// The file with everything that was said.
    pub fn words(&self) -> PathBuf {
        file(self.number).with_extension("log")
    }

    /// Where somebody leaves a wish.
    pub fn wish(&self) -> PathBuf {
        file(self.number).with_extension("end")
    }

    pub fn keep(&self) -> Result<()> {
        let path = file(self.number);
        write(&path, &serde_json::to_vec_pretty(self)?).with_context(|| format!("cannot write {}", path.display()))
    }

    pub fn read(number: u32) -> Result<Self> {
        let path = file(number);
        let bytes = std::fs::read(&path).with_context(|| format!("there is no move {number:08x} here"))?;
        serde_json::from_slice(&bytes).with_context(|| format!("{} is damaged", path.display()))
    }

    /// Every move this server knows of, the oldest first.
    pub fn all() -> Result<Vec<Self>> {
        let mut all = Vec::new();
        let entries = match std::fs::read_dir(folder()) {
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => return Ok(all),
            entries => entries?,
        };
        for entry in entries.flatten() {
            let name = entry.file_name();
            let number = name.to_str().and_then(|name| name.strip_suffix(".json"));
            if let Some(number) = number.and_then(|number| u32::from_str_radix(number, 16).ok()) {
                all.push(Self::read(number)?);
            }
        }
        all.sort_by_key(|one| (one.began, one.number));
        Ok(all)
    }

    /// The move somebody means by a machine's name, its id or the move's number, among those that are not over.
    pub fn meant(by: &str) -> Result<Self> {
        let mut found: Vec<Self> = Self::all()?
            .into_iter()
            .filter(|one| !one.is_over())
            .filter(|one| one.name == by || one.machine.as_deref() == Some(by) || format!("{:08x}", one.number) == by)
            .collect();
        match (found.pop(), found.len()) {
            (Some(one), 0) => Ok(one),
            (None, _) => bail!("no move of {by} is under way here"),
            (Some(_), more) => bail!("{} moves of {by} are under way: say the number of one", more + 1),
        }
    }

    pub fn side(&self) -> Side {
        if self.old { Side::Old } else { Side::New }
    }

    pub fn line(&self) -> Line {
        Line::new(self.number, self.side())
    }

    pub fn ends(&self) -> Ends {
        Ends { own: self.own, other: self.other, port: self.port, at: self.at }
    }
}

/// Held by the one ferry that begins a move on this server, for as long as the file is open.
pub fn alone() -> Result<std::fs::File> {
    std::fs::DirBuilder::new().recursive(true).mode(0o700).create(folder())?;
    let file = std::fs::File::create(folder().join("lock"))?;
    file.lock()?;
    Ok(file)
}

/// A file without a name, for what is read along while a machine is copied. It is gone when ferry is.
pub fn nameless() -> Result<std::fs::File> {
    let path = folder().join(format!("aside-{}", std::process::id()));
    let file = std::fs::OpenOptions::new().read(true).write(true).create_new(true).mode(0o600).open(&path)?;
    std::fs::remove_file(&path)?;
    Ok(file)
}

pub fn now() -> u64 {
    SystemTime::now().duration_since(UNIX_EPOCH).map_or(0, |since| since.as_secs())
}

#[cfg(test)]
pub fn sample(number: u32, step: Step) -> Record {
    Record {
        number,
        old: true,
        step,
        name: "shop".to_owned(),
        machine: Some("mch_a".to_owned()),
        own: [1; 32],
        other: [2; 32],
        port: 0,
        at: None,
        network: None,
        api: String::new(),
        api_key: String::new(),
        port_here: None,
        address: None,
        begun: false,
        who: 0,
        told: false,
        said: String::new(),
        began: 0,
        measured: None,
        steps: Vec::new(),
        since: None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::os::unix::fs::PermissionsExt as _;

    #[test]
    fn a_move_is_kept_for_root_alone_and_found_by_its_machine() {
        let folder = tempfile::tempdir().unwrap();
        FOLDER.set(Some(folder.path().join("moves")));
        assert!(Record::all().unwrap().is_empty());
        let mut one = sample(7, Step::Copies);
        one.keep().unwrap();
        one.now(Step::Gone, "it is gone").unwrap();
        assert_eq!(std::fs::metadata(file(7)).unwrap().permissions().mode() & 0o777, 0o600);
        assert_eq!(Record::read(7).unwrap().step, Step::Gone);
        assert_eq!(Record::meant("shop").unwrap().number, 7);
        assert_eq!(Record::meant("00000007").unwrap().number, 7);
        sample(8, Step::Runs).keep().unwrap();
        assert!(Record::meant("shop").is_err(), "one of two was picked");
        // A step that cannot be written down is not taken.
        let making = file(7).with_extension("making");
        std::fs::create_dir(&making).unwrap();
        assert!(one.now(Step::Runs, "it runs").is_err());
        assert_eq!((one.step, Record::read(7).unwrap().step), (Step::Gone, Step::Gone));
        std::fs::remove_dir(&making).unwrap();
        one.now(Step::Over, "over").unwrap();
        assert_eq!(Record::meant("mch_a").unwrap().number, 8);
        assert_eq!(std::fs::read_to_string(one.words()).unwrap(), "it is gone\nover\n");
    }

    #[test]
    fn a_move_that_did_not_happen_is_over_only_once_the_other_server_knows() {
        let mut one = sample(9, Step::Stays);
        assert!(!one.is_over());
        one.told = true;
        assert!(one.is_over());
        one.step = Step::Gone;
        assert!(!one.is_over());
    }
}
