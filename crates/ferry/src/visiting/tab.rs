//! The line to the tab a machine is in, and the rounds that come over it.

use std::collections::BTreeSet;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::mpsc::{Receiver, Sender, channel};
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};
use std::time::{Duration, Instant};

use anyhow::{Context as _, Result, bail, ensure};
use ferry_bill::Key;
use ferry_bill::channel::{Channel, FRESH};
use ferry_dock::{processor, state};
use serde::{Deserialize, Serialize};

use super::LOST;
use super::card::Card;
use super::shadow::{PAGE, Shadow};
use super::web::Socket;
use crate::say;

/// The largest message of a tab.
const MOST: usize = 256 << 20;
/// How much may be on its way to the tab before more of the machine is sent, and before frames for it are lost.
const WINDOW: u64 = 16 << 20;
const FRAMES: u64 = 8 << 20;
/// A round that takes longer than this, or comes so long after the one before, is worth a word.
const SLOW: Duration = Duration::from_millis(700);
/// How long a tab may take for one part of the machine.
const STANDS: Duration = Duration::from_secs(30);

pub fn locked<T>(of: &Mutex<T>) -> MutexGuard<'_, T> {
    of.lock().unwrap_or_else(PoisonError::into_inner)
}

/// Why the machine does not run in the tab any more.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum End {
    GoesHome,
    SwitchedOff,
    StartsAnew,
}

/// What the tab has done, for whoever waits for it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Heard {
    /// The first round is here: the machine runs there.
    Runs,
    /// The first round is here, and virtax would not take the machine back as it is there.
    Refused(String),
    /// The last round is here, and it runs there no more.
    Last(End),
    /// Somebody there wants it to go home.
    Home,
    Gone(String),
}

/// Stands in a page's number when the page holds zeros.
pub const ZEROS: u32 = 1 << 31;

/// Pages of the machine's memory on their way to the tab.
#[derive(Default)]
pub struct Pages {
    pub numbers: Vec<u32>,
    /// What differs in each that does not hold zeros, one after another.
    pub holds: Vec<u8>,
}

impl Pages {
    /// Adds those pages from `at` on in which `now` is not as `was`. Answers whether there are any.
    pub fn add(&mut self, at: u64, now: &[u8], was: &[u8]) -> bool {
        let before = self.numbers.len();
        for (number, (now, was)) in (at / PAGE as u64..).zip(now.chunks(PAGE).zip(was.chunks(PAGE))) {
            if now == was {
                continue;
            }
            let is_zeros = now.iter().all(|byte| *byte == 0);
            self.numbers.push(number as u32 | if is_zeros { ZEROS } else { 0 });
            if !is_zeros {
                self.holds.extend(now.iter().zip(was).map(|(now, was)| now ^ was));
            }
        }
        self.numbers.len() > before
    }
}

/// What only one thread may do at a time: take a round, or decide that no more are taken.
pub struct Rounds {
    /// Rounds count, and what the machine says in them goes out.
    open: bool,
    pub number: u32,
    pub told: u64,
    pub largest: u64,
    /// What has changed since the machine's place at home was filled.
    pub since: Option<(BTreeSet<u32>, BTreeSet<(u32, u32)>)>,
    /// When the last one was here, and all of it laid.
    last: Option<Instant>,
}

/// The tab, as this server sees it.
pub struct Tab {
    says: Mutex<Option<(Channel, Sender<Vec<u8>>)>>,
    key: Key,
    /// Bytes that were given to the line, and how many of them it has taken.
    given: AtomicU64,
    taken: Arc<AtomicU64>,
    /// Messages with parts of the machine that were sent, and laid.
    laid: AtomicU64,
    parts: AtomicU64,
    pub rounds: Mutex<Rounds>,
    ended: AtomicBool,
    /// When it last asked for a piece of a disk.
    asked: Mutex<Option<Instant>>,
}

