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
/// Where a worker keeps the files its machines see beside their disks.
pub const ASSETS: &str = "/run/virtax/assets/seen";

/// The file the assets `name` are kept in on a worker.
#[must_use]
pub fn assets_file(name: &str) -> std::path::PathBuf {
    std::path::Path::new(ASSETS).join(format!("{name}.assets"))
}
