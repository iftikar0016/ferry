//! What virtax keeps of a machine held still beside its memory: its processors and devices.

use anyhow::{Context as _, Result, bail, ensure};
use prost::Message as _;
use prost::encoding::{DecodeContext, WireType, decode_key, decode_varint, encode_varint, skip_field};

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

/// The fields `without` looks into (`proto/saved.proto`).
const PROCESSORS: u32 = 4;
const MSRS: u32 = 9;

/// The state without the registers in `empty` where they hold what stands beside them there. All else stays as virtax wrote
/// it, byte for byte, also what ferry does not know of.
///
/// # Errors
///
/// When it is no state ferry can read.
pub fn without(bytes: &[u8], empty: &[(u32, u64)]) -> Result<Vec<u8>> {
    read(bytes)?;
    let (head, body) = bytes.split_at(MAGIC.len() + 4);
    let kept = |register: &[u8]| -> Result<Option<Vec<u8>>> {
        let Msr { index, data } = Msr::decode(register)?;
        Ok((!empty.contains(&(index, data))).then(|| register.to_vec()))
    };
    let body = each(body, PROCESSORS, &|processor| each(processor, MSRS, &kept).map(Some))?;
    Ok([head, &body[..]].concat())
}

/// A message in which every message under `number` is what `does` makes of it, and gone where that is nothing.
fn each(mut message: &[u8], number: u32, does: &dyn Fn(&[u8]) -> Result<Option<Vec<u8>>>) -> Result<Vec<u8>> {
    let mut made = Vec::with_capacity(message.len());
    while !message.is_empty() {
        let field = message;
        let (found, kind) = decode_key(&mut message)?;
        if found != number || kind != WireType::LengthDelimited {
            skip_field(kind, found, &mut message, DecodeContext::default())?;
            made.extend_from_slice(&field[..field.len() - message.len()]);
            continue;
        }
        let key = &field[..field.len() - message.len()];
        let size = usize::try_from(decode_varint(&mut message)?)?;
        ensure!(size <= message.len(), "the state is damaged");
        let (inner, rest) = message.split_at(size);
        if let Some(inner) = does(inner)? {
            made.extend_from_slice(key);
            encode_varint(inner.len() as u64, &mut made);
            made.extend(inner);
        }
        message = rest;
    }
    Ok(made)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A state with such registers, and in both of its messages a field ferry does not know.
    fn state(registers: &[(u32, u64)]) -> Vec<u8> {
        let msrs = registers.iter().map(|&(index, data)| Msr { index, data }).collect();
        let mut processor = Processor { msrs, tsc_khz: 7, ..Processor::default() }.encode_to_vec();
        processor.extend([0xa2, 6, 2, 8, 9]);
        let front = State { cpus: 1, memory: 1 << 28, ..State::default() }.encode_to_vec();
        let mut state = [&MAGIC[..], &VERSION.to_le_bytes()[..], &front[..]].concat();
        state.push(4 << 3 | 2);
        encode_varint(processor.len() as u64, &mut state);
        state.extend(processor);
        state.extend([0xa8, 6, 5]);
        state
    }

    #[test]
    fn only_empty_registers_are_left_out_and_nothing_else_changes() {
        let all = state(&[(0x10, 5), (0x6a0, 0), (0x6a2, 0), (0x174, 0), (0x6a4, 3), (0xc000_0104, 1 << 32)]);
        assert_eq!(without(&all, &[]).unwrap(), all);
        let empty = [(0x6a0, 0), (0x6a2, 0), (0x6a4, 0), (0x6a5, 0), (0xc000_0104, 1 << 32)];
        assert_eq!(without(&all, &empty).unwrap(), state(&[(0x10, 5), (0x174, 0), (0x6a4, 3)]));
        assert!(without(&all[..all.len() - 1], &empty).is_err());
    }

    #[test]
    fn a_state_of_another_kind_or_version_is_refused() {
        assert!(read(b"something else").is_err());
        assert!(read(b"virtax-s").is_err());
        let refused = read(b"virtax-s\x02\0\0\0").unwrap_err().to_string();
        assert!(refused.contains("version 2"), "{refused}");
        assert!(read(b"virtax-s\x01\0\0\0").is_err(), "no processor");
    }
}
