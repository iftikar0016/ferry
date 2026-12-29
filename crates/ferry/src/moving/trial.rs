//! For tests: what goes wrong at a step, on purpose.
//!
//! Where FERRY_TRIAL names a file, and that file says `STEP kill` or `STEP cut SECONDS`, the service of a move is killed when
//! it comes to that step, or its line carries nothing for so long. `STEP run COMMAND` has a shell do something else then, such as
//! end the browser a machine is in. It happens once: the file is removed first. Without
//! the variable nothing here does anything.

use std::process::Command;

use ferry_way::Line;

/// The steps of the old server, in their order, and of the new one. The test goes through all of them.
pub const OLD: [&str; 13] =
    ["old-begun", "old-looks", "old-asked", "old-led", "old-offered", "old-copied", "old-holds", "old-paused", "old-sent", "old-given", "old-gone", "old-told", "old-runs"];
pub const NEW: [&str; 12] =
    ["new-key", "new-reaches", "new-offered", "new-made", "new-placed", "new-came", "new-settled", "new-ready", "new-told", "new-resumed", "new-runs", "new-here"];

/// The steps of a front, when one of its servers asks it something, and when it says that the machine runs there.
pub const FRONT: [&str; 4] = ["front-asked", "front-here", "front-written", "front-sends"];

/// The steps of a visit, in their order.
pub const VISIT: [&str; 24] = [
    "visit-came", "visit-copied", "visit-sent", "visit-paused", "visit-away", "visit-runs", "visit-stays", "visit-ended", "home-looked",
    "home-let-go", "home-stopped", "home-held", "home-filled", "home-last", "home-settled", "home-home", "home-resumed", "home-laid",
    "else-kept", "else-offered", "else-last", "else-ready", "else-gone", "else-stays",
];

/// A command has written down what it wants, and its service is not there yet.
pub const KEPT: [&str; 2] = ["move-kept", "visit-kept"];

/// The move has come to `step`.
pub fn at(step: &str, line: &Line) {
    on(step, &line.device());
}

/// The same, where the line that is to be cut is another device.
pub fn on(step: &str, device: &str) {
    debug_assert!(OLD.contains(&step) || NEW.contains(&step) || FRONT.contains(&step) || VISIT.contains(&step) || KEPT.contains(&step));
    let Some(file) = std::env::var_os("FERRY_TRIAL") else { return };
    let Ok(said) = std::fs::read_to_string(&file) else { return };
    let mut words = said.split_whitespace();
    if words.next() != Some(step) || std::fs::remove_file(&file).is_err() {
        return;
    }
    eprintln!("trial: {}", said.trim());
    if let Some((_, command)) = said.trim().split_once(" run ") {
        let _ = Command::new("sh").args(["-c", command]).status();
        return;
    }
    match (words.next(), words.next().and_then(|seconds| seconds.parse::<u32>().ok())) {
        // SAFETY: a signal to this process itself.
        (Some("kill"), _) => unsafe {
            libc::kill(libc::getpid(), libc::SIGKILL);
        },
        (Some("cut"), Some(seconds)) => {
            let cut = format!("add table netdev ferry_trial; add chain netdev ferry_trial in {{ type filter hook ingress device {device} priority -500; policy drop; }}; add chain netdev ferry_trial out {{ type filter hook egress device {device} priority -500; policy drop; }}");
            let _ = Command::new("nft").arg(cut).status();
            // By somebody else: this ferry may be done before the line is whole again.
            let heals = format!("sleep {seconds}; nft delete table netdev ferry_trial");
            let _ = Command::new("systemd-run").args(["--quiet", "--collect", "sh", "-c", &heals]).status();
        }
        _ => {}
    }
}
