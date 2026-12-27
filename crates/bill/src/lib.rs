//! The format of a carried machine.
//!
//! Everything a machine is made of (its memory, its disks, its processors' state, the files virtax shows it) is cut
//! into [pieces](PIECE) of 64 KiB. A piece of zeros is left out. Every other piece is pressed, sealed with the link's
//! [`Key`] and put into a *pack*, a file named by its SHA-256. The [`Bill`] says which piece goes where and where in
//! which pack it lies. It is sealed too, so whoever keeps the files learns only how many there are and how large.
//!
//! The key is never stored: it is the last part of the [`Link`], behind the `#`, which a browser sends to no server.
//!
//! A piece is found by its [`Name`], a hash of what it holds that only the key's owner can compute. The next push of
//! the same machine under the same key finds the pieces that are there already, and sends only the others.

mod bill;
pub mod channel;
mod first;
mod link;
mod seal;

pub use bill::{
    BadBill, Bill, Block, CpuidLeaf, Egress, First, Front, Head, Machine, Net, PackRef, Part, PartKind, Place, Processor,
    Row, Rule, Run,
};
pub use first::{PAGE, PageAt, first_to_bytes, open_first};
pub use link::{BadLink, Link};
pub use seal::{Damaged, Key, Name, unpress};
#[cfg(feature = "press")]
pub use seal::{press, press_hard};

/// The size of a piece, in bytes. The last piece of a part may be shorter.
pub const PIECE: usize = 64 * 1024;

/// The media type of a carried machine in a container registry.
pub const MACHINE_TYPE: &str = "application/vnd.ferry.machine.v1";
/// The media type of a sealed bill in a container registry.
pub const BILL_TYPE: &str = "application/vnd.ferry.bill.v1";
/// The media type of a pack of sealed pieces in a container registry.
pub const PACK_TYPE: &str = "application/vnd.ferry.pack.v1";
