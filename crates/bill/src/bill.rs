//! The bill: what a carried machine is, and where each of its pieces lies.

use serde::{Deserialize, Serialize};

use crate::seal::{Damaged, Key, Name, unpress};

const MAGIC: &[u8; 8] = b"ferry-b1";
/// A bill is refused past this size, so that a damaged length never asks for all memory there is.
const MOST: usize = 1 << 30;

/// Everything but the pieces themselves.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Bill {
    /// What can be read without looking at a single piece.
    pub head: Head,
    /// The machine's parts, each with its pieces in order.
    pub parts: Vec<Part>,
}

/// What the machine is and where it came from.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Head {
    /// The ferry that wrote the bill.
    pub ferry: String,
    /// The virtax the machine ran under.
    pub virtax: String,
    /// When its processors stood still, in milliseconds since 1970.
    pub taken: u64,
    /// How many times this machine was pushed under this link: 1 the first time.
    pub push: u32,
    /// The machine.
    pub machine: Machine,
    /// The processor it ran on, as the machine was shown it.
    pub processor: Processor,
    /// The packs the pieces lie in. A [`Place`] names one by its position here.
    pub packs: Vec<PackRef>,
    /// What it needs first, when that could be learned.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub first: Option<First>,
}

/// The file with the pages a machine needs first (see `first.rs`).
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct First {
    /// The file, which lies beside the packs.
    pub pack: PackRef,
    /// The name of what it holds, as the key makes it.
    pub name: String,
    /// How many pages it holds.
    pub pages: u32,
}

/// What a cluster needs to make the machine again.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Machine {
    /// Its name in the cluster it came from.
    pub name: String,
    /// `oci` or `efi`: how it boots, should it ever boot again.
    pub kind: String,
    /// Processors.
    pub cpus: u32,
    /// Memory, in bytes.
    pub memory: u64,
    /// The most processors it may be grown to; 0 when not said.
    pub most_cpus: u32,
    /// The most memory it may be grown to, in bytes; 0 when not said.
    pub most_memory: u64,
    /// Its disks, the boot disk among them.
    pub blocks: Vec<Block>,
    /// Its network cards.
    pub nets: Vec<Net>,
    /// What it runs when it boots, for an `oci` machine.
    pub run: Option<Run>,
}

/// One disk of a machine.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Block {
    /// Its name in the machine, such as `boot`.
    pub name: String,
    /// Its size in bytes.
    pub size: u64,
    /// Where the machine mounts it.
    pub mount_at: Option<String>,
}

/// One network card of a machine.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Net {
    /// Its name in the machine, such as `eth0`.
    pub name: String,
    /// The names it was found by on its network.
    pub names: Vec<String>,
}

/// What a machine runs when it boots.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Run {
    /// The command.
    pub command: Vec<String>,
    /// Its arguments.
    pub args: Vec<String>,
    /// The directory it runs in.
    pub workdir: Option<String>,
    /// The user it runs as.
    pub user: Option<String>,
    /// `stop`, `restart` or `restart-on-failure`.
    pub when_it_ends: Option<String>,
    /// The signal that asks it to end.
    pub stop_signal: Option<String>,
    /// Its variables. Those that came from a secret store of the cluster are only named, in `left`.
    pub env: Vec<(String, String)>,
    /// What stayed behind, in words: secrets by name, guest services.
    pub left: Vec<String>,
}

/// A processor, as a machine was shown it.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Processor {
    /// `GenuineIntel` or `AuthenticAMD`.
    pub vendor: String,
    /// The model's name, as the host says it.
    pub model: String,
    /// Family, model and stepping, as leaf 1 gives them.
    pub signature: u32,
    /// How fast its clock counts, in kHz.
    pub tsc_khz: u32,
    /// Every CPUID leaf the machine was shown.
    pub leaves: Vec<CpuidLeaf>,
    /// The model-specific registers its state carries.
    pub msrs: Vec<u32>,
}

/// One CPUID leaf: function, index, and the four registers.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct CpuidLeaf(pub u32, pub u32, pub [u32; 4]);

/// A pack of sealed pieces.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct PackRef {
    /// The SHA-256 of the file, in hex, which is also its name.
    pub digest: String,
    /// Its size in bytes.
    pub size: u64,
}

/// What a part of a machine is.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum PartKind {
    /// Its memory, from guest address 0 on as the monitor lays it out.
    Memory,
    /// One of its disks.
    Disk,
    /// What its processors and devices held, as virtax saved it.
    State,
    /// The files virtax shows it beside its disks: its init and guest services.
    Assets,
}

/// One part of a machine.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Part {
    /// What it is.
    pub kind: PartKind,
    /// Which one: the disk's name, or the assets' name.
    pub name: String,
    /// Its size in bytes.
    pub size: u64,
    /// Its pieces, in order. What no row names is zeros.
    pub rows: Vec<Row>,
}

/// One piece of a part.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Row {
    /// Which piece of the part it is, counted from 0.
    pub at: u32,
    /// Its name.
    pub name: Name,
    /// Where it lies.
    pub place: Place,
}

