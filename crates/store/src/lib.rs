//! The places a carried machine is kept in.
//!
//! A place holds *packs*, files named by their SHA-256 that never change, and *bills*, one for each machine, which
//! the next push of that machine replaces. In a folder and on a web server they are plain files:
//!
//! ```text
//! packs/<sha-256>     sealed pieces
//! <name>.bill         the sealed bill of the machine <name>
//! index.html, …       the page that opens a machine in a browser
//! ```
//!
//! In a container registry a machine is an ordinary OCI artifact: its packs are layers, its bill is the config, and
//! the machine's name is the tag, so that a registry keeps, copies and cleans it up like any image.
//!
//! Every call blocks. Many threads may share one [`Store`].

mod registry;
mod web;

use std::fs;
use std::io::{ErrorKind, Read as _, Seek as _, SeekFrom, Write as _};
use std::path::{Path, PathBuf};

use anyhow::{Context as _, Result, bail};
use ferry_bill::PackRef;
use sha2::{Digest as _, Sha256};

/// A place that keeps carried machines.
pub enum Store {
    /// A folder of this computer.
    Folder(PathBuf),
    /// Files on a web server, which can only be read.
    Web(web::Web),
    /// A repository of a container registry.
    Registry(registry::Registry),
}

/// The SHA-256 of `bytes`, in hex: the name of a pack.
#[must_use]
pub fn digest(bytes: &[u8]) -> String {
    hex(&Sha256::digest(bytes))
}

fn hex(bytes: &[u8]) -> String {
    use std::fmt::Write as _;
    bytes.iter().fold(String::new(), |mut text, byte| {
        let _ = write!(text, "{byte:02x}");
        text
    })
}

impl Store {
    /// The place at `base`: the part of a link before its name.
    ///
    /// # Errors
    ///
    /// When it is no address of a kind this ferry knows.
    pub fn at(base: &str) -> Result<Self> {
        Ok(match base.split_once("://") {
            Some(("http" | "https", _)) => Self::Web(web::Web::at(base)),
            Some(("oci", place)) => Self::Registry(registry::Registry::at("https", place)?),
            Some(("oci+http", place)) => Self::Registry(registry::Registry::at("http", place)?),
            Some(("file", path)) => Self::Folder(path.into()),
            Some((other, _)) => bail!("ferry knows no place of the kind {other}://"),
            None => Self::Folder(base.into()),
        })
    }

    /// The sealed bill of the machine `name`; none when there is no such machine here.
    ///
    /// # Errors
    ///
    /// When the place does not answer.
    pub fn bill(&self, name: &str) -> Result<Option<Vec<u8>>> {
        match self {
            Self::Folder(folder) => match fs::read(folder.join(bill_file(name))) {
                Ok(bytes) => Ok(Some(bytes)),
                Err(error) if error.kind() == ErrorKind::NotFound => Ok(None),
                Err(error) => Err(error).with_context(|| format!("cannot read {name} in {}", folder.display())),
            },
            Self::Web(web) => web.file(&bill_file(name)),
            Self::Registry(registry) => registry.bill(name),
        }
    }

    /// `len` bytes of the pack `digest` from `from` on.
    ///
    /// # Errors
    ///
    /// When the place does not have them.
    pub fn read(&self, digest: &str, from: u64, len: u64) -> Result<Vec<u8>> {
        let bytes = match self {
            Self::Folder(folder) => {
                let path = pack_file(folder, digest);
                let read = || -> std::io::Result<Vec<u8>> {
                    let mut file = fs::File::open(&path)?;
                    file.seek(SeekFrom::Start(from))?;
                    let mut bytes = Vec::with_capacity(usize::try_from(len).unwrap_or(0));
                    file.take(len).read_to_end(&mut bytes)?;
                    Ok(bytes)
                };
                read().with_context(|| format!("cannot read {}", path.display()))?
            }
            Self::Web(web) => web.part(&format!("packs/{digest}"), from, len)?,
            Self::Registry(registry) => registry.part(digest, from, len)?,
        };
        if bytes.len() as u64 != len {
            bail!("the pack {digest} is shorter here than its bill says");
        }
        Ok(bytes)
    }

