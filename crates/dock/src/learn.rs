//! Learning what a machine needs first.
//!
//! While a machine is held to be read, a copy of it runs for a moment in `ferry-learn`, the same software processor and
//! devices that a browser tab has. Ferry opens a shell in it and asks its web servers for their first page, as someone
//! who follows the link does, and is told of every page of memory and disk that was touched. The copy is thrown away:
//! what it writes stays in that program, and it has no network.

use std::collections::HashMap;
use std::io::{self, Read as _, Write as _};
use std::net::Shutdown;
use std::os::fd::OwnedFd;
use std::os::unix::net::UnixStream;
use std::os::unix::process::CommandExt as _;
use std::path::Path;
use std::process::{Child, Command, Stdio};
use std::sync::{Arc, Mutex, PoisonError};
use std::time::{Duration, Instant};

use anyhow::{Context as _, Result, anyhow, bail};
use ferry_bill::{PAGE, PIECE};
use hyper_util::rt::TokioIo;
use tokio::io::{AsyncReadExt as _, AsyncWriteExt as _, DuplexStream};
use tokio::sync::mpsc;
use tokio::time::timeout;
use tokio_stream::wrappers::ReceiverStream;
use tonic::Streaming;
use tonic::transport::{Channel, Endpoint};

use crate::proto::init::init_client::InitClient;
use crate::proto::init::typed::Typed as Says;
use crate::proto::init::{Chunk, ExecRequest, Place, Port, Terminal, TunnelRequest, Typed, Written};

/// The shell a page opens (`tab/page/page.js`).
pub const SHELL: &str = "cd ~ 2>/dev/null; if command -v bash >/dev/null; then exec bash -il; else exec sh -il; fi";
/// The port of the machine's vsock its init answers on.
const INIT: u32 = 7410;
/// The host's end of the one connection to it.
const HERE: u32 = 1 << 20;
/// How long a web server may take. The copy is slow, and shares this computer with others and with the push itself.
const ANSWERS: Duration = Duration::from_secs(12);
/// Ports whose servers do not speak first or at all when asked for a web page.
const OTHERS: [u16; 6] = [22, 53, 3306, 5432, 6379, 27017];

// What is said to the program, and what it says (`tab/machine/main_learn.cc`).
const STATE: u32 = 1;
const PART: u32 = 2;
const MISSING: u32 = 3;
const START: u32 = 4;
const PIECE_HERE: u32 = 5;
const CONNECT: u32 = 6;
const SEND: u32 = 7;
const END: u32 = 9;
const MARK: u32 = 10;
const WANTED: u32 = 1;
const STREAM: u32 = 2;
const TOUCHED: u32 = 3;
const FAILED: u32 = 4;
const MARKED: u32 = 5;

/// Reads a part of the machine from a whole piece on.
pub type Reads = Box<dyn FnMut(u64, &mut [u8]) -> Result<()> + Send>;

/// One part the machine can touch.
pub struct Source {
    /// The disk's name; nothing for the others.
    pub name: String,
    /// Its size, 0 when the machine has no such part.
    pub size: u64,
    /// Reads it.
    pub reads: Reads,
}

/// What was learned.
pub struct Learned {
    /// The pages touched, in the order they were: the source, by its position, and which page of it.
    pub pages: Vec<(u32, u32)>,
    /// How many of them it had touched when its shell was open; all of them when none opened.
    pub opened: usize,
    /// What it could not be asked, when something was amiss.
    pub trouble: Option<String>,
    /// What its web servers were asked, and how that went.
    pub asked: Vec<String>,
    pieces: HashMap<(u32, u32), Vec<u8>>,
}

impl Learned {
    /// What such a page holds, or `None` when its whole piece is zeros, which no bill names.
    #[must_use]
    pub fn holds(&self, (source, page): (u32, u32)) -> Option<&[u8]> {
        const PAGES: u32 = (PIECE / PAGE) as u32;
        let piece = self.pieces.get(&(source, page / PAGES))?;
        let from = (page % PAGES) as usize * PAGE;
        piece.get(from..piece.len().min(from + PAGE))
    }
}

struct Program(Child);

impl Drop for Program {
    fn drop(&mut self) {
        let _ = self.0.kill();
        let _ = self.0.wait();
    }
}

/// The way to the program, for whoever says something to it.
#[derive(Clone)]
struct Line(Arc<Mutex<UnixStream>>);

