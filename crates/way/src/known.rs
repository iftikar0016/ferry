//! What virtax knows of the connections of a machine: above all, under which public address and port each of them began. It is
//! kept in maps of the kernel's, which are pinned (`worker/network/src/network.rs`). When a machine is stopped and started,
//! virtax forgets all of it at once, since another machine may have its address by then. After a visit it is the same machine,
//! so ferry notes this before and gives it back after. Else the machine's answers would leave under an address that nobody
//! outside knows, and whoever only waits for one would wait for ever.

use std::net::Ipv4Addr;
use std::path::{Path, PathBuf};

use anyhow::{Context as _, Result};
use aya::Pod;
use aya::maps::{HashMap, Map, MapData, MapError};

/// Where virtax pins its maps: in folders that are called after it, one for the worker, one for the ingress node when that is
/// on the same server, and one for what they share. And those of the maps that hold connections.
const PINS: &str = "/sys/fs/bpf";
const OURS: &str = "virtax";
const MAPS: [&str; 7] =
    ["VIRTAX_FLOWS", "VIRTAX_ANSWERS", "VIRTAX_OPENED", "VIRTAX_LEFT", "VIRTAX_DIRECTLY", "VIRTAX_BY_NODES", "VIRTAX_ENTERED"];
/// A connection's key begins with the machine's address (`FlowKey` in `worker/network/maps`).
const KEY: usize = 16;
use super::ONLY_NEW;

/// The connections of one machine, by the map each entry is from.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Known(Vec<(PathBuf, [u8; KEY], Vec<u8>)>);

fn maps() -> Vec<PathBuf> {
    fn within(folder: &Path, depth: u32, into: &mut Vec<PathBuf>) {
        for entry in std::fs::read_dir(folder).into_iter().flatten().flatten() {
            let path = entry.path();
            if path.is_dir() {
                if depth > 0 {
                    within(&path, depth - 1, into);
                }
            } else if entry.file_name().to_str().is_some_and(|name| MAPS.contains(&name)) {
                into.push(path);
            }
        }
    }
    let mut all = Vec::new();
    for entry in std::fs::read_dir(PINS).into_iter().flatten().flatten() {
        if entry.file_name().to_str().is_some_and(|name| name.starts_with(OURS)) {
            within(&entry.path(), 2, &mut all);
        }
    }
    all.sort();
    all
}

/// Does something with a map whose values are bytes, so many as it says.
macro_rules! with_map {
    ($path:expr, $map:ident => $does:expr) => {{
        let data = MapData::from_pin($path).with_context(|| format!("{} does not open", $path.display()))?;
        match data.info()?.value_size() {
            1 => with_map!(@one data, 1, $map => $does),
            4 => with_map!(@one data, 4, $map => $does),
            8 => with_map!(@one data, 8, $map => $does),
            16 => with_map!(@one data, 16, $map => $does),
            size => anyhow::bail!("{} holds values of {size} bytes, which this ferry does not know", $path.display()),
        }
    }};
    (@one $data:ident, $size:literal, $map:ident => $does:expr) => {{
        #[allow(unused_mut)]
        let mut $map: HashMap<_, [u8; KEY], [u8; $size]> = Map::LruHashMap($data).try_into()?;
        $does
    }};
}

fn noted<V: Pod + AsRef<[u8]>>(map: &HashMap<MapData, [u8; KEY], V>, machine: [u8; 4]) -> Result<Vec<([u8; KEY], Vec<u8>)>> {
    let mut found = Vec::new();
    for key in map.keys() {
        match key {
            // One that is forgotten while they are read is no loss.
            Err(MapError::KeyNotFound) => {}
            key => {
                let key = key?;
                if key[..4] == machine
                    && let Ok(value) = map.get(&key, 0)
                {
                    found.push((key, value.as_ref().to_vec()));
                }
            }
        }
    }
    Ok(found)
}

fn told<V: Pod + for<'a> TryFrom<&'a [u8]>>(map: &mut HashMap<MapData, [u8; KEY], V>, entries: &[(PathBuf, [u8; KEY], Vec<u8>)]) -> usize {
    let tell = |(_, key, value): &&(PathBuf, [u8; KEY], Vec<u8>)| {
        V::try_from(value.as_slice()).is_ok_and(|value| map.insert(key, value, ONLY_NEW).is_ok())
    };
    entries.iter().filter(tell).count()
}

