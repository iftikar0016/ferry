//! What the two servers of a move say to each other, over the encrypted line between them.
//!
//! One connection is for words, a few more carry the machine. Everything on them is a frame: a head of fixed size, and
//! what it holds. What was changed is sent in rounds, and a round ends with a mark on every connection. The new server
//! answers it once it has laid all of the round, so that nothing of an older round can come after a newer one.

use std::io::{BufWriter, Read, Write};
use std::net::{Ipv4Addr, SocketAddr, TcpStream};
use std::time::Duration;

use anyhow::{Context as _, Result, bail, ensure};
use ferry_bill::{Machine, Processor};
use serde::{Deserialize, Serialize};
use serde::de::DeserializeOwned;

use crate::fronting::Open;

/// Where the new server listens on the line.
pub const PORT: u16 = 7601;
/// The version of all this. Since 2 the old server asks first whether the machine can go on there, and since 3 a machine may
/// stand behind a front.
pub const VERSION: u32 = 3;
/// How many connections carry the machine.
pub const CARRIERS: usize = 4;
/// The most one frame holds.
pub const FRAME: usize = 256 << 10;

/// What a frame holds.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[repr(u8)]
pub enum Kind {
    Words = 1,
    /// The state of the processors and devices; the files virtax shows the machine.
    State = 2,
    Assets = 3,
    Memory = 4,
    MemoryZeros = 5,
    Disk = 6,
    DiskZeros = 7,
    /// The end of a round, and the answer to it.
    Mark = 8,
}

impl Kind {
    fn read(byte: u8) -> Result<Self> {
        Ok(match byte {
            1 => Self::Words,
            2 => Self::State,
            3 => Self::Assets,
            4 => Self::Memory,
            5 => Self::MemoryZeros,
            6 => Self::Disk,
            7 => Self::DiskZeros,
            8 => Self::Mark,
            _ => bail!("the other server says something this ferry does not know"),
        })
    }
}

/// What the old server says.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub enum Old {
    /// Whether a machine could go on there, before anything of it is copied. Its state follows. `here` is what the old server
    /// can show a machine: what this one would be shown once it was made ready follows from it.
    Asks { version: u32, name: String, here: Processor },
    /// The first of all on the first connection that sends something. The state and the assets follow, each in a frame of its own.
    Offer(Box<Offer>),
    /// The first on a connection that carries the machine.
    Carrier { number: usize },
    /// The machine stands behind a front: said before it is offered, so that the new server has a line there first.
    Front(Carried),
    /// The seat that the front has given the new server.
    Seat(u16),
    /// The connections that came to the machine by the front, each as the packet programs know it, in hex.
    Fronted(Vec<String>),
    /// All of the machine was sent, and it is held still. The state it goes on with follows. For tests, `proof` holds the
    /// fingerprints of its memory and of its disks.
    Last { proof: Vec<String> },
    /// The machine is the new server's from now on: it goes on there. `who` is the token of the offer, here and below: an
    /// invitation can be used a second time, by mistake, and that must do nothing to the machine that came by the first.
    Go { who: u64 },
    /// The move does not happen.
    Stay { who: u64 },
    /// The old server sends nothing on any more.
    Over { who: u64 },
    /// Nothing, but it is there.
    Alive,
}

/// What the new server says.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub enum New {
    /// It can go on there, on a processor of this name and signature.
    Fits { on: String, signature: u32 },
    /// It cannot, for want of this. `ready` is what it would still lack if it was made ready first: nothing when that helps.
    Lacks { on: String, lacks: Vec<String>, ready: Vec<String> },
    /// The public key by which the front is to know the new server.
    Key([u8; 32]),
    /// The new server reaches the front.
    Reaches,
    /// There is a place for the machine.
    Take,
    /// There is none, and why.
    Refuse(String),
    /// It has all of it, held still, and waits for [`Old::Go`].
    Ready,
    /// The machine runs there.
    Runs,
    /// It never ran there and never will.
    Never(String),
    /// It has heard that nothing is sent on any more.
    Over,
    Alive,
}

