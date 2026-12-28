//! A berth: the place of one spare monitor, with ferry's socket under its path for a while.
//!
//! The monitor's own socket is moved aside, not closed: a moved socket goes on taking connections under its new name.
//! Both moves are renames over the old name, so that at no moment there is no socket at the path the worker knows.
//!
//! When a worker wants a monitor gone it asks the kernel which process listens on the socket, and ends *that process*.
//! So ferry's sockets are listened on by a process of their own, the [`post`], which does nothing else and may be
//! ended at any time. The worker lets the machine go only when that process is gone, and one that has ended is still there
//! until its parent, ferry, has asked how it ended. So ferry asks at once, whatever else it does. And a socket that still takes
//! connections counts as a monitor that is there, so ferry's is closed as soon as its berth is given up: see [`Berth::take`].

use std::io::Read as _;
use std::os::fd::{AsRawFd as _, OwnedFd};
use std::os::unix::net::UnixListener;
use std::path::{Path, PathBuf};
use std::process::{Child, Command, Stdio};
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};
use std::time::Duration;

use anyhow::{Context as _, Result, ensure};
use nix::sys::signal::{Signal, kill};
use nix::sys::socket::{AddressFamily, SockFlag, SockType, UnixAddr, bind, socket};
use nix::unistd::Pid;
use tokio::sync::oneshot;

/// The argument that makes ferry's own program a [`post`].
pub const POST: &str = "__post";

/// The name a monitor's own socket has while ferry's is under its path. The worker looks at `.sock` alone.
const ASIDE: &str = "ferry-aside";
const MAKING: &str = "ferry-making";

pub struct Berth {
    /// The path the worker knows.
    pub path: PathBuf,
    /// Where the monitor's own socket is meanwhile.
    pub aside: PathBuf,
    post: Arc<Mutex<Child>>,
    left: bool,
    /// Gone with the berth, which is how whoever serves its socket learns that it is to be closed.
    _open: oneshot::Sender<()>,
}

/// Listens on the socket that is this process's standard input, says so, and waits to be ended.
pub fn post() -> ! {
    // SAFETY: plain system calls on this process's own descriptors, with no memory shared.
    unsafe {
        libc::prctl(libc::PR_SET_PDEATHSIG, libc::SIGKILL);
        if libc::listen(0, 128) != 0 {
            libc::_exit(1);
        }
        libc::write(1, b"!".as_ptr().cast(), 1);
        loop {
            libc::pause();
        }
    }
}

fn held(post: &Mutex<Child>) -> MutexGuard<'_, Child> {
    post.lock().unwrap_or_else(PoisonError::into_inner)
}

/// Asks from now on whether `post` has ended, until it has.
fn waited_for(post: Child) -> Arc<Mutex<Child>> {
    let post = Arc::new(Mutex::new(post));
    std::thread::spawn({
        let post = Arc::clone(&post);
        move || {
            while matches!(held(&post).try_wait(), Ok(None)) {
                std::thread::sleep(Duration::from_millis(5));
            }
        }
    });
    post
}

impl Berth {
    /// Puts ferry's socket under `path`, where a spare monitor listens, and the monitor's own aside. The socket is to be
    /// closed when what comes with it ends. It must not be shut down instead: the kernel then calls it ready for ever and
    /// hands out nothing, and tokio asks again and again without a pause.
    pub fn take(path: &Path) -> Result<(Self, UnixListener, oneshot::Receiver<()>)> {
        let (aside, making) = (path.with_extension(ASIDE), path.with_extension(MAKING));
        for old in [&aside, &making] {
            let _ = std::fs::remove_file(old);
        }
        let fd: OwnedFd = socket(AddressFamily::Unix, SockType::Stream, SockFlag::SOCK_CLOEXEC, None)?;
        bind(fd.as_raw_fd(), &UnixAddr::new(&making)?)
            .with_context(|| format!("cannot make a socket at {}", making.display()))?;
        let mut post = Command::new("/proc/self/exe")
            .arg(POST)
            .stdin(Stdio::from(fd.try_clone()?))
            .stdout(Stdio::piped())
            .stderr(Stdio::null())
            .spawn()
            .context("cannot start the process that listens")?;
        let mut said = [0];
        post.stdout
            .take()
            .context("the process that listens says nothing")?
            .read_exact(&mut said)
            .context("the process that listens does not listen")?;
        // Two names for the monitor's socket, then ferry's over the first: the path is never without a socket.
        std::fs::hard_link(path, &aside)
            .with_context(|| format!("cannot put {} aside", path.display()))?;
        std::fs::rename(&making, path)?;
        let listener = UnixListener::from(fd);
        listener.set_nonblocking(true)?;
        let (open, closes) = oneshot::channel();
        Ok((Self { path: path.to_owned(), aside, post: waited_for(post), left: false, _open: open }, listener, closes))
    }

