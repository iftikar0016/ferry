//! The web server of one visit: the page, the parts of the machine the tab asks for one by one, and the line to it, which is
//! a WebSocket. Everything of the machine is sealed (`ferry_bill::channel`); this only carries it.

use std::io::{BufRead as _, BufReader, ErrorKind, Read, Write};
use std::net::{TcpListener, TcpStream};
use std::path::PathBuf;
use std::sync::mpsc::SyncSender;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{Arc, Mutex, PoisonError};
use std::time::Duration;

use anyhow::{Context as _, Result, bail, ensure};
use base64::Engine as _;
use base64::prelude::BASE64_STANDARD;
use sha1::{Digest as _, Sha1};

/// How many connections are answered at once, and how many tabs may wait for a line.
const AT_ONCE: usize = 64;
pub const WAITING: usize = 4;

/// Answers the sealed piece of a part, for the visit that is called this.
type Pieces = Arc<dyn Fn(u32, u32) -> Result<Vec<u8>> + Send + Sync>;

/// What the threads that answer share.
pub struct Hub {
    /// Where the page's files are.
    pub page: PathBuf,
    /// Who opens a line goes there.
    pub lines: SyncSender<Socket>,
    pub pieces: Mutex<Option<(String, Pieces)>>,
}

/// Answers whoever comes, each in a thread of its own.
pub fn serve(listener: TcpListener, hub: Arc<Hub>) {
    let now = Arc::new(AtomicUsize::new(0));
    std::thread::spawn(move || {
        for stream in listener.incoming().flatten() {
            // Whoever comes when it is full is not answered: a visit under way needs this server's files and threads.
            if now.load(Ordering::Acquire) >= AT_ONCE {
                continue;
            }
            now.fetch_add(1, Ordering::AcqRel);
            let (hub, now) = (Arc::clone(&hub), Arc::clone(&now));
            std::thread::spawn(move || {
                let _ = stream.set_nodelay(true);
                let _ = stream.set_read_timeout(Some(Duration::from_secs(10)));
                let _ = stream.set_write_timeout(Some(Duration::from_secs(20)));
                let _ = talk(stream, &hub);
                now.fetch_sub(1, Ordering::AcqRel);
            });
        }
    });
}

fn talk(stream: TcpStream, hub: &Hub) -> Result<()> {
    let mut lines = BufReader::with_capacity(64 << 10, stream);
    loop {
        let (mut first, mut key) = (String::new(), None);
        if lines.by_ref().take(4096).read_line(&mut first)? == 0 {
            return Ok(());
        }
        for left in (0..100).rev() {
            let mut line = String::new();
            lines.by_ref().take(16384).read_line(&mut line)?;
            match line.trim_end().split_once(':') {
                Some((name, value)) if name.eq_ignore_ascii_case("sec-websocket-key") => key = Some(value.trim().to_owned()),
                Some(_) => {}
                None => break,
            }
            ensure!(left > 0, "too much is said");
        }
        let mut words = first.split(' ');
        let (method, path) = (words.next().unwrap_or_default(), words.next().unwrap_or_default().split('?').next().unwrap_or_default());
        if let ("GET", "/line", Some(key)) = (method, path, &key) {
            let answer = BASE64_STANDARD.encode(Sha1::digest(format!("{key}258EAFA5-E914-47DA-95CA-C5AB0DC85B11")));
            write!(lines.get_mut(), "HTTP/1.1 101 Switching Protocols\r\nupgrade: websocket\r\nconnection: Upgrade\r\nsec-websocket-accept: {answer}\r\n\r\n")?;
            let _ = hub.lines.try_send(Socket { reads: lines });
            return Ok(());
        }
        let found = if method == "GET" { file(path, hub) } else { None };
        let (status, kind, holds) = found.map_or(("404 Not Found", "text/plain", Vec::new()), |(kind, holds)| ("200 OK", kind, holds));
        // Nothing of a visit is worth keeping, and no other site has any business with it.
        let head = format!(
            "HTTP/1.1 {status}\r\ncontent-type: {kind}\r\ncontent-length: {}\r\ncache-control: no-store\r\nreferrer-policy: no-referrer\r\nx-content-type-options: nosniff\r\ncross-origin-opener-policy: same-origin\r\ncross-origin-embedder-policy: require-corp\r\ncross-origin-resource-policy: same-origin\r\n\r\n",
            holds.len()
        );
        lines.get_mut().write_all(&[head.as_bytes(), &holds].concat())?;
    }
}

