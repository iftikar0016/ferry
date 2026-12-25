//! What virtax keeps of a machine held still beside its memory: its processors and devices.

use anyhow::{Context as _, Result, bail};
use prost::Message as _;

pub use crate::proto::vmm::saved::{Msr, Processor, State};

const MAGIC: &[u8; 8] = b"virtax-s";
/// The version of the state ferry reads, which virtax 0.1.19 and 0.1.20 write.
const VERSION: u32 = 1;

/// Reads a state as virtax saved it.
///
/// # Errors
///
/// When it is none, or one of a version ferry does not know.
pub fn read(bytes: &[u8]) -> Result<State> {
    let rest = bytes.strip_prefix(MAGIC).context("this is not a state virtax saved")?;
    let (version, body) = rest.split_first_chunk::<4>().context("the state ends too early")?;
    let version = u32::from_le_bytes(*version);
    if version != VERSION {
        bail!("the machine was saved in version {version} of virtax's state, and this ferry reads version {VERSION}");
    }
    let state = State::decode(body).context("the state is damaged")?;
    if state.architecture != 0 {
        bail!("this is an arm64 machine; ferry carries x86-64 machines");
    }
    if state.processors.is_empty() {
        bail!("the state holds no processor");
    }
    Ok(state)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_state_of_another_kind_or_version_is_refused() {
        assert!(read(b"something else").is_err());
        assert!(read(b"virtax-s").is_err());
        let refused = read(b"virtax-s\x02\0\0\0").unwrap_err().to_string();
        assert!(refused.contains("version 2"), "{refused}");
        assert!(read(b"virtax-s\x01\0\0\0").is_err(), "no processor");
    }
}
