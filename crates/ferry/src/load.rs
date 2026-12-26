//! Loading: a machine's parts become sealed pieces in packs, and only those the place does not have yet are sent.

use std::collections::{HashMap, HashSet};
use std::sync::mpsc::{Receiver, SyncSender, sync_channel};
use std::sync::{Arc, Mutex, PoisonError};
use std::thread::JoinHandle;

use anyhow::{Context as _, Error, Result, anyhow};
use ferry_bill::{
    Bill, First, Key, Name, PIECE, PackRef, PageAt, Part, PartKind, Place, Row, first_to_bytes, press, press_hard,
};
use ferry_store::{Store, digest};
use rayon::prelude::*;

/// How much is read, hashed and pressed at once.
const BATCH: usize = 512 * PIECE;
/// A pack is closed once it is this large.
const PACK: usize = 8 << 20;
/// How many packs are sent at once.
const SENDERS: usize = 6;

/// How much was loaded.
#[derive(Clone, Copy, Debug, Default, serde::Serialize)]
pub struct Loaded {
    /// Bytes in pieces that are not all zeros.
    pub held: u64,
    /// Bytes of those that the place did not have.
    pub new: u64,
    /// Bytes that were sent for them.
    pub sent: u64,
    /// Bytes a page fetches before the machine goes on in it, the bill aside; 0 when that could not be learned.
    pub first: u64,
}

pub struct Loader {
    key: Key,
    known: HashMap<Name, Place>,
    packs: Vec<PackRef>,
    pack: Vec<u8>,
    sending: Option<SyncSender<(String, Vec<u8>)>>,
    senders: Vec<JoinHandle<()>>,
    failed: Arc<Mutex<Option<Error>>>,
    loaded: Loaded,
}

impl Loader {
    /// A loader that sends to `store`, where the pieces of `before` are already.
    pub fn new(store: Arc<Store>, key: Key, before: Option<&Bill>) -> Self {
        let mut known = HashMap::new();
        for row in before.iter().flat_map(|bill| &bill.parts).flat_map(|part| &part.rows) {
            known.insert(row.name, row.place);
        }
        let (sending, waiting) = sync_channel(2);
        let waiting = Arc::new(Mutex::new(waiting));
        let failed = Arc::new(Mutex::new(None));
        let senders = (0..SENDERS)
            .map(|_| {
                let (store, waiting, failed) = (Arc::clone(&store), Arc::clone(&waiting), Arc::clone(&failed));
                std::thread::spawn(move || send(&store, &waiting, &failed))
            })
            .collect();
        Self {
            key,
            known,
            packs: before.map(|bill| bill.head.packs.clone()).unwrap_or_default(),
            pack: Vec::with_capacity(PACK + 2 * PIECE),
            sending: Some(sending),
            senders,
            failed,
            loaded: Loaded::default(),
        }
    }

    /// Loads one part of `size` bytes, which `read` reads from any whole piece on.
    pub fn part(
        &mut self,
        kind: PartKind,
        name: &str,
        size: u64,
        mut read: impl FnMut(u64, &mut [u8]) -> Result<()>,
    ) -> Result<Part> {
        let mut rows = Vec::new();
        let mut buffer = vec![0; BATCH.min(usize::try_from(size)?)];
        for at in (0..size).step_by(BATCH) {
            let batch = &mut buffer[..BATCH.min(usize::try_from(size - at)?)];
            read(at, batch)?;
            let names: Vec<Option<Name>> = batch
                .par_chunks(PIECE)
                .map(|piece| holds_something(piece).then(|| self.key.name(piece)))
                .collect();
            let piece = |index: usize| &batch[index * PIECE..batch.len().min((index + 1) * PIECE)];
            let mut twice = HashSet::new();
            let new: Vec<(usize, Name)> = names
                .iter()
                .enumerate()
                .filter_map(|(index, name)| Some((index, (*name)?)))
                .inspect(|(index, _)| self.loaded.held += piece(*index).len() as u64)
                .filter(|(_, name)| !self.known.contains_key(name) && twice.insert(*name))
                .collect();
            let sealed: Vec<Vec<u8>> = new
                .par_iter()
                .map(|(index, _)| self.key.seal(press(piece(*index))))
                .collect();
            for ((index, name), sealed) in new.iter().zip(&sealed) {
                self.loaded.new += piece(*index).len() as u64;
                let place = self.put(sealed)?;
                self.known.insert(*name, place);
            }
            let first = u32::try_from(at / PIECE as u64)?;
            rows.extend(names.iter().zip(first..).filter_map(|(name, at)| {
                let name = (*name)?;
                Some(Row { at, name, place: self.known[&name] })
            }));
        }
        Ok(Part { kind, name: name.to_owned(), size, rows })
    }