impl Tab {
    /// Opens the line with whoever came, if they have the link's key. Answers what the tab does from then on.
    pub fn meets(mut socket: Socket, secret: &Key) -> Result<(Arc<Self>, Socket, Channel)> {
        socket.patience(LOST)?;
        // Nobody holds the visit up who has not shown the key in time.
        let (line, shown) = (socket.line()?, Arc::new(AtomicBool::new(false)));
        std::thread::spawn({
            let shown = Arc::clone(&shown);
            move || {
                std::thread::sleep(LOST);
                if !shown.load(Ordering::Acquire) {
                    let _ = line.shutdown(std::net::Shutdown::Both);
                }
            }
        });
        let theirs = socket.next(FRESH as u64)?.context("nobody is there")?;
        let theirs: [u8; FRESH] = theirs.try_into().ok().context("this is not the page of a visit")?;
        let mut ours = [0; FRESH];
        std::io::Read::read_exact(&mut std::fs::File::open("/dev/urandom")?, &mut ours)?;
        let mut sends = socket.sends()?;
        sends.say(&ours)?;
        let mut hears = Channel::new(secret, ours, theirs, true);
        let hello = hears.open(&socket.next(2000)?.context("nobody is there")?, 1000).context("somebody came without the link's key")?;
        shown.store(true, Ordering::Release);
        ensure!(hello.first() == Some(&b'h'), "this is not the page of a visit");
        let says = Channel::new(secret, ours, theirs, true);
        let key = says.key().clone();
        let (give, take) = channel::<Vec<u8>>();
        let taken = Arc::new(AtomicU64::new(0));
        std::thread::spawn({
            let taken = Arc::clone(&taken);
            move || {
                for message in take {
                    if sends.say(&message).is_err() {
                        return;
                    }
                    taken.fetch_add(message.len() as u64, Ordering::Release);
                }
            }
        });
        let rounds = Rounds { open: false, number: 0, told: 0, largest: 0, since: None, last: None };
        let tab = Self {
            says: Mutex::new(Some((says, give))),
            key,
            given: AtomicU64::new(0),
            taken,
            laid: AtomicU64::new(0),
            parts: AtomicU64::new(0),
            rounds: Mutex::new(rounds),
            ended: AtomicBool::new(false),
            asked: Mutex::new(None),
        };
        Ok((Arc::new(tab), socket, hears))
    }

    pub fn key(&self) -> &Key {
        &self.key
    }

    /// Hands the tab a message, which goes out in its turn.
    pub fn say(&self, kind: u8, parts: &[&[u8]]) {
        let mut plain = vec![kind];
        parts.iter().for_each(|part| plain.extend_from_slice(part));
        if let Some((channel, give)) = &mut *locked(&self.says) {
            let sealed = channel.seal(&plain);
            self.given.fetch_add(sealed.len() as u64, Ordering::Release);
            let _ = give.send(sealed);
        }
    }

    pub fn words(&self, kind: u8, words: &impl Serialize) {
        self.say(kind, &[&serde_json::to_vec(words).unwrap_or_default()]);
    }

    /// Bytes that the line has not taken yet.
    fn waits(&self) -> u64 {
        self.given.load(Ordering::Acquire) - self.taken.load(Ordering::Acquire).min(self.given.load(Ordering::Acquire))
    }

    /// A frame for the machine. When too many wait it is lost, as on any line that is full.
    pub fn frame(&self, frame: &[u8]) {
        if self.waits() < FRAMES {
            self.say(b'f', &[&(frame.len() as u32).to_le_bytes(), frame]);
        }
    }

    /// Pages of the machine's memory: for each what is not as the tab has it, bit by bit, or nothing when it holds zeros. A
    /// page in which little has changed is nearly all zeros so, and takes next to no room on the line. The tab lays each before
    /// much more is sent.
    pub fn memory(&self, pages: &Pages) -> Result<()> {
        let mut head = (pages.numbers.len() as u32).to_le_bytes().to_vec();
        head.extend(pages.numbers.iter().flat_map(|number| number.to_le_bytes()));
        self.parts.fetch_add(1, Ordering::Release);
        self.say(b'm', &[&head, &pages.holds]);
        self.laid_but(WINDOW / (1 << 20))
    }

    /// The tab has asked for a piece of a disk, over a connection of its own.
    pub fn asks(&self) {
        *locked(&self.asked) = Some(Instant::now());
    }

    /// Waits until the tab has laid all parts of the machine but so many.
    pub fn laid_but(&self, left: u64) -> Result<()> {
        let (mut laid, mut since) = (0, Instant::now());
        while self.parts.load(Ordering::Acquire) > self.laid.load(Ordering::Acquire) + left {
            let now = self.laid.load(Ordering::Acquire);
            if now != laid {
                (laid, since) = (now, Instant::now());
            }
            ensure!(since.elapsed() < STANDS, "the tab does not take the machine");
            ensure!(!self.ended.load(Ordering::Acquire), "the tab is gone");
            std::thread::sleep(Duration::from_millis(1));
        }
        Ok(())
    }

    /// Reads what the tab says, in a thread of its own, until it is gone. A round that has come whole is laid, and only then
    /// does the world hear what the machine said in it.
    pub fn listens(self: &Arc<Self>, mut socket: Socket, mut hears: Channel, shadow: Arc<Shadow>, card: Arc<Card>) -> Receiver<Heard> {
        let (tell, heard) = channel();
        let tab = Arc::clone(self);
        std::thread::spawn(move || {
            let why = loop {
                // A tab that waits for a piece of a disk stands still and says nothing, but it is there.
                let asks = || locked(&tab.asked).is_some_and(|asked| asked.elapsed() < LOST);
                let message = match socket.waits(asks).and_then(|()| socket.next(MOST as u64)) {
                    Ok(Some(sealed)) => match hears.open(&sealed, MOST) {
                        Ok(message) => message,
                        Err(error) => break error.to_string(),
                    },
                    Ok(None) => break "the tab was closed".to_owned(),
                    Err(_) => break format!("the tab said nothing for {} s, or its line was cut", LOST.as_secs()),
                };
                let done = match message.split_first() {
                    Some((b'a', _)) => Ok(tab.laid.fetch_add(1, Ordering::Release)).map(|_| None),
                    Some((b'r', round)) => tab.round(round, &shadow, &card),
                    Some((b'h', _)) => Ok(Some(Heard::Home)),
                    _ => Ok(None),
                };
                match done {
                    Ok(Some(heard)) => drop(tell.send(heard)),
                    Ok(None) => {}
                    Err(error) => break format!("the tab said something that is wrong: {error:#}"),
                }
            };
            tab.ended.store(true, Ordering::Release);
            socket.close();
            let _ = tell.send(Heard::Gone(why));
        });
        heard
    }