impl Line {
    fn say(&self, what: u32, a: u32, b: u32, bytes: &[u8]) -> io::Result<()> {
        let size = u32::try_from(bytes.len()).map_err(io::Error::other)?;
        let head: Vec<u8> = [what, a, b, size].into_iter().flat_map(u32::to_le_bytes).collect();
        let mut line = self.0.lock().unwrap_or_else(PoisonError::into_inner);
        line.write_all(&head)?;
        line.write_all(bytes)
    }
}

/// Runs the machine with this `state` in `program` until a shell has opened and its web servers have answered, for `most`
/// at the longest. `sources` are its memory, its assets and then its disks. Its clock goes at `pace` times the usual,
/// so that several copies do the same things in different orders: no two tabs are equally fast either. `visits` are ports
/// and paths to ask for after the first pages.
///
/// # Errors
///
/// When it does not run there.
pub async fn learn(
    program: &Path,
    state: &[u8],
    sources: Vec<Source>,
    pace: f64,
    visits: Vec<(u16, String)>,
    most: Duration,
) -> Result<Learned> {
    let (ours, theirs) = UnixStream::pair()?;
    let mut command = Command::new(program);
    command.arg(pace.to_string());
    command.stdin(Stdio::from(OwnedFd::from(theirs))).stdout(Stdio::null()).stderr(Stdio::null());
    // It runs what the machine runs, so it gets no more rights than anyone has.
    command.uid(65534).gid(65534).env_clear().current_dir("/");
    let program = Program(command.spawn().with_context(|| format!("{} does not start", program.display()))?);
    drop(command);

    let line = Line(Arc::new(Mutex::new(ours.try_clone()?)));
    let hears = ours.try_clone()?;
    let (told, stream) = mpsc::unbounded_channel();
    // The machine first: nothing can be asked of it before it is there.
    tokio::task::block_in_place(|| hand_over(&line, state, &sources))?;
    let reader = {
        let line = line.clone();
        std::thread::spawn(move || hear(hears, &line, sources, &told))
    };
    // What the machine cannot do, such as open a shell it has not, is no reason to forget what it did.
    let (mut asked, mut now) = (Vec::new(), String::new());
    let looked = timeout(most, look_around(line.clone(), stream, &visits, &mut asked, &mut now)).await;
    let said = line.say(END, 0, 0, &[]);
    let learned = timeout(Duration::from_secs(10), tokio::task::spawn_blocking(move || reader.join())).await;
    let _ = ours.shutdown(Shutdown::Both);
    drop(program);
    let learned = learned
        .context("it does not end")??
        .map_err(|_| anyhow!("the thread that listens to it has died"))??;
    said?;
    let trouble = match looked {
        Ok(Ok(())) => None,
        Ok(Err(error)) => Some(format!("{error:#}")),
        Err(_) => Some(format!("it was not done after {} s, still waiting for {now}", most.as_secs())),
    };
    Ok(Learned { trouble, asked, ..learned })
}

/// Hands the machine over and starts it.
fn hand_over(to: &Line, state: &[u8], sources: &[Source]) -> Result<()> {
    to.say(STATE, 0, 0, state)?;
    for (number, source) in (0u32..).zip(sources) {
        to.say(PART, source.size as u32, (source.size >> 32) as u32, source.name.as_bytes())?;
        let pieces = u32::try_from(source.size.div_ceil(PIECE as u64))?;
        let all: Vec<u8> = (0..pieces).flat_map(u32::to_le_bytes).collect();
        to.say(MISSING, number, 0, &all)?;
    }
    to.say(START, 0, 0, &[])?;
    Ok(())
}

