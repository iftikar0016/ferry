//! The dock: where a virtax machine is held still, on its worker, to be read whole or filled.
//!
//! A virtax worker starts no monitor when a machine is wanted: it keeps a few spare ones waiting, each behind a socket,
//! and opens a new connection to one when it needs it. [`Dock`] puts a socket of its own under those paths, for as
//! long as one push or landing takes. The worker then hands *that one* machine to ferry instead of to a monitor: its
//! memory, its disks and, when it carries on from a point, the state of its processors. Every other machine that starts
//! meanwhile is passed on to the monitor that was there. Nothing of virtax is changed, restarted or configured, and
//! when ferry ends, or is killed, the worker goes on with its own monitors.
//!
//! - A machine made from a point is held to be **read**: it never runs, and shares its pages with the point.
//! - An empty machine is held to be **filled**. The cluster then captures it like any other, and that makes an ordinary
//!   point, from which virtax starts the machine with its own monitor.

pub mod arriving;
mod berth;
pub mod blocks;
pub mod follow;
pub mod learn;
pub mod memory;
mod monitor;
pub mod processor;
mod ready;
pub mod state;

/// The messages ferry shares with virtax, generated from `proto/`.
pub(crate) mod proto {
    #![allow(clippy::all, clippy::pedantic)]
    pub mod vmm {
        tonic::include_proto!("virtax.vmm");
        pub mod saved {
            tonic::include_proto!("virtax.vmm.saved");
        }
    }
    pub mod storage {
        tonic::include_proto!("virtax.storage");
    }
    pub mod init {
        tonic::include_proto!("virtax.init");
    }
}

pub use berth::{POST, post};
pub use monitor::{Dock, Filled, GUARD, Held, LOCK, Original, Runs, guard};
pub use ready::{FILTER, is_ready};

/// Where a worker keeps the sockets of its monitors.
pub const MONITORS: &str = "/run/virtax/vmm";
/// Where the monitors keep the files they show machines: since virtax 0.1.24, and before.
const ASSETS: [&str; 2] = ["/var/lib/virtax/vmm-assets", "/run/virtax/assets"];

/// The file of the assets `name`: where it is, or where this worker's monitors look for it.
#[must_use]
pub fn assets_file(name: &str) -> std::path::PathBuf {
    assets_in(&ASSETS.map(std::path::Path::new), name)
}

fn assets_in(folders: &[&std::path::Path; 2], name: &str) -> std::path::PathBuf {
    let file = |folder: &std::path::Path| folder.join("seen").join(format!("{name}.assets"));
    let there = folders.iter().find(|folder| file(folder).exists());
    // The new one is there from the first monitor on that uses it.
    let [new, old] = folders;
    file(there.unwrap_or(if new.exists() { new } else { old }))
}

#[cfg(test)]
mod tests {
    #[test]
    fn assets_are_found_where_the_old_and_the_new_virtax_keep_them() {
        let all = std::env::temp_dir().join(format!("ferry-assets-{}", std::process::id()));
        let (new, old) = (all.join("new"), all.join("old"));
        let find = || super::assets_in(&[&new, &old], "a");
        let (in_new, in_old) = (new.join("seen/a.assets"), old.join("seen/a.assets"));
        std::fs::create_dir_all(old.join("seen")).unwrap();
        assert_eq!(find(), in_old, "an older virtax");
        std::fs::create_dir_all(new.join("seen")).unwrap();
        assert_eq!(find(), in_new, "a newer one looks for it there");
        std::fs::write(&in_old, "").unwrap();
        assert_eq!(find(), in_old, "it is still where the older one left it");
        std::fs::write(&in_new, "").unwrap();
        assert_eq!(find(), in_new);
        std::fs::remove_dir_all(all).unwrap();
    }
}
