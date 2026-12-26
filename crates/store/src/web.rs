//! Files on a web server.

use std::time::Duration;

use anyhow::{Context as _, Result, bail};
use ureq::http::{Response, StatusCode};
use ureq::{Agent, Body};

/// The most a single answer may hold.
const MOST: u64 = 1 << 30;

pub struct Web {
    base: String,
    agent: Agent,
}

/// An HTTP client that hands back every answer, whatever its status. It takes files only as they are: a host that presses
/// them for whoever lets it, as GitHub Pages does, would answer the question for a part with a part of what it pressed.
pub fn agent() -> Agent {
    Agent::config_builder()
        .accept_encoding("identity")
        .http_status_as_error(false)
        .timeout_connect(Some(Duration::from_secs(15)))
        .timeout_recv_response(Some(Duration::from_secs(60)))
        .max_idle_connections_per_host(16)
        .user_agent("ferry")
        .build()
        .into()
}

/// Tries `ask` again after a broken connection or an answer that says to come back later, a few times, each time
/// after a longer pause.
pub fn patiently(
    what: &str,
    mut ask: impl FnMut() -> Result<Response<Body>, ureq::Error>,
) -> Result<Response<Body>> {
    let mut pause = Duration::from_millis(250);
    for _ in 0..5 {
        match ask() {
            Ok(answer)
                if answer.status().is_server_error()
                    || answer.status() == StatusCode::TOO_MANY_REQUESTS => {}
            Ok(answer) => return Ok(answer),
            Err(ureq::Error::Io(_) | ureq::Error::Timeout(_) | ureq::Error::ConnectionFailed) => {}
            Err(error) => return Err(error).with_context(|| format!("cannot reach {what}")),
        }
        std::thread::sleep(pause);
        pause *= 3;
    }
    ask().with_context(|| format!("cannot reach {what}, after several tries"))
}

/// The whole body of an answer.
pub fn body(answer: &mut Response<Body>) -> Result<Vec<u8>, ureq::Error> {
    answer.body_mut().with_config().limit(MOST).read_to_vec()
}

/// A part of a file, however the server takes to being asked for a part. An answer that breaks off is asked for again.
pub fn part(
    what: &str,
    from: u64,
    len: u64,
    mut ask: impl FnMut(&str) -> Result<Response<Body>>,
) -> Result<Vec<u8>> {
    if len == 0 {
        return Ok(Vec::new());
    }
    let range = format!("bytes={from}-{}", from + len - 1);
    let mut last = None;
    for _ in 0..4 {
        let mut answer = ask(&range)?;
        let status = answer.status();
        let bytes = match body(&mut answer) {
            Ok(bytes) => bytes,
            Err(error) => {
                last = Some(error);
                continue;
            }
        };
        return match status {
            StatusCode::PARTIAL_CONTENT => Ok(bytes),
            StatusCode::OK => {
                let from = usize::try_from(from)?;
                let whole = bytes.get(from..from + usize::try_from(len)?);
                Ok(whole.with_context(|| format!("{what} is shorter than its bill says"))?.to_vec())
            }
            StatusCode::NOT_FOUND => bail!("{what} is not there any more"),
            other => bail!("{what}: the server answers {other}"),
        };
    }
    Err(anyhow::anyhow!("{what} breaks off each time: {last:?}"))
}

impl Web {
    pub fn at(base: &str) -> Self {
        Self {
            base: base.trim_end_matches('/').to_owned(),
            agent: agent(),
        }
    }

    pub fn file(&self, name: &str) -> Result<Option<Vec<u8>>> {
        let url = format!("{}/{name}", self.base);
        let mut answer = patiently(&url, || self.agent.get(&url).call())?;
        match answer.status() {
            StatusCode::OK => Ok(Some(body(&mut answer)?)),
            StatusCode::NOT_FOUND => Ok(None),
            other => bail!("{url}: the server answers {other}"),
        }
    }

    pub fn part(&self, name: &str, from: u64, len: u64) -> Result<Vec<u8>> {
        let url = format!("{}/{name}", self.base);
        part(&url, from, len, |range| {
            patiently(&url, || self.agent.get(&url).header("range", range).call())
        })
    }

    pub fn read_only(&self) -> Result<()> {
        bail!(
            "{} is a web server, which ferry only reads. Push into a folder and put its files there",
            self.base
        )
    }
}

#[cfg(test)]
mod tests {
    use std::io::{BufRead as _, BufReader, Write as _};
    use std::net::{TcpListener, TcpStream};

    use super::Web;

    /// Answers one request as GitHub Pages does: whoever takes gzip gets a part of the pressed file.
    fn answer(mut stream: TcpStream) -> std::io::Result<()> {
        let mut presses = false;
        for line in BufReader::new(stream.try_clone()?).lines() {
            let line = line?.to_ascii_lowercase();
            if line.is_empty() {
                break;
            }
            presses |= line.starts_with("accept-encoding") && line.contains("gzip");
        }
        let pressed = if presses { "content-encoding: gzip\r\n" } else { "" };
        write!(stream, "HTTP/1.1 206 Partial Content\r\n{pressed}content-length: 4\r\nconnection: close\r\n\r\n2345")
    }

    #[test]
    fn a_part_is_a_part_of_the_file_as_it_is() -> anyhow::Result<()> {
        let host = TcpListener::bind("127.0.0.1:0")?;
        let base = format!("http://{}", host.local_addr()?);
        std::thread::spawn(move || host.incoming().flatten().try_for_each(answer));
        assert_eq!(Web::at(&base).part("pack", 2, 4)?, b"2345");
        Ok(())
    }
}