/// The most pieces that are given out at once.
const PIECES: u32 = 32;

/// What lies at `path`: a file of the page, or `/piece/VISIT/PART/AT/MANY`, which is that piece and those after it, each with
/// its size before it.
fn file(path: &str, hub: &Hub) -> Option<(&'static str, Vec<u8>)> {
    if let Some(asked) = path.strip_prefix("/piece/") {
        let mut words = asked.split('/');
        let (visit, part, at): (_, u32, u32) = (words.next()?, words.next()?.parse().ok()?, words.next()?.parse().ok()?);
        let many: u32 = words.next()?.parse().ok()?;
        let pieces = hub.pieces.lock().unwrap_or_else(PoisonError::into_inner).clone();
        let (_, pieces) = pieces.filter(|(name, _)| name == visit)?;
        let mut all = Vec::new();
        for next in 0..many.clamp(1, PIECES) {
            match at.checked_add(next).context("there is no such piece").and_then(|at| pieces(part, at)) {
                Ok(sealed) => {
                    all.extend((sealed.len() as u32).to_le_bytes());
                    all.extend(sealed);
                }
                // The first was asked for. Those after it are there or not.
                Err(error) if next == 0 => {
                    eprintln!("ferry: a piece: {error:#}");
                    return None;
                }
                Err(_) => break,
            }
        }
        return Some(("application/octet-stream", all));
    }
    let name = match path.strip_prefix('/')? {
        "" => "visit.html",
        name => name,
    };
    if !name.bytes().all(|byte| byte.is_ascii_alphanumeric() || b"-.".contains(&byte)) || name.starts_with('.') {
        return None;
    }
    let kind = match name.rsplit('.').next()? {
        "html" => "text/html; charset=utf-8",
        "js" => "text/javascript",
        "css" => "text/css",
        "z" => "application/octet-stream",
        _ => return None,
    };
    Some((kind, std::fs::read(hub.page.join(name)).ok()?))
}

/// The server's end of a WebSocket.
pub struct Socket {
    reads: BufReader<TcpStream>,
}

/// The half of it that sends.
pub struct Sends(TcpStream);

impl Socket {
    pub fn sends(&self) -> Result<Sends> {
        Ok(Sends(self.reads.get_ref().try_clone()?))
    }

    /// One that says nothing for `patience` is taken for lost.
    pub fn patience(&self, patience: Duration) -> Result<()> {
        Ok(self.reads.get_ref().set_read_timeout(Some(patience))?)
    }

    /// Waits until something comes. When nothing does for as long as `patience` allows, `goes_on` says whether to wait on. Nothing
    /// is taken from the line yet, so no message is torn by that.
    pub fn waits(&mut self, mut goes_on: impl FnMut() -> bool) -> Result<()> {
        loop {
            match self.reads.fill_buf() {
                Ok(_) => return Ok(()),
                Err(error) if matches!(error.kind(), ErrorKind::WouldBlock | ErrorKind::TimedOut) && goes_on() => {}
                Err(error) if error.kind() == ErrorKind::Interrupted => {}
                Err(error) => return Err(error.into()),
            }
        }
    }

    /// Another hold of the same line, to end it from elsewhere.
    pub fn line(&self) -> Result<TcpStream> {
        Ok(self.reads.get_ref().try_clone()?)
    }

