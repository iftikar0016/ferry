//! A small web server for a folder of carried machines, to try a link on one's own network. Any web server does as
//! well: the folder is plain files.

use std::io::{BufRead as _, BufReader, Read as _, Seek as _, SeekFrom, Write as _};
use std::net::{SocketAddr, TcpListener, TcpStream};
use std::path::{Component, Path, PathBuf};
use std::time::Duration;

use anyhow::{Context as _, Result};

/// What to serve.
#[derive(clap::Args)]
pub struct Serve {
    /// The folder machines were pushed into
    folder: PathBuf,
    /// The address to listen at; this computer alone when left out
    #[arg(long, default_value = "127.0.0.1:7600")]
    listen: SocketAddr,
}

pub fn serve(args: Serve) -> Result<()> {
    let folder = args.folder.canonicalize().with_context(|| format!("there is no {}", args.folder.display()))?;
    let listener = TcpListener::bind(args.listen).with_context(|| format!("cannot listen at {}", args.listen))?;
    eprintln!("{} is at http://{}/", folder.display(), listener.local_addr()?);
    for stream in listener.incoming().flatten() {
        let folder = folder.clone();
        std::thread::spawn(move || {
            let _ = stream.set_read_timeout(Some(Duration::from_secs(120)));
            let _ = stream.set_nodelay(true);
            let _ = talk(&stream, &folder);
        });
    }
    Ok(())
}

fn talk(stream: &TcpStream, folder: &Path) -> std::io::Result<()> {
    let mut lines = BufReader::new(stream.take(u64::MAX));
    loop {
        let mut first = String::new();
        if lines.by_ref().take(8192).read_line(&mut first)? == 0 {
            return Ok(());
        }
        let mut range = None;
        for _ in 0..100 {
            let mut line = String::new();
            lines.by_ref().take(8192).read_line(&mut line)?;
            let line = line.trim_end();
            if line.is_empty() {
                break;
            }
            if let Some((name, value)) = line.split_once(':')
                && name.eq_ignore_ascii_case("range")
            {
                range = asked(value.trim());
            }
        }
        let mut words = first.split(' ');
        let (method, target) = (words.next().unwrap_or_default(), words.next().unwrap_or_default());
        answer(stream, method, file(folder, target).as_deref(), range)?;
    }
}

/// The first and the last byte asked for, as in `bytes=0-99`.
fn asked(range: &str) -> Option<(u64, Option<u64>)> {
    let (from, until) = range.strip_prefix("bytes=")?.split_once('-')?;
    Some((from.parse().ok()?, until.parse().ok()))
}

/// The file `target` names within `folder`, and never one outside it.
fn file(folder: &Path, target: &str) -> Option<PathBuf> {
    let path = target.split(['?', '#']).next()?.trim_start_matches('/');
    let path = Path::new(if path.is_empty() { "index.html" } else { path });
    if !path.components().all(|part| matches!(part, Component::Normal(_))) {
        return None;
    }
    let path = folder.join(path).canonicalize().ok()?;
    (path.starts_with(folder) && path.is_file()).then_some(path)
}

fn answer(
    mut stream: &TcpStream,
    method: &str,
    file: Option<&Path>,
    range: Option<(u64, Option<u64>)>,
) -> std::io::Result<()> {
    let Some((path, mut file)) = file.and_then(|path| Some((path, std::fs::File::open(path).ok()?))) else {
        return stream.write_all(b"HTTP/1.1 404 Not Found\r\ncontent-length: 0\r\n\r\n");
    };
    if !matches!(method, "GET" | "HEAD") {
        return stream.write_all(b"HTTP/1.1 405 Method Not Allowed\r\ncontent-length: 0\r\n\r\n");
    }
    let size = file.metadata()?.len();
    let kind = match path.extension().and_then(|extension| extension.to_str()) {
        Some("html") => "text/html; charset=utf-8",
        Some("js") => "text/javascript",
        Some("css") => "text/css",
        Some("wasm") => "application/wasm",
        _ => "application/octet-stream",
    };
    // A pack never changes, and the page changes with ferry alone. A bill changes with every push.
    let kept = match path.extension().and_then(|extension| extension.to_str()) {
        Some("bill") => "no-cache",
        None => "max-age=31536000, immutable",
        Some(_) => "max-age=600",
    };
    let (status, from, len) = match range {
        Some((from, _)) if from >= size => {
            let head = format!("HTTP/1.1 416 Range Not Satisfiable\r\ncontent-range: bytes */{size}\r\ncontent-length: 0\r\n\r\n");
            return stream.write_all(head.as_bytes());
        }
        Some((from, until)) => {
            let len = until.map_or(size, |until| until.saturating_add(1).min(size)).saturating_sub(from);
            (format!("206 Partial Content\r\ncontent-range: bytes {from}-{}/{size}", from + len.max(1) - 1), from, len)
        }
        None => ("200 OK".to_owned(), 0, size),
    };
    // A page may use memory shared between its workers only when it says it keeps other sites out.
    let head = format!(
        "HTTP/1.1 {status}\r\ncontent-type: {kind}\r\ncontent-length: {len}\r\naccept-ranges: bytes\r\ncache-control: {kept}\r\ncross-origin-opener-policy: same-origin\r\ncross-origin-embedder-policy: require-corp\r\n\r\n"
    );
    stream.write_all(head.as_bytes())?;
    if method == "GET" {
        file.seek(SeekFrom::Start(from))?;
        std::io::copy(&mut file.take(len), &mut stream)?;
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use ferry_store::Store;

    #[test]
    fn nothing_outside_the_folder_is_served() {
        let outer = tempfile::tempdir().unwrap();
        std::fs::write(outer.path().join("secret"), "s").unwrap();
        let folder = outer.path().join("in");
        std::fs::create_dir(&folder).unwrap();
        std::fs::write(folder.join("index.html"), "page").unwrap();
        std::os::unix::fs::symlink(outer.path().join("secret"), folder.join("link")).unwrap();
        let folder = folder.canonicalize().unwrap();
        assert!(file(&folder, "/").is_some());
        assert!(file(&folder, "/index.html?x").is_some());
        for bad in ["/../secret", "/link", "//etc/passwd", "/nothing", "/%2e%2e/secret"] {
            assert!(file(&folder, bad).is_none(), "{bad}");
        }
    }

    #[test]
    fn a_store_reads_what_is_served() {
        let folder = tempfile::tempdir().unwrap();
        let kept = Store::at(folder.path().to_str().unwrap()).unwrap();
        kept.keep_pack("aa", b"0123456789").unwrap();
        kept.keep_bill("shop", b"bill", &[]).unwrap();
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let at = format!("http://{}/", listener.local_addr().unwrap());
        let root = folder.path().canonicalize().unwrap();
        std::thread::spawn(move || {
            for stream in listener.incoming().flatten() {
                let root = root.clone();
                std::thread::spawn(move || talk(&stream, &root));
            }
        });
        let store = Store::at(&at).unwrap();
        assert_eq!(store.read("aa", 3, 4).unwrap(), b"3456");
        assert_eq!(store.read("aa", 0, 10).unwrap(), b"0123456789");
        assert!(store.read("aa", 8, 4).is_err());
        assert_eq!(store.bill("shop").unwrap().unwrap(), b"bill");
        assert!(store.bill("none").unwrap().is_none());
        assert!(store.keep_pack("bb", b"x").is_err());
    }
}