/// The front that a machine stands behind, as its old server knows it.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Carried {
    /// The front's number for the machine, its public key, and where it is reached.
    pub number: u32,
    pub front: [u8; 32],
    pub at: SocketAddr,
    pub name: String,
    pub doors: Vec<Open>,
    /// The how manieth place of the machine the old server is.
    pub turn: u64,
}

/// The machine that wants to come.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Offer {
    pub version: u32,
    /// Drawn for this one move by its old server.
    pub who: u64,
    pub machine: Machine,
    /// The address its card has, and the range of addresses its network had, when that had one of its own.
    pub address: Ipv4Addr,
    pub range: Option<String>,
    /// The name of its card on that address.
    pub card: String,
    /// The disks in the order they are numbered in frames.
    pub disks: Vec<String>,
    /// The memory's size in bytes.
    pub memory: u64,
    /// The name of the assets it sees; empty for none.
    pub assets: String,
}

pub struct Frame {
    pub kind: Kind,
    /// Which disk.
    pub part: u8,
    pub at: u64,
    /// How much it is once it is laid.
    pub size: u32,
}

const HEAD: usize = 20;

pub struct Sends(BufWriter<TcpStream>);
pub struct Reads(TcpStream);

/// Both directions of a connection. One that says nothing for `patience` is taken for lost.
pub fn both(stream: TcpStream, patience: Duration) -> Result<(Sends, Reads)> {
    stream.set_nodelay(true)?;
    stream.set_read_timeout(Some(patience))?;
    stream.set_write_timeout(Some(patience))?;
    Ok((Sends(BufWriter::with_capacity(FRAME + HEAD, stream.try_clone()?)), Reads(stream)))
}

impl Sends {
    /// Sends one frame, pressed when that makes it smaller, and answers how many bytes went over the line.
    pub fn frame(&mut self, frame: &Frame, holds: &[u8]) -> Result<u64> {
        ensure!(holds.len() <= u32::MAX as usize, "a frame is too large");
        let pressed = if holds.len() >= 512 { zstd::bulk::compress(holds, 1).ok() } else { None };
        let sent = pressed.as_deref().filter(|pressed| pressed.len() < holds.len()).unwrap_or(holds);
        let mut head = [0; HEAD];
        head[0] = frame.kind as u8;
        head[1] = frame.part;
        head[2] = (sent.len() < holds.len()).into();
        head[4..12].copy_from_slice(&frame.at.to_le_bytes());
        head[12..16].copy_from_slice(&frame.size.to_le_bytes());
        head[16..20].copy_from_slice(&u32::try_from(sent.len())?.to_le_bytes());
        self.0.write_all(&head)?;
        self.0.write_all(sent)?;
        Ok((HEAD + sent.len()) as u64)
    }

    pub fn whole(&mut self, kind: Kind, holds: &[u8]) -> Result<u64> {
        self.frame(&Frame { kind, part: 0, at: 0, size: u32::try_from(holds.len())? }, holds)
    }

    pub fn say(&mut self, words: &impl Serialize) -> Result<()> {
        self.whole(Kind::Words, &serde_json::to_vec(words)?)?;
        self.flush()
    }

    pub fn mark(&mut self, round: u64) -> Result<()> {
        self.frame(&Frame { kind: Kind::Mark, part: 0, at: round, size: 0 }, &[])?;
        self.flush()
    }

    pub fn flush(&mut self) -> Result<()> {
        self.0.flush().context("the line is cut")
    }
}

impl Reads {
    pub fn patience(&self, patience: Duration) -> Result<()> {
        Ok(self.0.set_read_timeout(Some(patience))?)
    }

    /// The connection itself, to end it from elsewhere.
    pub fn line(&self) -> Result<TcpStream> {
        Ok(self.0.try_clone()?)
    }