/// Where a sealed piece lies.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct Place {
    /// The pack, by its position in [`Head::packs`].
    pub pack: u32,
    /// Where in the pack it begins.
    pub from: u32,
    /// How many bytes it takes there.
    pub len: u32,
}

/// Why a bill cannot be read.
#[derive(Debug, thiserror::Error)]
pub enum BadBill {
    /// The key does not open it.
    #[error("the bill does not open: {0}")]
    Sealed(#[from] Damaged),
    /// It is none, or one of another version.
    #[error("this is not a bill this ferry can read; a newer ferry may have written it")]
    Foreign,
    /// It ends too early or names what is not there.
    #[error("the bill is damaged: {0}")]
    Broken(&'static str),
}

#[derive(Serialize, Deserialize)]
struct PartHead {
    kind: PartKind,
    name: String,
    size: u64,
    rows: u32,
}

#[derive(Serialize, Deserialize)]
struct Whole {
    head: Head,
    parts: Vec<PartHead>,
}

impl Bill {
    /// The part of this kind and name.
    #[must_use]
    pub fn part(&self, kind: PartKind, name: &str) -> Option<&Part> {
        self.parts
            .iter()
            .find(|part| part.kind == kind && part.name == name)
    }

    /// The bill as bytes, not yet sealed.
    ///
    /// # Panics
    ///
    /// Never: a head is always JSON.
    #[must_use]
    pub fn to_bytes(&self) -> Vec<u8> {
        let whole = Whole {
            head: self.head.clone(),
            parts: self
                .parts
                .iter()
                .map(|part| PartHead {
                    kind: part.kind,
                    name: part.name.clone(),
                    size: part.size,
                    rows: u32::try_from(part.rows.len()).expect("a part has fewer pieces"),
                })
                .collect(),
        };
        let json = serde_json::to_vec(&whole).expect("a head is always JSON");
        let mut bytes = MAGIC.to_vec();
        put(&mut bytes, json.len() as u64);
        bytes.extend_from_slice(&json);
        for part in &self.parts {
            let (mut at, mut pack, mut end) = (0, 0, 0);
            for row in &part.rows {
                put(&mut bytes, u64::from(row.at - at));
                put_signed(&mut bytes, i64::from(row.place.pack) - i64::from(pack));
                put_signed(&mut bytes, i64::from(row.place.from) - i64::from(end));
                put(&mut bytes, u64::from(row.place.len));
                bytes.extend_from_slice(&row.name.0);
                (at, pack) = (row.at, row.place.pack);
                end = row.place.from.wrapping_add(row.place.len);
            }
        }
        bytes
    }

    /// The bill in `bytes`.
    ///
    /// # Errors
    ///
    /// When they are none, or it names what cannot be.
    pub fn from_bytes(bytes: &[u8]) -> Result<Self, BadBill> {
        let mut from = Reading(bytes);
        if from.take(MAGIC.len()).ok() != Some(MAGIC.as_slice()) {
            return Err(BadBill::Foreign);
        }
        let size = usize::try_from(from.number()?).map_err(|_| BadBill::Broken("its head"))?;
        let whole: Whole =
            serde_json::from_slice(from.take(size)?).map_err(|_| BadBill::Foreign)?;
        let mut parts = Vec::with_capacity(whole.parts.len());
        for part in whole.parts {
            let pieces = part.size.div_ceil(crate::PIECE as u64);
            let mut rows = Vec::with_capacity((part.rows as usize).min(bytes.len() / 20));
            let (mut at, mut pack, mut end) = (0u32, 0i64, 0i64);
            for first in std::iter::once(true).chain(std::iter::repeat(false)).take(part.rows as usize) {
                let gap = from.number()?;
                if !first && gap == 0 {
                    return Err(BadBill::Broken("a piece is named twice"));
                }
                at = u32::try_from(u64::from(at) + gap)
                    .ok()
                    .filter(|at| u64::from(*at) < pieces)
                    .ok_or(BadBill::Broken("a piece lies past the end of its part"))?;
                pack += from.signed()?;
                let begin = end + from.signed()?;
                let len = from.number()?;
                let place = Place {
                    pack: u32::try_from(pack).map_err(|_| BadBill::Broken("a pack"))?,
                    from: u32::try_from(begin).map_err(|_| BadBill::Broken("a place"))?,
                    len: u32::try_from(len).map_err(|_| BadBill::Broken("a length"))?,
                };
                let held = whole
                    .head
                    .packs
                    .get(place.pack as usize)
                    .ok_or(BadBill::Broken("a piece lies in a pack the bill does not name"))?;
                if u64::from(place.from) + u64::from(place.len) > held.size {
                    return Err(BadBill::Broken("a piece lies past the end of its pack"));
                }
                end = i64::from(place.from) + i64::from(place.len);
                let mut name = [0; 16];
                name.copy_from_slice(from.take(16)?);
                rows.push(Row { at, name: Name(name), place });
            }
            parts.push(Part {
                kind: part.kind,
                name: part.name,
                size: part.size,
                rows,
            });
        }
        match from.0.is_empty() {
            true => Ok(Self { head: whole.head, parts }),
            false => Err(BadBill::Broken("something follows its end")),
        }
    }

    /// The bill as it is kept beside the packs.
    #[cfg(feature = "press")]
    #[must_use]
    pub fn seal(&self, key: &Key) -> Vec<u8> {
        key.seal(crate::press(&self.to_bytes()))
    }

    /// The bill that [`Bill::seal`] sealed.
    ///
    /// # Errors
    ///
    /// When the key does not open it, or it cannot be read.
    pub fn open(key: &Key, sealed: &[u8]) -> Result<Self, BadBill> {
        let pressed = key.open(sealed)?;
        let most = MOST.min(pressed.len().saturating_mul(400) + 4096);
        Self::from_bytes(&unpress(&pressed, most)?)
    }
}

/// Seven bits a byte, the lowest first.
fn put(into: &mut Vec<u8>, mut number: u64) {
    while number > 127 {
        into.push(number as u8 | 128);
        number >>= 7;
    }
    into.push(number as u8);
}

fn put_signed(into: &mut Vec<u8>, number: i64) {
    put(into, ((number << 1) ^ (number >> 63)) as u64);
}

struct Reading<'a>(&'a [u8]);

impl<'a> Reading<'a> {
    fn take(&mut self, count: usize) -> Result<&'a [u8], BadBill> {
        let (taken, rest) = self
            .0
            .split_at_checked(count)
            .ok_or(BadBill::Broken("it ends too early"))?;
        self.0 = rest;
        Ok(taken)
    }