/// Answers what the program asks for until it says what was touched.
fn hear(
    mut line: UnixStream,
    to: &Line,
    mut sources: Vec<Source>,
    told: &mpsc::UnboundedSender<(u32, Vec<u8>)>,
) -> Result<Learned> {
    let (mut pieces, mut opened) = (HashMap::new(), usize::MAX);
    loop {
        let mut head = [0; 16];
        line.read_exact(&mut head).context("the program has ended")?;
        let number = |at: usize| u32::from_le_bytes([head[at], head[at + 1], head[at + 2], head[at + 3]]);
        let (what, a, b) = (number(0), number(4), number(8));
        let mut bytes = vec![0; number(12) as usize];
        line.read_exact(&mut bytes)?;
        match what {
            WANTED => {
                let source = sources.get_mut(a as usize).context("it asks for a part that is not there")?;
                let at = u64::from(b) * PIECE as u64;
                let size = source.size.checked_sub(at).context("it asks for a piece that is not there")?;
                let mut piece = vec![0; PIECE.min(usize::try_from(size)?)];
                (source.reads)(at, &mut piece)?;
                to.say(PIECE_HERE, a, b, &piece)?;
                if piece.iter().any(|byte| *byte != 0) {
                    pieces.insert((a, b), piece);
                }
            }
            // Nobody may listen any more: the look around is over before the program is.
            STREAM => drop(told.send((b, bytes))),
            TOUCHED => {
                let numbers: Vec<u32> =
                    bytes.as_chunks::<4>().0.iter().map(|number| u32::from_le_bytes(*number)).collect();
                let pages = numbers.as_chunks::<2>().0.iter().map(|[source, page]| (*source, *page)).collect();
                return Ok(Learned { pages, opened, trouble: None, asked: Vec::new(), pieces });
            }
            MARKED => opened = a as usize,
            FAILED => bail!("it cannot go on: {}", String::from_utf8_lossy(&bytes)),
            _ => bail!("it says what ferry does not know"),
        }
    }
}

/// Does in the machine what a page and its reader do first.
async fn look_around(
    line: Line,
    stream: mpsc::UnboundedReceiver<(u32, Vec<u8>)>,
    visits: &[(u16, String)],
    asked: &mut Vec<String>,
    now: &mut String,
) -> Result<()> {
    "its init".clone_into(now);
    let mut init = InitClient::new(connect(line.clone(), stream).await?);
    let (types, typed) = mpsc::channel(4);
    let shell = ExecRequest {
        command: ["/bin/sh", "-c", SHELL].map(str::to_owned).to_vec(),
        env: HashMap::from([("TERM".to_owned(), "xterm-256color".to_owned())]),
        terminal: Some(Terminal { columns: 120, rows: 36 }),
        typed: None,
    };
    "its shell".clone_into(now);
    types.send(shell).await?;
    // A page learns how large its terminal is as it opens the shell.
    types.send(typed_in(Says::Resize(Terminal { columns: 137, rows: 41 }))).await?;
    let mut shell = init.exec(ReceiverStream::new(typed)).await?.into_inner();
    until_quiet(&mut shell).await;
    line.say(MARK, 0, 0, &[])?;
    "what it listens at".clone_into(now);
    let first = listening(&mut init).await?.into_iter().take(4).map(|port| (port, "/".to_owned()));
    // Twice: a program does its rarer chores, such as clearing up its memory, only every so often.
    for (port, path) in first.chain(visits.iter().chain(visits).cloned()) {
        *now = format!("port {port}");
        let since = Instant::now();
        let how = match timeout(ANSWERS, web_page(&mut init, port, &path)).await {
            Ok(Ok(size)) => format!("answered with {size} bytes"),
            Ok(Err(error)) => format!("did not answer: {error:#}"),
            Err(_) => "was still answering".to_owned(),
        };
        asked.push(format!("port {port} {how} after {:.1} s, asked for {path}", since.elapsed().as_secs_f64()));
    }
    for line in ["ls /\r", "ps\r"] {
        *now = format!("its shell, after {}", line.trim());
        types.send(typed_in(Says::Chunk(Chunk { bytes: line.into() }))).await?;
        until_quiet(&mut shell).await;
    }
    Ok(())
}

fn typed_in(says: Says) -> ExecRequest {
    ExecRequest { typed: Some(Typed { typed: Some(says) }), ..ExecRequest::default() }
}