    /// The next message, of at most `most` bytes; none when the tab has closed the line.
    pub fn next(&mut self, most: u64) -> Result<Option<Vec<u8>>> {
        let mut message = Vec::new();
        loop {
            let mut head = [0; 2];
            self.reads.read_exact(&mut head)?;
            let (is_last, kind) = (head[0] & 0x80 != 0, head[0] & 0x0f);
            ensure!(head[1] & 0x80 != 0, "a browser masks what it sends");
            let size = match head[1] & 0x7f {
                126 => {
                    let mut size = [0; 2];
                    self.reads.read_exact(&mut size)?;
                    u16::from_be_bytes(size).into()
                }
                127 => {
                    let mut size = [0; 8];
                    self.reads.read_exact(&mut size)?;
                    u64::from_be_bytes(size)
                }
                size => size.into(),
            };
            ensure!((message.len() as u64).checked_add(size).is_some_and(|all| all <= most), "a message of {size} bytes");
            let mut mask = [0; 4];
            self.reads.read_exact(&mut mask)?;
            let from = message.len();
            // Read as it comes: what a head says alone takes no room.
            let came = self.reads.by_ref().take(size).read_to_end(&mut message)?;
            ensure!(came as u64 == size, "the line is cut");
            for (byte, mask) in message[from..].iter_mut().zip(mask.iter().cycle()) {
                *byte ^= mask;
            }
            match kind {
                0 | 2 if is_last => return Ok(Some(message)),
                0 | 2 => {}
                8 => return Ok(None),
                // Whether somebody is there, and the answer to that.
                9 | 10 => message.truncate(from),
                _ => bail!("a message of a kind nobody sends"),
            }
        }
    }

    pub fn close(&self) {
        let _ = self.reads.get_ref().shutdown(std::net::Shutdown::Both);
    }
}

