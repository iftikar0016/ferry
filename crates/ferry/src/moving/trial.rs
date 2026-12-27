//! For tests: what goes wrong at a step, on purpose.
//!
//! Where FERRY_TRIAL names a file, and that file says `STEP kill` or `STEP cut SECONDS`, the service of a move is killed when
//! it comes to that step, or its line carries nothing for so long. `STEP run COMMAND` has a shell do something else then, such as
//! end the browser a machine is in. It happens once: the file is removed first. Without
//! the variable nothing here does anything.

use std::process::Command;
use std::time::Duration;

use ferry_way::Line;

/// The steps of the old server, in their order, and of the new one. The test goes through all of them.
pub const OLD: [&str; 10] =
    ["old-begun", "old-offered", "old-copied", "old-holds", "old-paused", "old-sent", "old-given", "old-gone", "old-told", "old-runs"];
pub const NEW: [&str; 9] =
    ["new-offered", "new-made", "new-placed", "new-came", "new-settled", "new-ready", "new-told", "new-resumed", "new-runs"];

/// The steps of a visit, in their order.
pub const VISIT: [&str; 19] = [
    "visit-came", "visit-copied", "visit-sent", "visit-paused", "visit-away", "visit-runs", "visit-stays", "home-stopped", "home-held",
    "home-filled", "home-last", "home-settled", "home-home", "home-resumed", "home-laid",
    "else-offered", "else-last", "else-ready", "else-gone",
];

/// The move has come to `step`.
pub fn at(step: &str, line: &Line) {
    debug_assert!(OLD.contains(&step) || NEW.contains(&step) || VISIT.contains(&step));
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
    match (words.next(), words.next().and_then(|seconds| seconds.parse().ok())) {
        // SAFETY: a signal to this process itself.
        (Some("kill"), _) => unsafe {
            libc::kill(libc::getpid(), libc::SIGKILL);
        },
        (Some("cut"), Some(seconds)) => {
            let device = line.device();
            let drops = move |on: bool| {
                let script = if on {
                    format!("add table netdev ferry_trial; add chain netdev ferry_trial in {{ type filter hook ingress device {device} priority -500; policy drop; }}; add chain netdev ferry_trial out {{ type filter hook egress device {device} priority -500; policy drop; }}")
                } else {
                    "delete table netdev ferry_trial".to_owned()
                };
                let _ = Command::new("nft").arg(script).status();
            };
            drops(true);
            std::thread::spawn(move || {
                std::thread::sleep(Duration::from_secs(seconds));
                drops(false);
                eprintln!("trial: the line is whole again");
            });
        }
        _ => {}
    }
}
