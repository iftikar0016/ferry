//! Links: where a carried machine is, its name there, and the key that opens it.

use std::fmt;
use std::str::FromStr;

use crate::Key;

/// A link to a carried machine.
///
/// - `https://example.com/machines/#shop.KEY`: files on a web server, which a browser opens and a cluster lands.
/// - `/srv/ferry#shop.KEY`: the same files in a folder of this computer.
/// - `oci://ghcr.io/me/shop:tuesday#KEY`: a container registry, for clusters alone.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Link {
    /// The place the files are in.
    pub base: String,
    /// The machine's name there.
    pub name: String,
    /// The key.
    pub key: Key,
}

/// Why a text is no link.
#[derive(Debug, thiserror::Error, PartialEq, Eq)]
pub enum BadLink {
    /// It has no `#`.
    #[error("a link ends in # and its key; this one has none")]
    NoKey,
    /// What follows the `#` is no key.
    #[error("the key at the end of the link is not whole: was all of it copied?")]
    BadKey,
    /// A registry link with no tag.
    #[error("a link to a registry names a tag, as in oci://ghcr.io/me/shop:tuesday")]
    NoTag,
    /// The name cannot be one.
    #[error("a machine's name in a link is made of letters, digits, - and _")]
    BadName,
}

/// Whether `name` can name a machine in a link and a file on any system.
fn names(name: &str) -> bool {
    !name.is_empty()
        && name.len() <= 100
        && name
            .bytes()
            .all(|byte| byte.is_ascii_alphanumeric() || byte == b'-' || byte == b'_')
}

impl Link {
    /// The link to the machine `name` at `base`, which `key` opens.
    ///
    /// # Errors
    ///
    /// When the name cannot be one, or a registry's place names no tag.
    pub fn new(base: &str, name: &str, key: Key) -> Result<Self, BadLink> {
        if let Some((place, tag)) = registry(base) {
            return Ok(Self {
                base: place.to_owned(),
                name: tag?.to_owned(),
                key,
            });
        }
        if !names(name) {
            return Err(BadLink::BadName);
        }
        Ok(Self {
            base: base.trim_end_matches('/').to_owned(),
            name: name.to_owned(),
            key,
        })
    }

    /// Whether it is a registry's, which no browser can open.
    #[must_use]
    pub fn is_registry(&self) -> bool {
        self.base.starts_with("oci://") || self.base.starts_with("oci+http://")
    }
}

/// The place without its tag, and the tag, of a registry's address; none for any other place.
fn registry(base: &str) -> Option<(&str, Result<&str, BadLink>)> {
    if !(base.starts_with("oci://") || base.starts_with("oci+http://")) {
        return None;
    }
    let last = base.rfind('/').unwrap_or(0);
    Some(match base[last..].find(':') {
        Some(at) if base.len() > last + at + 1 => (&base[..last + at], Ok(&base[last + at + 1..])),
        _ => (base, Err(BadLink::NoTag)),
    })
}

impl FromStr for Link {
    type Err = BadLink;

    fn from_str(text: &str) -> Result<Self, BadLink> {
        let (base, secret) = text.trim().rsplit_once('#').ok_or(BadLink::NoKey)?;
        let read = |key| Key::read(key).ok_or(BadLink::BadKey);
        match registry(base) {
            Some(_) => Self::new(base, "", read(secret)?),
            None => {
                let (name, key) = secret.split_once('.').ok_or(BadLink::BadKey)?;
                Self::new(base, name, read(key)?)
            }
        }
    }
}

impl fmt::Display for Link {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let key = self.key.written();
        match self.is_registry() {
            true => write!(f, "{}:{}#{key}", self.base, self.name),
            false if self.base.contains("://") => write!(f, "{}/#{}.{key}", self.base, self.name),
            false => write!(f, "{}#{}.{key}", self.base, self.name),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn links_of_every_kind_are_read_back_as_they_were_written() {
        let key = Key::new([5; 32]);
        for (base, name, shown) in [
            ("https://a.example/m/", "shop", "https://a.example/m/#shop."),
            ("http://127.0.0.1:7600", "shop-2", "http://127.0.0.1:7600/#shop-2."),
            ("/srv/ferry", "shop", "/srv/ferry#shop."),
            ("oci://ghcr.io/me/shop:tuesday", "", "oci://ghcr.io/me/shop:tuesday#"),
            ("oci+http://127.0.0.1:5000/shop:1", "", "oci+http://127.0.0.1:5000/shop:1#"),
        ] {
            let link = Link::new(base, name, key.clone()).unwrap();
            let text = link.to_string();
            assert_eq!(text, format!("{shown}{}", key.written()));
            assert_eq!(text.parse::<Link>().unwrap(), link);
        }
    }

    #[test]
    fn a_link_cut_short_says_so() {
        let whole = Link::new("https://a.example", "shop", Key::new([5; 32])).unwrap().to_string();
        assert_eq!(whole[..whole.len() - 1].parse::<Link>(), Err(BadLink::BadKey));
        assert_eq!("https://a.example/".parse::<Link>(), Err(BadLink::NoKey));
        assert_eq!("oci://ghcr.io/me/shop#x".parse::<Link>(), Err(BadLink::BadKey));
        let key = Key::new([5; 32]);
        assert_eq!(Link::new("oci://localhost:5000/shop", "", key.clone()), Err(BadLink::NoTag));
        assert_eq!(Link::new("/srv", "../etc", key), Err(BadLink::BadName));
    }
}