    /// Has the pages a machine needs first sent once more, in a file of their own.
    pub fn first(&mut self, pages: &[(PageAt, &[u8])]) -> Result<First> {
        let bytes = first_to_bytes(pages);
        let sealed = self.key.seal(press_hard(&bytes));
        let pack = PackRef { digest: digest(&sealed), size: sealed.len() as u64 };
        if self.loaded.first == 0 {
            self.loaded.first = pack.size;
        }
        self.send(pack.digest.clone(), sealed)?;
        let name = format!("{:?}", self.key.name(&bytes));
        Ok(First { pack, name, pages: u32::try_from(pages.len())? })
    }

    /// Puts one sealed piece into the open pack.
    fn put(&mut self, sealed: &[u8]) -> Result<Place> {
        let place = Place {
            pack: u32::try_from(self.packs.len())?,
            from: u32::try_from(self.pack.len())?,
            len: u32::try_from(sealed.len())?,
        };
        self.pack.extend_from_slice(sealed);
        if self.pack.len() >= PACK {
            self.close()?;
        }
        Ok(place)
    }

    /// Closes the open pack and has it sent.
    fn close(&mut self) -> Result<()> {
        if self.pack.is_empty() {
            return Ok(());
        }
        let pack = std::mem::replace(&mut self.pack, Vec::with_capacity(PACK + 2 * PIECE));
        let name = digest(&pack);
        self.packs.push(PackRef { digest: name.clone(), size: pack.len() as u64 });
        self.send(name, pack)
    }

    fn send(&mut self, name: String, file: Vec<u8>) -> Result<()> {
        self.loaded.sent += file.len() as u64;
        let sending = self.sending.as_ref().context("the loader is finished")?;
        sending
            .send((name, file))
            .map_err(|_| self.why().unwrap_or_else(|| anyhow!("the packs are not sent")))
    }

    fn why(&self) -> Option<Error> {
        self.failed.lock().unwrap_or_else(PoisonError::into_inner).take()
    }

    /// Waits until everything is sent, and leaves out of the bill the packs that hold nothing of it any more. Answers
    /// the packs, which the parts' places name from now on.
    pub fn finish(mut self, parts: &mut [Part]) -> Result<(Vec<PackRef>, Loaded)> {
        self.close()?;
        self.sending = None;
        for sender in std::mem::take(&mut self.senders) {
            sender.join().map_err(|_| anyhow!("a thread that sends has died"))?;
        }
        if let Some(why) = self.why() {
            return Err(why.context("the machine is not sent whole"));
        }
        let used: HashSet<u32> =
            parts.iter().flat_map(|part| &part.rows).map(|row| row.place.pack).collect();
        let mut moved = HashMap::new();
        let mut packs = Vec::with_capacity(used.len());
        for (index, pack) in (0u32..).zip(std::mem::take(&mut self.packs)) {
            if used.contains(&index) {
                moved.insert(index, u32::try_from(packs.len())?);
                packs.push(pack);
            }
        }
        for row in parts.iter_mut().flat_map(|part| &mut part.rows) {
            row.place.pack = moved[&row.place.pack];
        }
        Ok((packs, self.loaded))
    }
}

fn holds_something(piece: &[u8]) -> bool {
    // Eight bytes at a time: most of a machine's memory and disk is zeros.
    let (before, words, after) = {
        // SAFETY: any eight bytes are a u64.
        unsafe { piece.align_to::<u64>() }
    };
    words.iter().any(|word| *word != 0) || before.iter().chain(after).any(|byte| *byte != 0)
}