    /// Keeps a pack. One that is here already is left as it is.
    ///
    /// # Errors
    ///
    /// When the place does not take it.
    pub fn keep_pack(&self, digest: &str, bytes: &[u8]) -> Result<()> {
        match self {
            Self::Folder(folder) => {
                let path = pack_file(folder, digest);
                match fs::metadata(&path) {
                    Ok(found) if found.len() == bytes.len() as u64 => Ok(()),
                    _ => write_whole(&path, bytes),
                }
            }
            Self::Web(web) => web.read_only(),
            Self::Registry(registry) => registry.keep_blob(digest, bytes),
        }
    }

    /// Keeps the bill of the machine `name`, in place of the one before it. It is the last thing a push writes: until
    /// then the link leads to the push before, and never to half a machine.
    ///
    /// # Errors
    ///
    /// When the place does not take it.
    pub fn keep_bill(&self, name: &str, sealed: &[u8], packs: &[PackRef]) -> Result<()> {
        match self {
            Self::Folder(folder) => write_whole(&folder.join(bill_file(name)), sealed),
            Self::Web(web) => web.read_only(),
            Self::Registry(registry) => registry.keep_bill(name, sealed, packs),
        }
    }

    /// Keeps a file of the page beside the machines, where a page can be.
    ///
    /// # Errors
    ///
    /// When the place does not take it.
    pub fn keep_page(&self, name: &str, bytes: &[u8]) -> Result<()> {
        match self {
            Self::Folder(folder) => write_whole(&folder.join(name), bytes),
            Self::Web(web) => web.read_only(),
            Self::Registry(_) => Ok(()),
        }
    }
}

fn bill_file(name: &str) -> String {
    format!("{name}.bill")
}

fn pack_file(folder: &Path, digest: &str) -> PathBuf {
    folder.join("packs").join(digest)
}

/// Writes a file so that nobody ever finds half of it.
fn write_whole(path: &Path, bytes: &[u8]) -> Result<()> {
    let folder = path.parent().context("a file lies in a folder")?;
    let write = || -> std::io::Result<()> {
        fs::create_dir_all(folder)?;
        let name = path.file_name().unwrap_or_default().to_string_lossy();
        let making = folder.join(format!(".{name}.{}", std::process::id()));
        let mut file = fs::File::create(&making)?;
        file.write_all(bytes)?;
        file.sync_all()?;
        fs::rename(&making, path)
    };
    write().with_context(|| format!("cannot write {}", path.display()))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_folder_keeps_packs_and_bills() {
        let folder = tempfile::tempdir().unwrap();
        let store = Store::at(folder.path().to_str().unwrap()).unwrap();
        assert!(store.bill("shop").unwrap().is_none());
        let pack = b"sealed pieces".to_vec();
        let name = digest(&pack);
        store.keep_pack(&name, &pack).unwrap();
        store.keep_pack(&name, &pack).unwrap();
        assert_eq!(store.read(&name, 7, 6).unwrap(), b"pieces");
        assert!(store.read(&name, 7, 7).is_err());
        store.keep_bill("shop", b"one", &[]).unwrap();
        store.keep_bill("shop", b"two", &[]).unwrap();
        assert_eq!(store.bill("shop").unwrap().unwrap(), b"two");
    }

    #[test]
    fn whoever_reads_a_bill_while_the_next_is_written_has_the_old_one_whole() {
        let folder = tempfile::tempdir().unwrap();
        let store = Store::at(folder.path().to_str().unwrap()).unwrap();
        store.keep_bill("shop", b"the push before", &[]).unwrap();
        let mut reading = fs::File::open(folder.path().join("shop.bill")).unwrap();
        store.keep_bill("shop", b"the next", &[]).unwrap();
        let mut read = Vec::new();
        reading.read_to_end(&mut read).unwrap();
        assert_eq!(read, b"the push before");
    }

    #[test]
    fn an_unknown_kind_of_place_is_refused() {
        assert!(Store::at("ftp://a.example").is_err());
        assert_eq!(digest(b"abc")[..16], *"ba7816bf8f01cfea");
    }
}
