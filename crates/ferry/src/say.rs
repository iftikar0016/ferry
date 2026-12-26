//! What ferry says while it works.

use std::io::{BufRead as _, IsTerminal as _, Write as _};
use std::sync::{Mutex, OnceLock};
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::{Duration, Instant};

use anyhow::{Result, bail};

/// Says when a step was done, for whoever set FERRY_STEPS to see where the time goes.
pub fn step(what: &str) {
    static BEGAN: OnceLock<Option<Instant>> = OnceLock::new();
    if let Some(began) = BEGAN.get_or_init(|| std::env::var_os("FERRY_STEPS").map(|_| Instant::now())) {
        eprintln!("{:7.3} s  {what}", began.elapsed().as_secs_f64());
    }
}

/// Bytes, in words.
pub fn size(bytes: u64) -> String {
    let units = [("GiB", 30), ("MiB", 20), ("KiB", 10)];
    match units.iter().find(|(_, shift)| bytes >> shift > 0) {
        Some((unit, shift)) => {
            let whole = bytes as f64 / (1u64 << shift) as f64;
            if whole < 10.0 { format!("{whole:.1} {unit}") } else { format!("{whole:.0} {unit}") }
        }
        None => format!("{bytes} bytes"),
    }
}

/// A line that shows how far something has come, on a terminal alone.
pub struct Progress {
    what: &'static str,
    of: u64,
    done: AtomicU64,
    said: Mutex<Instant>,
    shows: bool,
}

impl Progress {
    pub fn new(what: &'static str, of: u64) -> Self {
        Self {
            what,
            of,
            done: AtomicU64::new(0),
            said: Mutex::new(Instant::now()),
            shows: std::io::stderr().is_terminal(),
        }
    }

    pub fn add(&self, more: u64) {
        let done = self.done.fetch_add(more, Ordering::Relaxed) + more;
        if !self.shows {
            return;
        }
        if let Ok(mut said) = self.said.try_lock()
            && said.elapsed() > Duration::from_millis(100)
        {
            *said = Instant::now();
            eprint!("\r{} {} of {}\x1b[K", self.what, size(done), size(self.of));
            let _ = std::io::stderr().flush();
        }
    }

    pub fn end(&self) {
        if self.shows {
            eprint!("\r\x1b[K");
        }
    }
}

/// Asks before a machine becomes a link. Without a terminal there is nobody to ask, so `--yes` has to say it.
pub fn may_push(name: &str, yes: bool) -> Result<()> {
    eprintln!("Whoever has this link has {name}: everything in its memory and on its disks, passwords and keys included.");
    agreed("Make the link?", "nothing was pushed", yes)
}

/// Asks before a machine lands of which nobody knows what it was allowed to send.
pub fn may_reach_everything(name: &str, cards: &[&str], yes: bool) -> Result<()> {
    eprintln!(
        "This link was made before Ferry 0.3.7 and does not say what {name} may send to the outside through {}. If there were rules, they are lost: here it may reach everything.",
        cards.join(" and ")
    );
    agreed("Land it all the same?", "nothing was landed", yes)
}

fn agreed(question: &str, refused: &'static str, yes: bool) -> Result<()> {
    if yes {
        return Ok(());
    }
    if !std::io::stdin().is_terminal() {
        bail!("nobody is here to say yes: add --yes if that is what you want");
    }
    eprint!("{question} [y/N] ");
    std::io::stderr().flush()?;
    let mut answer = String::new();
    std::io::stdin().lock().read_line(&mut answer)?;
    match answer.trim().to_lowercase().as_str() {
        "y" | "yes" => Ok(()),
        _ => bail!(refused),
    }
}

#[cfg(test)]
mod tests {
    use super::{may_push, may_reach_everything, size};
    use std::io::IsTerminal as _;

    #[test]
    fn without_somebody_to_ask_a_link_needs_a_yes() {
        assert!(may_push("shop", true).is_ok() && may_reach_everything("shop", &["eth0"], true).is_ok());
        if !std::io::stdin().is_terminal() {
            assert!(may_push("shop", false).is_err());
            assert!(may_reach_everything("shop", &["eth0"], false).is_err());
        }
    }

    #[test]
    fn sizes_are_said_in_the_largest_unit_that_fits() {
        assert_eq!(size(12), "12 bytes");
        assert_eq!(size(64 << 10), "64 KiB");
        assert_eq!(size(3 << 19), "1.5 MiB");
        assert_eq!(size(10 << 30), "10 GiB");
    }
}
