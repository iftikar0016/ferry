//! Becoming root when a command needs it, so that nobody has to think of sudo, nor of what sudo leaves behind.

use std::os::unix::process::CommandExt as _;
use std::process::Command;

/// What ferry is told by its environment. Everything else stays with whoever called.
const KEPT: &str = "--preserve-env=VIRTAX_API,VIRTAX_API_KEY,FERRY_STEPS,FERRY_LINKS,FERRY_PROVE,FERRY_TRIAL";

pub fn is() -> bool {
    // SAFETY: geteuid only answers.
    unsafe { libc::geteuid() == 0 }
}

/// Starts this very command again through sudo, in place of this process. It comes back only when that fails.
pub fn become_it() -> std::io::Error {
    match std::env::current_exe() {
        Ok(ferry) => Command::new("sudo").arg(KEPT).arg("--").arg(ferry).args(std::env::args_os().skip(1)).exec(),
        Err(error) => error,
    }
}