/// The one connection to the machine's init.
async fn connect(line: Line, mut stream: mpsc::UnboundedReceiver<(u32, Vec<u8>)>) -> Result<Channel> {
    line.say(CONNECT, HERE, INIT, &[])?;
    match stream.recv().await {
        Some((1, _)) => {}
        _ => bail!("its init does not listen"),
    }
    let (near, far) = tokio::io::duplex(1 << 16);
    let (mut from, mut into) = tokio::io::split(far);
    tokio::spawn(async move {
        let mut bytes = vec![0; 1 << 14];
        while let Ok(size @ 1..) = from.read(&mut bytes).await {
            if line.say(SEND, HERE, 0, &bytes[..size]).is_err() {
                return;
            }
        }
    });
    tokio::spawn(async move {
        while let Some((2, bytes)) = stream.recv().await {
            if into.write_all(&bytes).await.is_err() {
                return;
            }
        }
    });
    let mut near: Option<DuplexStream> = Some(near);
    let connector = tower::service_fn(move |_: http::Uri| {
        let near = near.take();
        async move { near.map(TokioIo::new).ok_or_else(|| io::Error::other("the connection is over")) }
    });
    Ok(Endpoint::from_static("http://machine").connect_with_connector(connector).await?)
}

/// Waits for the first words, and then until nothing more comes for a moment.
async fn until_quiet(shell: &mut Streaming<Written>) {
    let mut patience = Duration::from_secs(5);
    while let Ok(Ok(Some(_))) = timeout(patience, shell.message()).await {
        patience = Duration::from_millis(300);
    }
}

/// The ports something listens on, but for those that do not speak HTTP.
async fn listening(init: &mut InitClient<Channel>) -> Result<Vec<u16>> {
    let command = ["/bin/sh", "-c", "cat /proc/net/tcp /proc/net/tcp6 2>/dev/null"].map(str::to_owned).to_vec();
    let request = ExecRequest { command, ..ExecRequest::default() };
    // The command goes on only as long as its caller holds the line, so `asks` is kept until the end.
    let (asks, asked) = mpsc::channel(2);
    asks.send(request).await?;
    asks.send(typed_in(Says::End(true))).await?;
    let mut answers = init.exec(ReceiverStream::new(asked)).await?.into_inner();
    let mut said = Vec::new();
    while let Some(written) = answers.message().await? {
        said.extend(written.output);
    }
    drop(asks);
    Ok(ports(&String::from_utf8_lossy(&said)))
}

fn ports(said: &str) -> Vec<u16> {
    let mut ports: Vec<u16> = said
        .lines()
        .filter_map(|line| {
            let mut words = line.split_whitespace().skip(1);
            let (at, _, state) = (words.next()?, words.next()?, words.next()?);
            (state == "0A").then(|| u16::from_str_radix(at.rsplit(':').next()?, 16).ok())?
        })
        .filter(|port| !OTHERS.contains(port))
        .collect();
    ports.sort_unstable();
    ports.dedup();
    ports
}

/// Asks a web server in the machine for a page, and answers how much came.
async fn web_page(init: &mut InitClient<Channel>, port: u16, path: &str) -> Result<usize> {
    let asks = format!("GET {path} HTTP/1.1\r\nhost: localhost:{port}\r\nconnection: close\r\naccept: text/html\r\n\r\n");
    let (sends, sent) = mpsc::channel(2);
    let to = Place { port: Some(Port { port: port.into() }) };
    sends.send(TunnelRequest { to: Some(to), sent: None }).await?;
    sends.send(TunnelRequest { to: None, sent: Some(Chunk { bytes: asks.into_bytes() }) }).await?;
    let mut answers = init.tunnel(ReceiverStream::new(sent)).await?.into_inner();
    let mut size = 0;
    while let Some(some) = answers.message().await? {
        size += some.bytes.len();
    }
    Ok(size)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn listening_ports_are_read_from_what_linux_says() {
        let said = "  sl  local_address rem_address   st tx_queue\n   0: 00000000:1F90 00000000:0000 0A 0\n   \
                    1: 0100007F:1538 00000000:0000 0A 0\n   2: 0100007F:1F90 0100007F:9999 01 0\n   \
                    3: 00000000000000000000000000000000:0050 00000000000000000000000000000000:0000 0A 0\n";
        assert_eq!(ports(said), [80, 8080]);
    }

    #[test]
    fn a_touched_page_is_found_in_its_piece() {
        let mut piece = vec![0; PIECE];
        piece[3 * PAGE] = 9;
        let learned = Learned { pages: vec![(0, 19), (0, 40)], opened: 2, trouble: None, asked: Vec::new(), pieces: HashMap::from([((0, 1), piece)]) };
        assert_eq!(learned.holds((0, 19)).unwrap()[0], 9);
        assert_eq!(learned.holds((0, 16)).unwrap(), &[0; PAGE]);
        assert!(learned.holds((0, 40)).is_none());
    }
}