    /// Reads one frame, and what it holds into `into`.
    pub fn frame(&mut self, into: &mut Vec<u8>) -> Result<Frame> {
        let mut head = [0; HEAD];
        self.0.read_exact(&mut head).context("the line is cut")?;
        let number = |at: usize| u32::from_le_bytes([head[at], head[at + 1], head[at + 2], head[at + 3]]);
        let (size, sent) = (number(12), number(16) as usize);
        let frame = Frame {
            kind: Kind::read(head[0])?,
            part: head[1],
            at: u64::from(number(4)) | u64::from(number(8)) << 32,
            size,
        };
        // Only the state and the assets are larger than a frame, and neither is near this.
        ensure!(sent <= 256 << 20 && size <= 256 << 20, "the other server sends a frame of {sent} bytes");
        let mut holds = vec![0; sent];
        self.0.read_exact(&mut holds).context("the line is cut")?;
        *into = if head[2] == 0 { holds } else { zstd::bulk::decompress(&holds, size as usize)? };
        let zeros = matches!(frame.kind, Kind::MemoryZeros | Kind::DiskZeros);
        ensure!(zeros || into.len() == size as usize, "a frame does not hold what it says");
        Ok(frame)
    }

    /// The next words.
    pub fn words<T: DeserializeOwned>(&mut self) -> Result<T> {
        let mut holds = Vec::new();
        let frame = self.frame(&mut holds)?;
        ensure!(frame.kind == Kind::Words, "the other server sends something out of turn");
        serde_json::from_slice(&holds).context("the other server says something this ferry does not know")
    }

    /// All of one part that comes in a single frame.
    pub fn whole(&mut self, kind: Kind) -> Result<Vec<u8>> {
        let mut holds = Vec::new();
        let frame = self.frame(&mut holds)?;
        ensure!(frame.kind == kind, "the other server sends something out of turn");
        Ok(holds)
    }

    /// Waits for the mark that ends `round`.
    pub fn mark(&mut self, round: u64) -> Result<()> {
        let frame = self.frame(&mut Vec::new())?;
        ensure!(frame.kind == Kind::Mark && frame.at == round, "the other server sends something out of turn");
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::net::TcpListener;

    fn pair() -> ((Sends, Reads), (Sends, Reads)) {
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let one = TcpStream::connect(listener.local_addr().unwrap()).unwrap();
        let (other, _) = listener.accept().unwrap();
        let patience = Duration::from_millis(300);
        (both(one, patience).unwrap(), both(other, patience).unwrap())
    }

    #[test]
    fn frames_and_words_come_as_they_were_sent() {
        let ((mut sends, _one), (_other, mut reads)) = pair();
        let presses = vec![7; FRAME];
        let does_not: Vec<u8> = (0..2000u32).map(|n| (n.wrapping_mul(2_654_435_761) >> 13) as u8).collect();
        let sent = sends.frame(&Frame { kind: Kind::Disk, part: 3, at: 1 << 40, size: FRAME as u32 }, &presses).unwrap();
        assert!(sent < 1000);
        sends.whole(Kind::State, &does_not).unwrap();
        sends.say(&Old::Go { who: 5 }).unwrap();
        sends.mark(9).unwrap();
        let mut holds = Vec::new();
        let frame = reads.frame(&mut holds).unwrap();
        assert_eq!((frame.kind, frame.part, frame.at, holds), (Kind::Disk, 3, 1 << 40, presses));
        assert_eq!(reads.whole(Kind::State).unwrap(), does_not);
        assert_eq!(reads.words::<Old>().unwrap(), Old::Go { who: 5 });
        reads.mark(9).unwrap();
    }

    #[test]
    fn a_line_that_says_nothing_is_taken_for_lost() {
        let ((_sends, _one), (_other, mut reads)) = pair();
        let since = std::time::Instant::now();
        assert!(reads.words::<New>().is_err());
        assert!(since.elapsed() < Duration::from_secs(5));
    }
}
