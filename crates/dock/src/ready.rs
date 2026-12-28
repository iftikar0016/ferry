//! A monitor for a machine that is to travel: virtax's own, started by ferry with a filter (`filter/filter.c`) that
//! shows the machine only what nearly every server has.

use std::fs;
use std::os::unix::process::CommandExt as _;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::time::Duration;

use anyhow::{Context as _, Result, bail};
use ferry_bill::CpuidLeaf;

static CODE: &[u8] = include_bytes!(concat!(env!("OUT_DIR"), "/filter.so"));

/// Where the filter lies for the monitor to load. A monitor that has loaded it does not need the file any more.
pub const FILTER: &str = "/usr/local/lib/ferry-filter.so";
/// The name ferry's monitor has for its socket until it takes a spare one's place.
const OURS: &str = "ferry-monitor";
/// What the filter calls the processor, by which a machine made ready is known again.
const MODEL: &str = "x86-64-v3 (made ready to travel by ferry)";

/// One leaf as KVM hands it out, and as the filter reads it.
#[repr(C)]
struct Leaf {
    function: u32,
    index: u32,
    flags: u32,
    registers: [u32; 4],
    padding: [u32; 3],
}

unsafe extern "C" {
    /// The filter's own rule (`filter/filter.c`): leaves of a leaf what a machine made ready sees, and says whether it sees it.
    fn ferry_seen(leaf: *mut Leaf) -> i32;
}

/// The leaf as a machine made ready is shown it, or nothing where it is not.
pub(crate) fn seen(leaf: &CpuidLeaf) -> Option<CpuidLeaf> {
    let CpuidLeaf(function, index, registers) = *leaf;
    let mut leaf = Leaf { function, index, flags: 0, registers, padding: [0; 3] };
    // SAFETY: it reads and writes this one leaf, which is laid out as in the filter, and nothing else.
    let is_seen = unsafe { ferry_seen(&raw mut leaf) } != 0;
    is_seen.then_some(CpuidLeaf(function, index, leaf.registers))
}

/// Whether a machine that was shown these CPUID leaves was made ready to travel.
#[must_use]
pub fn is_ready(processor: &ferry_bill::Processor) -> bool {
    let leaf = |number| processor.leaves.iter().find(|leaf| leaf.0 == number).map(|leaf| leaf.2);
    let model: Vec<u8> = (0x8000_0002..=0x8000_0004u32)
        .filter_map(leaf)
        .flatten()
        .flat_map(u32::to_le_bytes)
        .take_while(|byte| *byte != 0)
        .collect();
    model == MODEL.as_bytes()
}

/// Starts a monitor as the worker started the one that listens at `beside`, with the filter, and waits until it
/// listens. Answers where.
pub fn monitor(beside: &Path, like: i32) -> Result<PathBuf> {
    let line = fs::read(format!("/proc/{like}/cmdline")).context("the spare monitor is gone")?;
    let mut words = line
        .split(|byte| *byte == 0)
        .filter(|word| !word.is_empty())
        .map(|word| String::from_utf8_lossy(word).into_owned());
    let program = words.next().context("the spare monitor has no name")?;
    let mut words: Vec<String> = words.collect();
    let socket = beside.with_extension(OURS);
    let _ = fs::remove_file(&socket);
    let orders = words
        .iter()
        .position(|word| word == "--orders")
        .context("this virtax starts its monitors in a way ferry does not know")?;
    *words.get_mut(orders + 1).context("the monitor's orders have no place")? = socket.display().to_string();

    if fs::read(FILTER).ok().as_deref() != Some(CODE) {
        let making = format!("{FILTER}.{}", std::process::id());
        fs::write(&making, CODE).with_context(|| format!("cannot write {making}"))?;
        fs::rename(&making, FILTER)?;
    }
    let log = fs::File::create(beside.with_extension("log"))?;
    let mut command = Command::new(program);
    command
        .args(words)
        .env_clear()
        .env("PATH", "/usr/local/sbin:/usr/local/bin:/usr/sbin:/usr/bin:/sbin:/bin")
        .env("VIRTAX_LOG", "info")
        .env("LD_PRELOAD", FILTER)
        .stdin(Stdio::null())
        .stdout(log.try_clone()?)
        .stderr(log);
    // SAFETY: setsid is async-signal-safe and touches no memory.
    unsafe {
        command.pre_exec(|| {
            nix::unistd::setsid()?;
            Ok(())
        });
    }
    let mut child = command.spawn().context("virtax's monitor does not start")?;
    let pid = child.id();
    // The worker takes it for gone only once somebody has asked how it ended.
    std::thread::spawn(move || child.wait());
    // Among the worker's own monitors, so that it lives and ends as they do and not with this terminal.
    let group = fs::read_to_string(format!("/proc/{like}/cgroup")).unwrap_or_default();
    if let Some(path) = group.lines().find_map(|line| line.strip_prefix("0::")) {
        let _ = fs::write(format!("/sys/fs/cgroup{path}/cgroup.procs"), pid.to_string());
    }
    for _ in 0..500 {
        if std::os::unix::net::UnixStream::connect(&socket).is_ok() {
            return Ok(socket);
        }
        std::thread::sleep(Duration::from_millis(10));
    }
    bail!("virtax's monitor does not listen: see {}", beside.with_extension("log").display())
}

#[cfg(test)]
mod tests {
    use super::*;
    use ferry_bill::Processor;

    #[test]
    fn a_machine_made_ready_is_known_by_its_processor() {
        let mut bytes = MODEL.as_bytes().to_vec();
        bytes.resize(48, 0);
        let words: Vec<u32> = bytes.as_chunks::<4>().0.iter().map(|word| u32::from_le_bytes(*word)).collect();
        let leaves = (0..3)
            .map(|part| CpuidLeaf(0x8000_0002 + part, 0, words[part as usize * 4..][..4].try_into().unwrap()))
            .collect();
        let ready = Processor { leaves, ..Processor::default() };
        assert!(is_ready(&ready));
        assert!(!is_ready(&Processor::default()));
    }
}