impl Sends {
    pub fn say(&mut self, message: &[u8]) -> Result<()> {
        let mut head = vec![0x82];
        match message.len() {
            size @ 0..=125 => head.push(size as u8),
            size @ 126..=65535 => {
                head.push(126);
                head.extend((size as u16).to_be_bytes());
            }
            size => {
                head.push(127);
                head.extend((size as u64).to_be_bytes());
            }
        }
        head.extend_from_slice(message);
        self.0.write_all(&head).context("the line to the tab is cut")
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn begins() -> (std::net::SocketAddr, std::sync::mpsc::Receiver<Socket>, tempfile::TempDir) {
        let folder = tempfile::tempdir().unwrap();
        std::fs::write(folder.path().join("visit.html"), "page").unwrap();
        std::fs::write(folder.path().join("key"), "secret").unwrap();
        let (lines, came) = std::sync::mpsc::sync_channel(WAITING);
        let pieces: Pieces = Arc::new(|part, at| if at < 100 { Ok(vec![part as u8, at as u8]) } else { bail!("there is no such piece") });
        let hub = Hub { page: folder.path().to_owned(), lines, pieces: Mutex::new(Some(("abc".to_owned(), pieces))) };
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let at = listener.local_addr().unwrap();
        serve(listener, Arc::new(hub));
        (at, came, folder)
    }

    fn asked(at: std::net::SocketAddr, path: &str) -> String {
        let mut stream = TcpStream::connect(at).unwrap();
        write!(stream, "GET {path} HTTP/1.1\r\nhost: x\r\n\r\n").unwrap();
        stream.shutdown(std::net::Shutdown::Write).unwrap();
        let mut said = Vec::new();
        stream.read_to_end(&mut said).unwrap();
        String::from_utf8_lossy(&said).into_owned()
    }

    #[test]
    fn it_gives_the_page_and_the_pieces_of_this_visit_and_nothing_else() {
        let (at, _came, _folder) = begins();
        assert!(asked(at, "/").ends_with("\r\n\r\npage"));
        assert!(asked(at, "/piece/abc/1/2/1").ends_with("\r\n\r\n\u{2}\0\0\0\u{1}\u{2}"));
        // The ones after it come with it, as far as there are any; and never more than so many.
        assert!(asked(at, "/piece/abc/1/2/3").ends_with("\r\n\r\n\u{2}\0\0\0\u{1}\u{2}\u{2}\0\0\0\u{1}\u{3}\u{2}\0\0\0\u{1}\u{4}"));
        assert!(asked(at, "/piece/abc/1/98/9").ends_with("\r\n\r\n\u{2}\0\0\0\u{1}b\u{2}\0\0\0\u{1}c"));
        assert!(asked(at, "/piece/abc/1/0/4000000000").contains(&format!("content-length: {}\r\n", 6 * PIECES)));
        for bad in ["/key", "/../visit.html", "/piece/abd/1/2/1", "/piece/abc/1", "/piece/abc/1/2", "/piece/abc/1/100/1", "/piece/abc/1/4294967296/1", "//etc/passwd", "/.html", "/nothing.js", "/line"] {
            assert!(asked(at, bad).starts_with("HTTP/1.1 404"), "{bad}");
        }
    }

    #[test]
    fn a_line_carries_messages_of_every_size_also_in_parts() {
        let (at, came, _folder) = begins();
        let mut tab = TcpStream::connect(at).unwrap();
        // The key and the answer to it are those of RFC 6455.
        write!(tab, "GET /line HTTP/1.1\r\nSec-WebSocket-Key: dGhlIHNhbXBsZSBub25jZQ==\r\n\r\n").unwrap();
        let mut here = came.recv().unwrap();
        let mut said = [0; 129];
        tab.read_exact(&mut said).unwrap();
        assert!(String::from_utf8_lossy(&said).ends_with("s3pPLMBiTxaQ9kYGzzhZRbK+xOo=\r\n\r\n"), "{}", String::from_utf8_lossy(&said));
        let frame = |kind: u8, holds: &[u8]| {
            let mut made = vec![kind, 0x80 | 127];
            made.extend((holds.len() as u64).to_be_bytes());
            made.extend([1, 2, 3, 4]);
            made.extend(holds.iter().zip([1u8, 2, 3, 4].iter().cycle()).map(|(byte, mask)| byte ^ mask));
            made
        };
        tab.write_all(&[frame(0x02, &[7; 70_000]), frame(0x89, b"there?"), frame(0x80, &[8; 3]), frame(0x82, b"")].concat()).unwrap();
        assert_eq!(here.next(70_009).unwrap().unwrap(), [vec![7; 70_000], vec![8; 3]].concat());
        assert_eq!(here.next(0).unwrap().unwrap(), b"");
        for size in [0, 125, 126, 65_535, 65_536] {
            here.sends().unwrap().say(&vec![9; size]).unwrap();
            let mut came = vec![0; size + if size > 65_535 { 10 } else if size > 125 { 4 } else { 2 }];
            tab.read_exact(&mut came).unwrap();
            assert_eq!(came.iter().filter(|byte| **byte == 9).count(), size);
        }
        tab.write_all(&frame(0x88, b"")).unwrap();
        assert!(here.next(0).unwrap().is_none());
    }

    #[test]
    fn a_line_that_is_silent_is_waited_for_as_long_as_there_is_a_reason() {
        let (at, came, _folder) = begins();
        let mut tab = TcpStream::connect(at).unwrap();
        write!(tab, "GET /line HTTP/1.1\r\nSec-WebSocket-Key: x\r\n\r\n").unwrap();
        let mut here = came.recv().unwrap();
        here.patience(Duration::from_millis(30)).unwrap();
        let mut left = 3;
        assert!(here.waits(|| { left -= 1; left > 0 }).is_err());
        assert_eq!(left, 0);
        let says = std::thread::spawn(move || {
            std::thread::sleep(Duration::from_millis(200));
            tab.write_all(&[0x82, 0x81, 0, 0, 0, 0, 5]).unwrap();
            tab
        });
        here.waits(|| true).unwrap();
        assert_eq!(here.next(9).unwrap().unwrap(), [5]);
        // One that is closed is not waited for, whatever the reason.
        drop(says.join().unwrap());
        assert!(here.waits(|| true).is_err() || here.next(9).is_err());
    }

    #[test]
    fn a_message_says_how_long_it_is_and_gets_no_room_for_more() {
        for (first, second) in [(None, 100u64), (Some(1u8), u64::MAX), (Some(1), 99)] {
            let (at, came, _folder) = begins();
            let mut tab = TcpStream::connect(at).unwrap();
            write!(tab, "GET /line HTTP/1.1\r\nSec-WebSocket-Key: x\r\n\r\n").unwrap();
            let mut here = came.recv().unwrap();
            if let Some(byte) = first {
                tab.write_all(&[0x02, 0x81, 0, 0, 0, 0, byte]).unwrap();
            }
            tab.write_all(&[&[0x82, 0xff][..], &second.to_be_bytes(), &[0; 4]].concat()).unwrap();
            assert!(here.next(99).is_err());
        }
    }
}
