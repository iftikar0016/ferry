//! The keys of the links made on this worker, so that the next push of a machine keeps its link.

use std::collections::BTreeMap;
use std::io::Write as _;
use std::os::unix::fs::OpenOptionsExt as _;
use std::path::PathBuf;

use anyhow::{Context as _, Result};
use ferry_bill::{Key, Link};

/// Where they are.
pub fn file() -> PathBuf {
    std::env::var_os("FERRY_LINKS").map_or_else(|| "/var/lib/ferry/links.json".into(), PathBuf::from)
}

fn read() -> Result<BTreeMap<String, String>> {
    match std::fs::read(file()) {
        Ok(bytes) => serde_json::from_slice(&bytes).with_context(|| format!("{} is damaged", file().display())),
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => Ok(BTreeMap::new()),
        Err(error) => Err(error).with_context(|| format!("cannot read {}", file().display())),
    }
}

/// The place without a registry's tag, which a [`ferry_store::Store`] is opened at.
pub fn place(to: &str) -> String {
    Link::new(to, "any", Key::new([0; 32])).map_or_else(|_| to.to_owned(), |link| link.base)
}

/// A machine's name as a link can hold it.
pub fn name_of(name: &str, id: &str) -> String {
    let from = if name.is_empty() { id } else { name };
    from.chars().map(|char| if char.is_ascii_alphanumeric() || char == '-' { char } else { '_' }).collect()
}

fn entry(to: &str, name: &str) -> String {
    if to.starts_with("oci") { to.to_owned() } else { format!("{}#{name}", to.trim_end_matches('/')) }
}

/// The key of the link made before at `to` for `name`.
pub fn kept(to: &str, name: &str) -> Result<Option<Key>> {
    Ok(read()?.get(&entry(to, name)).and_then(|key| Key::read(key)))
}

/// Keeps the key of `link`, readable by root alone.
pub fn keep(to: &str, link: &Link) -> Result<()> {
    let mut links = read()?;
    links.insert(entry(to, &link.name), link.key.written());
    let (path, making) = (file(), file().with_extension("making"));
    if let Some(folder) = path.parent() {
        std::fs::create_dir_all(folder)?;
    }
    let _ = std::fs::remove_file(&making);
    let mut file = std::fs::OpenOptions::new().write(true).create_new(true).mode(0o600).open(&making)?;
    file.write_all(&serde_json::to_vec_pretty(&links)?)?;
    std::fs::rename(making, &path).with_context(|| format!("cannot write {}", path.display()))
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::os::unix::fs::PermissionsExt as _;

    #[test]
    fn the_keys_of_links_are_for_root_alone_and_come_back() {
        let folder = tempfile::tempdir().unwrap();
        // SAFETY: no other test reads or sets this variable.
        unsafe { std::env::set_var("FERRY_LINKS", folder.path().join("links.json")) };
        let link = Link::new("/srv/machines", "shop", Key::fresh()).unwrap();
        keep("/srv/machines", &link).unwrap();
        assert_eq!(std::fs::metadata(file()).unwrap().permissions().mode() & 0o777, 0o600);
        assert_eq!(kept("/srv/machines", "shop").unwrap(), Some(link.key));
        assert_eq!(kept("/srv/machines", "other").unwrap(), None);
    }
}