    /// Puts the monitor's own socket back under its path.
    pub fn give_back(&mut self) {
        if !std::mem::replace(&mut self.left, true) {
            let _ = std::fs::rename(&self.aside, &self.path);
        }
    }

    /// Ends the monitor that was here: the worker took its place for used, and does not know it any more.
    pub fn end_monitor(&mut self) {
        if !std::mem::replace(&mut self.left, true) {
            // Killed, not asked: asked to end, it would remove the socket at its path first, which is another's by now.
            if let Some(pid) = listener_of(&self.aside) {
                let _ = kill(pid, Signal::SIGKILL);
            }
            let _ = std::fs::remove_file(&self.aside);
        }
    }

    /// Puts another monitor's socket under this path for good, and ends the one that was here.
    pub fn hand_over(&mut self, monitor: &Path) -> Result<()> {
        self.end_monitor();
        std::fs::rename(monitor, &self.path).context("the machine's own monitor cannot take its place")
    }

    /// The process of the monitor that was here.
    pub fn monitor(&self) -> Option<i32> {
        listener_of(&self.aside).map(Pid::as_raw)
    }

    /// Whether the worker has ended the process that listens here.
    pub fn is_ended(&mut self) -> bool {
        matches!(held(&self.post).try_wait(), Ok(Some(_)))
    }
}

impl Drop for Berth {
    fn drop(&mut self) {
        self.give_back();
        let mut post = held(&self.post);
        let _ = post.kill();
        let _ = post.wait();
    }
}

/// The process that listens on the socket at `path`.
fn listener_of(path: &Path) -> Option<Pid> {
    let stream = std::os::unix::net::UnixStream::connect(path).ok()?;
    let peer = nix::sys::socket::getsockopt(&stream, nix::sys::socket::sockopt::PeerCredentials).ok()?;
    Some(Pid::from_raw(peer.pid()))
}

/// Puts back what a ferry that was killed left aside in `folder`.
pub fn mend(folder: &Path) -> Result<()> {
    let entries = std::fs::read_dir(folder)
        .with_context(|| format!("{} is not there: is this a virtax worker?", folder.display()))?;
    for entry in entries.flatten() {
        let aside = entry.path();
        let extension = aside.extension().and_then(|extension| extension.to_str());
        if extension == Some(MAKING) {
            let _ = std::fs::remove_file(&aside);
        }
        if extension != Some(ASIDE) {
            continue;
        }
        let path = aside.with_extension("sock");
        let answers = |path: &Path| std::os::unix::net::UnixStream::connect(path).is_ok();
        ensure!(!answers(&path), "another ferry is at work on this worker");
        match path.exists() && answers(&aside) {
            // The worker still knows the path, and its monitor still waits.
            true => std::fs::rename(&aside, &path)?,
            // The worker gave the path up long ago: the monitor waits for nobody.
            false => {
                if let Some(pid) = listener_of(&aside) {
                    let _ = kill(pid, Signal::SIGTERM);
                }
                let _ = std::fs::remove_file(&aside);
            }
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    /// As virtax's worker finds out whether a monitor it has ended is gone.
    fn gone(pid: Pid) -> bool {
        kill(pid, None) == Err(nix::errno::Errno::ESRCH)
    }

    #[test]
    fn a_process_that_the_worker_ends_is_gone_at_once() {
        let post = waited_for(Command::new("sleep").arg("60").spawn().unwrap());
        let pid = Pid::from_raw(held(&post).id() as i32);
        assert!(!gone(pid));
        kill(pid, Signal::SIGKILL).unwrap();
        for _ in 0..200 {
            if gone(pid) {
                return;
            }
            std::thread::sleep(Duration::from_millis(10));
        }
        panic!("it is still there");
    }
}