impl Known {
    /// Notes what virtax knows of the connections of the machine with this address.
    ///
    /// # Errors
    ///
    /// When virtax keeps it in a way ferry does not know.
    pub fn note(machine: Ipv4Addr) -> Result<Self> {
        let mut all = Vec::new();
        for path in maps() {
            let entries = with_map!(&path, map => noted(&map, machine.octets())?);
            all.extend(entries.into_iter().map(|(key, value)| (path.clone(), key, value)));
        }
        Ok(Self(all))
    }

    /// Tells virtax again what it has forgotten since, and answers how many entries that were.
    ///
    /// # Errors
    ///
    /// When one of the maps is not there any more.
    pub fn give_back(&self) -> Result<usize> {
        let mut given = 0;
        for one in self.0.chunk_by(|a, b| a.0 == b.0) {
            let path = &one[0].0;
            given += with_map!(path, map => told(&mut map, one));
        }
        Ok(given)
    }

    /// The connections with ports among them, each once, as the packet programs know them. virtax's key has the machine's address,
    /// the other side's, both ports and the protocol.
    #[must_use]
    pub fn flows(&self) -> Vec<[u8; 12]> {
        let flow = |(_, key, _): &(PathBuf, [u8; KEY], Vec<u8>)| {
            let mut flow = [0; 12];
            flow[..9].copy_from_slice(&key[4..13]);
            (matches!(key[12], super::TCP | super::UDP) && key[8..10] != [0, 0]).then_some(flow)
        };
        self.0.iter().filter_map(flow).collect::<std::collections::BTreeSet<_>>().into_iter().collect()
    }

    /// Takes in what another note has more.
    pub fn and(&mut self, other: Self) {
        for one in other.0 {
            if !self.0.iter().any(|(path, key, _)| (path, key) == (&one.0, &one.1)) {
                self.0.push(one);
            }
        }
        self.0.sort();
    }

    #[must_use]
    pub fn len(&self) -> usize {
        self.0.len()
    }

    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.0.is_empty()
    }

    /// As text, one entry to a line, for a ferry that comes after this one.
    #[must_use]
    pub fn written(&self) -> String {
        let hex = |bytes: &[u8]| bytes.iter().map(|byte| format!("{byte:02x}")).collect::<String>();
        self.0.iter().map(|(path, key, value)| format!("{} {} {}\n", hex(key), hex(value), path.display())).collect()
    }

    /// Reads what [`Known::written`] wrote; lines that are none are left out.
    #[must_use]
    pub fn read(text: &str) -> Self {
        let bytes = |text: &str| -> Option<Vec<u8>> {
            (0..text.len()).step_by(2).map(|at| u8::from_str_radix(text.get(at..at + 2)?, 16).ok()).collect()
        };
        let line = |line: &str| {
            let mut words = line.splitn(3, ' ');
            let (key, value) = (bytes(words.next()?)?, bytes(words.next()?)?);
            Some((PathBuf::from(words.next()?), key.try_into().ok()?, value))
        };
        Self(text.lines().filter_map(line).collect())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn what_was_noted_is_read_again_and_nothing_counts_twice() {
        let one = |key: u8, value: &[u8]| (PathBuf::from("/sys/fs/bpf/virtax-net/VIRTAX_ANSWERS"), [key; KEY], value.to_vec());
        let mut known = Known(vec![one(2, &[1; 8]), one(1, &[0; 8])]);
        known.and(Known(vec![one(2, &[9; 8]), one(3, &[4])]));
        assert_eq!(known.0, [one(1, &[0; 8]), one(2, &[1; 8]), one(3, &[4])]);
        assert_eq!(Known::read(&known.written()), known);
        assert!(Known::read("zz 00 /a\n01 02 /b\n").is_empty());
    }

    #[test]
    fn a_connection_that_several_maps_know_is_one() {
        let key = |protocol| [10, 64, 7, 2, 198, 51, 100, 2, 0x15, 0x38, 0xc9, 0x3a, protocol, 0, 0, 0];
        let one = |map: &str, protocol| (PathBuf::from(map), key(protocol), vec![0; 4]);
        let flows = Known(vec![one("/a", 6), one("/b", 6), one("/a", 1), one("/a", 17)]).flows();
        assert_eq!(flows, [[198, 51, 100, 2, 0x15, 0x38, 0xc9, 0x3a, 6, 0, 0, 0], [198, 51, 100, 2, 0x15, 0x38, 0xc9, 0x3a, 17, 0, 0, 0]]);
    }
}
