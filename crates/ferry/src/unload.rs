//! Unloading: the pieces of a machine are fetched, opened, checked, and laid where they belong.

use std::collections::BTreeMap;
use std::sync::Mutex;
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};

use anyhow::{Context as _, Error, Result};
use ferry_bill::{Bill, Key, Name, PIECE, Part, Place};
use ferry_store::Store;

/// Pieces that lie near each other in a pack are fetched together, up to this many bytes.
const TOGETHER: u64 = 4 << 20;
/// How many bytes between two pieces are rather fetched for nothing than asked around.
const GAP: u64 = 64 << 10;
const FETCHERS: usize = 12;

/// How everything is fetched.
#[derive(Clone, Copy)]
pub struct Pace<'a> {
    fetchers: usize,
    together: u64,
    /// Asked before each stretch: it may take its time.
    turn: &'a (dyn Fn() + Sync),
}

impl<'a> Pace<'a> {
    /// As fast as the line goes.
    pub const ALL: Pace<'static> = Pace { fetchers: FETCHERS, together: TOGETHER, turn: &|| {} };

    /// In small steps, each after its `turn`, so that something more urgent comes through on the same line.
    pub fn beside(turn: &'a (dyn Fn() + Sync)) -> Self {
        Self { fetchers: 4, together: 512 << 10, turn }
    }
}

/// Where the pieces of one part go.
pub struct Target<'a> {
    pub part: &'a Part,
    /// Lays a piece at its place in the part. Called by several threads at once.
    pub lay: &'a (dyn Fn(u64, &[u8]) -> Result<()> + Sync),
}

/// One stretch of a pack, and the pieces in it.
struct Stretch {
    pack: u32,
    from: u64,
    until: u64,
    pieces: Vec<Piece>,
}

struct Piece {
    name: Name,
    place: Place,
    /// Which target, and where in it. One piece may belong to several places.
    to: Vec<(usize, u32)>,
}

fn stretches(targets: &[Target<'_>], together: u64) -> Vec<Stretch> {
    let mut pieces: BTreeMap<(u32, u32), Piece> = BTreeMap::new();
    for (index, target) in targets.iter().enumerate() {
        for row in &target.part.rows {
            pieces
                .entry((row.place.pack, row.place.from))
                .or_insert_with(|| Piece { name: row.name, place: row.place, to: Vec::new() })
                .to
                .push((index, row.at));
        }
    }
    let mut stretches: Vec<Stretch> = Vec::new();
    for piece in pieces.into_values() {
        let (from, until) = (
            u64::from(piece.place.from),
            u64::from(piece.place.from) + u64::from(piece.place.len),
        );
        match stretches.last_mut() {
            Some(last)
                if last.pack == piece.place.pack
                    && from <= last.until + GAP
                    && until - last.from <= together =>
            {
                last.until = last.until.max(until);
                last.pieces.push(piece);
            }
            _ => stretches.push(Stretch { pack: piece.place.pack, from, until, pieces: vec![piece] }),
        }
    }
    stretches
}

/// Brings every piece of `targets` from `store` and lays it, telling `arrived` how many bytes came each time. Answers
/// how many bytes were fetched.
pub fn bring(
    store: &Store,
    key: &Key,
    bill: &Bill,
    targets: &[Target<'_>],
    arrived: &(dyn Fn(u64) + Sync),
) -> Result<u64> {
    bring_at(Pace::ALL, store, key, bill, targets, arrived)
}

/// The same, at this pace.
pub fn bring_at(
    pace: Pace<'_>,
    store: &Store,
    key: &Key,
    bill: &Bill,
    targets: &[Target<'_>],
    arrived: &(dyn Fn(u64) + Sync),
) -> Result<u64> {
    let stretches = stretches(targets, pace.together);
    let next = AtomicUsize::new(0);
    let stop = AtomicBool::new(false);
    let failed: Mutex<Option<Error>> = Mutex::new(None);
    let one = |stretch: &Stretch| -> Result<()> {
        let pack = &bill.head.packs[stretch.pack as usize].digest;
        let bytes = store.read(pack, stretch.from, stretch.until - stretch.from)?;
        for piece in &stretch.pieces {
            let from = usize::try_from(u64::from(piece.place.from) - stretch.from)?;
            let sealed = &bytes[from..from + piece.place.len as usize];
            let plain = key
                .piece(piece.name, sealed)
                .with_context(|| format!("a piece in the pack {pack} is damaged"))?;
            for (target, at) in &piece.to {
                (targets[*target].lay)(u64::from(*at) * PIECE as u64, &plain)?;
            }
        }
        arrived(stretch.until - stretch.from);
        Ok(())
    };
    std::thread::scope(|threads| {
        for _ in 0..pace.fetchers.min(stretches.len()) {
            threads.spawn(|| {
                while !stop.load(Ordering::Relaxed) {
                    (pace.turn)();
                    let Some(stretch) = stretches.get(next.fetch_add(1, Ordering::Relaxed)) else {
                        return;
                    };
                    if let Err(error) = one(stretch) {
                        stop.store(true, Ordering::Relaxed);
                        if let Ok(mut failed) = failed.lock() {
                            failed.get_or_insert(error);
                        }
                        return;
                    }
                }
            });
        }
    });
    match failed.into_inner().ok().flatten() {
        Some(error) => Err(error),
        None => Ok(stretches.iter().map(|stretch| stretch.until - stretch.from).sum()),
    }
}