    fn round(&self, message: &[u8], shadow: &Shadow, card: &Card) -> Result<Option<Heard>> {
        let number = u32::from_le_bytes(message.get(..4).context("a round without a number")?.try_into()?);
        let (how, size) = (message.get(4).copied(), message.get(5..9).context("a round without a size")?);
        let (changes, mut frames) =
            message[9..].split_at_checked(u32::from_le_bytes(size.try_into()?) as usize).context("a round that is cut")?;
        let mut rounds = locked(&self.rounds);
        // Once the machine goes on at home, nothing it does here counts, and nobody hears it.
        if !rounds.open {
            return Ok(None);
        }
        ensure!(number == rounds.number + 1, "round {number} came after round {}", rounds.number);
        let came = Instant::now();
        if number == 1 {
            shadow.settles()?;
        }
        let ended = match how {
            Some(2) => Some(End::SwitchedOff),
            Some(3) => Some(End::StartsAnew),
            _ => None,
        };
        shadow.round(changes, ended)?;
        if ended.is_some() {
            crate::moving::trial::on("visit-ended", "");
        }
        // For whoever looks for why the machine stood still.
        let (gap, laying) = (rounds.last.map_or(Duration::ZERO, |last| came - last), came.elapsed());
        if gap.max(laying) > SLOW {
            say::step(&format!(
                "round {number} came {:.2} s after the one before, with {} KiB, and was laid in {:.2} s",
                gap.as_secs_f64(),
                changes.len() >> 10,
                laying.as_secs_f64()
            ));
        }
        rounds.last = Some(Instant::now());
        if number == 1 {
            // Nobody has heard anything of it yet, and the one that is held still here is as good.
            let there = state::read(&shadow.state()?)?;
            match processor::try_on(&there) {
                Ok(tried) if tried.refused.is_empty() => {}
                Ok(tried) => {
                    rounds.open = false;
                    return Ok(Some(Heard::Refused(tried.refused.join(", "))));
                }
                // That it cannot be tried says nothing of the machine.
                Err(error) => eprintln!("ferry: the machine's state is not tried: {error:#}"),
            }
        }
        rounds.number = number;
        rounds.told += message.len() as u64;
        rounds.largest = rounds.largest.max(message.len() as u64);
        if let Some((pages, blocks)) = &mut rounds.since {
            let (more_pages, more_blocks) = Shadow::touched(changes)?;
            pages.extend(more_pages);
            blocks.extend(more_blocks);
        }
        while let Some((size, rest)) = frames.split_first_chunk::<4>() {
            let (frame, rest) = rest.split_at_checked(u32::from_le_bytes(*size) as usize).context("an answer that is cut")?;
            card.send(frame);
            frames = rest;
        }
        self.say(b'k', &[&number.to_le_bytes()]);
        Ok(match (how, ended) {
            (_, Some(end)) => Some(Heard::Last(end)),
            (Some(1), _) => Some(Heard::Last(End::GoesHome)),
            _ if number == 1 => Some(Heard::Runs),
            _ => None,
        })
    }

    pub fn is_open(&self) -> bool {
        locked(&self.rounds).open
    }

    /// From now on its rounds count.
    pub fn opens(&self) {
        locked(&self.rounds).open = true;
    }

    /// From now on nothing it says counts any more. A round that is being laid is finished first.
    pub fn ends(&self) {
        locked(&self.rounds).open = false;
    }

    /// Says the last thing, and waits a moment for it to go out.
    pub fn leaves(&self, words: &impl Serialize) {
        self.words(b'e', words);
        let since = Instant::now();
        while self.waits() > 0 && since.elapsed() < Duration::from_secs(1) && !self.ended.load(Ordering::Acquire) {
            std::thread::sleep(Duration::from_millis(5));
        }
        *locked(&self.says) = None;
    }
}

/// Waits for what the tab does next.
pub fn next(heard: &Receiver<Heard>, patience: Duration) -> Result<Heard> {
    match heard.recv_timeout(patience) {
        Ok(heard) => Ok(heard),
        Err(_) => bail!("the tab does not answer"),
    }
}