    fn number(&mut self) -> Result<u64, BadBill> {
        let mut number = 0;
        for shift in (0..64).step_by(7) {
            let byte = self.take(1)?[0];
            number |= u64::from(byte & 127) << shift;
            if byte < 128 {
                return Ok(number);
            }
        }
        Err(BadBill::Broken("a number without an end"))
    }

    fn signed(&mut self) -> Result<i64, BadBill> {
        let number = self.number()?;
        Ok((number >> 1) as i64 ^ -((number & 1) as i64))
    }
}

#[cfg(all(test, feature = "press"))]
mod tests {
    use super::*;

    fn bill() -> Bill {
        let row = |at, pack, from, len, name| Row {
            at,
            name: Name([name; 16]),
            place: Place { pack, from, len },
        };
        Bill {
            head: Head {
                ferry: "0.1.0".into(),
                machine: Machine { name: "shop".into(), cpus: 2, memory: 1 << 30, ..Machine::default() },
                packs: vec![
                    PackRef { digest: "aa".into(), size: 1000 },
                    PackRef { digest: "bb".into(), size: 70_000 },
                ],
                ..Head::default()
            },
            parts: vec![
                Part {
                    kind: PartKind::Memory,
                    name: String::new(),
                    size: 1 << 30,
                    rows: vec![
                        row(0, 0, 0, 100, 1),
                        row(1, 0, 100, 900, 2),
                        row(77, 1, 4000, 66_000, 3),
                        row(16_383, 0, 100, 900, 2),
                    ],
                },
                Part { kind: PartKind::Disk, name: "boot".into(), size: 10, rows: vec![row(0, 1, 0, 9, 4)] },
                Part { kind: PartKind::Disk, name: "empty".into(), size: 1 << 40, rows: vec![] },
            ],
        }
    }

    #[test]
    fn a_bill_comes_back_as_it_was() {
        let (bill, key) = (bill(), Key::fresh());
        assert_eq!(Bill::from_bytes(&bill.to_bytes()).unwrap(), bill);
        assert_eq!(Bill::open(&key, &bill.seal(&key)).unwrap(), bill);
        assert!(matches!(Bill::open(&Key::fresh(), &bill.seal(&key)), Err(BadBill::Sealed(_))));
    }

    #[test]
    fn a_bill_cut_short_or_changed_is_an_error_and_never_a_panic() {
        let bytes = bill().to_bytes();
        for end in 0..bytes.len() {
            assert!(Bill::from_bytes(&bytes[..end]).is_err(), "cut at {end}");
        }
        for at in 0..bytes.len() {
            for bit in 0..8 {
                let mut changed = bytes.clone();
                changed[at] ^= 1 << bit;
                let _ = Bill::from_bytes(&changed);
            }
        }
        let mut longer = bytes;
        longer.push(0);
        assert!(Bill::from_bytes(&longer).is_err());
    }

    #[test]
    fn a_piece_out_of_place_is_refused() {
        let refused = |change: fn(&mut Bill)| {
            let mut bill = bill();
            change(&mut bill);
            assert!(matches!(Bill::from_bytes(&bill.to_bytes()), Err(BadBill::Broken(_))));
        };
        refused(|bill| bill.parts[0].rows[3].at = 16_384);
        refused(|bill| bill.parts[0].rows[2].place.pack = 2);
        refused(|bill| bill.parts[0].rows[2].place.len = 66_001);
        refused(|bill| bill.parts[0].rows[1].at = 0);
    }
}
