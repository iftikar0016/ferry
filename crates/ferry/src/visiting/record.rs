//! What a server knows of a visit, kept on its disk, so that a ferry that was killed goes on where it was.

use std::net::{Ipv4Addr, SocketAddr};
use std::path::{Path, PathBuf};

use anyhow::{Context as _, Result, bail};
use ferry_way::{Line, Side};
use serde::{Deserialize, Serialize};

use super::tab::End;
use crate::moving::record::write;

const VISITS: &str = "/var/lib/ferry/visits";
/// Files here are in the server's memory. They outlive ferry, but not the server.
const FAST: &str = "/dev/shm";

/// Where the machine is.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum Step {
    /// It runs here, and nobody has opened the link yet.
    Waits,
    /// It runs here and is copied to a tab.
    Copies,
    /// It is held still here for its last changes, and is still this server's.
    Holds,
    /// It is the tab's. Virtax holds the old one still, and the last whole round is the truth.
    Away,
    /// It is virtax's again, held still, as it was at the last whole round.
    Home,
    /// It has switched itself off in the tab. What it wrote is on its disks here, and nothing is left to do but to start it
    /// anew, if it wanted that.
    Laid,
    /// It runs here, and nothing is left of the visit.
    Over,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Measured {
    /// Seconds it was held still on its way into the tab and on its way home.
    pub came: f64,
    pub went: f64,
    pub away: f64,
    pub rounds: u32,
    /// Bytes the tab told of its changes, and the largest round.
    pub told: u64,
    pub largest: u64,
    /// When what happened, in seconds since 1970: it was held still, ran in the tab, was called home or lost, and ran at home.
    #[serde(default)]
    pub times: Vec<(String, f64)>,
}

impl Measured {
    pub fn at(&mut self, what: &str) {
        let now = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).unwrap_or_default();
        self.times.push((what.to_owned(), now.as_secs_f64()));
    }
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Visit {
    pub number: u32,
    pub step: Step,
    pub name: String,
    pub machine: String,
    pub listen: SocketAddr,
    /// The link's key.
    pub key: String,
    pub api: String,
    pub api_key: String,
    /// Its port on this server, the address of its one card, and what that is called.
    pub port_here: Option<String>,
    pub address: Option<Ipv4Addr>,
    pub card: String,
    pub memory: u64,
    /// The names and the sizes of its disks.
    pub disks: Vec<(String, u64)>,
    pub assets: String,
    /// What the machine is, for another cluster, and the range of addresses its network has.
    #[serde(default)]
    pub carried: Option<ferry_bill::Machine>,
    #[serde(default)]
    pub range: Option<String>,
    /// The move that takes it from the tab to another cluster.
    #[serde(default)]
    pub goes_to: Option<u32>,
    /// How the machine ended in the tab, when it did so by itself.
    #[serde(default)]
    pub ended: Option<End>,
    /// Somebody let the old one go on here while the machine was away, and it may have written to its disks.
    #[serde(default)]
    pub disturbed: bool,
    /// What the machine's processor had counted when it left, and when that was: in nanoseconds since this server was started,
    /// a clock that nobody sets.
    #[serde(default)]
    pub left: Option<(u64, u64)>,
    /// This server was started again while the machine was away. It starts from its disks, as they were at the last round here.
    #[serde(default)]
    pub restarted: bool,
    /// What to say to whoever looks.
    pub said: String,
    pub began: u64,
    pub measured: Measured,
}

pub fn folder() -> PathBuf {
    std::env::var_os("FERRY_VISITS").map_or_else(|| VISITS.into(), PathBuf::from)
}

fn file(number: u32) -> PathBuf {
    folder().join(format!("{number:08x}.json"))
}

impl Visit {
    /// Says `step` and keeps it. When this returns it is true for ever.
    pub fn now(&mut self, step: Step, said: impl Into<String>) -> Result<()> {
        let mut next = self.clone();
        (next.step, next.said) = (step, said.into());
        next.keep()?;
        *self = next;
        self.log();
        Ok(())
    }

    pub fn say(&mut self, said: impl Into<String>) {
        self.said = said.into();
        if let Err(error) = self.keep() {
            eprintln!("ferry: {error:#}");
        }
        self.log();
    }

    fn log(&self) {
        eprintln!("{}", self.said);
        let to = std::fs::OpenOptions::new().append(true).create(true).open(self.words());
        let _ = to.and_then(|mut file| std::io::Write::write_all(&mut file, format!("{}\n", self.said).as_bytes()));
    }

    pub fn keep(&self) -> Result<()> {
        let path = file(self.number);
        write(&path, &serde_json::to_vec_pretty(self)?).with_context(|| format!("cannot write {}", path.display()))
    }

    pub fn read(number: u32) -> Result<Self> {
        let path = file(number);
        let bytes = std::fs::read(&path).with_context(|| format!("there is no visit {number:08x} here"))?;
        serde_json::from_slice(&bytes).with_context(|| format!("{} is damaged", path.display()))
    }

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

    /// The visit of the machine somebody means, among those that are not over.
    pub fn meant(by: &str) -> Result<Self> {
        let is_it = |one: &Self| one.step != Step::Over && (one.name == by || one.machine == by || format!("{:08x}", one.number) == by);
        match Self::all()?.into_iter().find(is_it) {
            Some(one) => Ok(one),
            None => bail!("{by} is not on a visit"),
        }
    }

    pub fn words(&self) -> PathBuf {
        file(self.number).with_extension("log")
    }

    /// Where somebody leaves the wish that it comes home.
    pub fn wish(&self) -> PathBuf {
        file(self.number).with_extension("home")
    }

    /// Where the machine lies while it is away: its disks' changes, and its memory.
    pub fn places(&self) -> (PathBuf, PathBuf) {
        (folder().join(format!("{:08x}", self.number)), Path::new(FAST).join(format!("ferry-visit-{:08x}", self.number)))
    }

    pub fn line(&self) -> Line {
        Line::new(self.number, Side::Old)
    }
}