fn send(
    store: &Store,
    waiting: &Mutex<Receiver<(String, Vec<u8>)>>,
    failed: &Mutex<Option<Error>>,
) {
    loop {
        let next = waiting.lock().unwrap_or_else(PoisonError::into_inner).recv();
        let Ok((name, pack)) = next else {
            return;
        };
        if let Err(error) = store.keep_pack(&name, &pack) {
            failed.lock().unwrap_or_else(PoisonError::into_inner).get_or_insert(error);
            return;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::unload::{Target, bring};
    use ferry_bill::Head;

    fn random(size: usize, mut seed: u64) -> Vec<u8> {
        (0..size)
            .map(|_| {
                seed ^= seed << 13;
                seed ^= seed >> 7;
                seed ^= seed << 17;
                seed as u8
            })
            .collect()
    }

    fn load(store: &Arc<Store>, key: &Key, data: &[u8], before: Option<&Bill>) -> (Bill, Loaded) {
        let mut loader = Loader::new(Arc::clone(store), key.clone(), before);
        let part = loader
            .part(PartKind::Memory, "", data.len() as u64, |at, into| {
                let at = at as usize;
                into.copy_from_slice(&data[at..at + into.len()]);
                Ok(())
            })
            .unwrap();
        let mut parts = vec![part];
        let (packs, loaded) = loader.finish(&mut parts).unwrap();
        (Bill { head: Head { packs, ..Head::default() }, parts }, loaded)
    }

    fn unloaded(store: &Store, key: &Key, bill: &Bill) -> Vec<u8> {
        let part = &bill.parts[0];
        let into = Mutex::new(vec![0; part.size as usize]);
        let lay = |at: u64, piece: &[u8]| {
            into.lock().unwrap()[at as usize..at as usize + piece.len()].copy_from_slice(piece);
            Ok(())
        };
        bring(store, key, bill, &[Target { part, lay: &lay }], &|_| {}).unwrap();
        into.into_inner().unwrap()
    }

    #[test]
    fn what_is_loaded_comes_out_the_same_and_the_next_push_sends_only_what_changed() {
        let folder = tempfile::tempdir().unwrap();
        let store = Arc::new(Store::at(folder.path().to_str().unwrap()).unwrap());
        let key = Key::fresh();
        // Something, a stretch of zeros, the same piece twice, and an end that is no whole piece.
        let mut data = random(40 << 20, 7);
        data[3 << 20..20 << 20].fill(0);
        data.copy_within(0..PIECE, 30 << 20);
        data.truncate((40 << 20) - 1234);
        let (bill, loaded) = load(&store, &key, &data, None);
        let bill = Bill::open(&key, &bill.seal(&key)).unwrap();
        assert_eq!(unloaded(&store, &key, &bill), data);
        assert_eq!(loaded.held, (23 << 20) - 1234);
        assert_eq!(loaded.new, loaded.held - PIECE as u64);

        data[25 << 20] ^= 1;
        let (next, loaded) = load(&store, &key, &data, Some(&bill));
        assert_eq!(loaded.new, PIECE as u64);
        assert_eq!(unloaded(&store, &key, &next), data);
        assert_eq!(unloaded(&store, &key, &bill)[25 << 20], data[25 << 20] ^ 1, "the push before is still whole");

        data.fill(0);
        let (empty, loaded) = load(&store, &key, &data, Some(&next));
        assert_eq!((loaded.new, empty.head.packs.len()), (0, 0), "a bill names no pack it does not need");
        assert_eq!(unloaded(&store, &key, &empty), data);
    }

    #[test]
    fn a_push_whose_packs_are_not_kept_makes_no_bill() {
        let folder = tempfile::tempdir().unwrap();
        // Where the packs would lie there is a file: none of them can be kept.
        std::fs::write(folder.path().join("packs"), "").unwrap();
        let store = Arc::new(Store::at(folder.path().to_str().unwrap()).unwrap());
        let mut loader = Loader::new(store, Key::fresh(), None);
        let data = random(1 << 20, 5);
        let read = |at: u64, into: &mut [u8]| {
            into.copy_from_slice(&data[at as usize..at as usize + into.len()]);
            Ok(())
        };
        let part = loader.part(PartKind::Memory, "", data.len() as u64, read).unwrap();
        assert!(loader.finish(&mut [part]).is_err());
    }

    #[test]
    fn a_damaged_pack_is_noticed() {
        let folder = tempfile::tempdir().unwrap();
        let store = Arc::new(Store::at(folder.path().to_str().unwrap()).unwrap());
        let key = Key::fresh();
        let (bill, _) = load(&store, &key, &random(1 << 20, 9), None);
        let pack = folder.path().join("packs").join(&bill.head.packs[0].digest);
        let mut bytes = std::fs::read(&pack).unwrap();
        let middle = bytes.len() / 2;
        bytes[middle] ^= 1;
        std::fs::write(&pack, bytes).unwrap();
        let lay = |_: u64, _: &[u8]| Ok(());
        let error = bring(&store, &key, &bill, &[Target { part: &bill.parts[0], lay: &lay }], &|_| {}).unwrap_err();
        assert!(format!("{error:#}").contains("changed since"), "{error:#}");
    }
}
