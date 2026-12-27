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
const CHIPS: u32 = 5;
const CLOCK: u32 = 1;
/// The register that counts a processor's time.
const TSC: u32 = 0x10;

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

/// The state as it is so much later, in a machine that nobody ran meanwhile, but whose time went on: what its processors have
/// counted, and the clock KVM shows it. Its timers are set for a count, and so are due when they were due.
///
/// # Errors
///
/// When it is no state ferry can read.
pub fn later(bytes: &[u8], by: std::time::Duration) -> Result<Vec<u8>> {
    let khz = read(bytes)?.processors[0].tsc_khz;
    let counted = u64::try_from(by.as_nanos() * u128::from(khz) / 1_000_000)?;
    let (head, body) = bytes.split_at(MAGIC.len() + 4);
    let counts = |register: &[u8]| -> Result<Option<Vec<u8>>> {
        let Msr { index, data } = Msr::decode(register)?;
        Ok(Some(if index == TSC { Msr { index, data: data.wrapping_add(counted) }.encode_to_vec() } else { register.to_vec() }))
    };
    let body = each(body, PROCESSORS, &|processor| each(processor, MSRS, &counts).map(Some))?;
    let clock = |clock: &[u8]| -> Result<Option<Vec<u8>>> {
        let (now, rest) = clock.split_first_chunk::<8>().context("the state's clock ends too early")?;
        let now = u64::from_le_bytes(*now).wrapping_add(u64::try_from(by.as_nanos())?);
        Ok(Some([&now.to_le_bytes(), rest].concat()))
    };
    let body = each(&body, CHIPS, &|chips| each(chips, CLOCK, &clock).map(Some))?;
    Ok([head, &body[..]].concat())
}

/// What its first processor has counted.
#[must_use]
pub fn counted(state: &State) -> Option<u64> {
    state.processors.first()?.msrs.iter().find(|msr| msr.index == TSC).map(|msr| msr.data)
}

/// How much time its first processor has not counted, when it stood at `count` that long ago. Nothing when it has counted more.
#[must_use]
pub fn behind(state: &State, count: u64, ago: std::time::Duration) -> std::time::Duration {
    let (Some(now), Some(khz)) = (counted(state), state.processors.first().map(|one| u64::from(one.tsc_khz)).filter(|khz| *khz > 0)) else {
        return std::time::Duration::ZERO;
    };
    let went = u128::from(now.saturating_sub(count)) * 1_000_000 / u128::from(khz);
    ago.saturating_sub(std::time::Duration::from_nanos(u64::try_from(went).unwrap_or(u64::MAX)))
}

/// When the state was saved, by the server's own clock. The kernel notes it beside the clock it shows the machine
/// (`kvm_clock_data`), and says with a flag whether it did.
#[must_use]
pub fn saved_at(state: &State) -> Option<std::time::SystemTime> {
    const REALTIME: u32 = 1 << 2;
    let clock = &state.chips.as_ref()?.clock;
    let flags = u32::from_le_bytes(clock.get(8..12)?.try_into().ok()?);
    let at = u64::from_le_bytes(clock.get(16..24)?.try_into().ok()?);
    (flags & REALTIME != 0).then(|| std::time::UNIX_EPOCH + std::time::Duration::from_nanos(at))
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
    use crate::proto::vmm::saved::Chips;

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
    fn time_goes_on_in_the_count_and_the_clock_and_nowhere_else() {
        let with = |count: u64, clock: u64| {
            let msrs = vec![Msr { index: 0x174, data: 9 }, Msr { index: 0x10, data: count }, Msr { index: 0x6e0, data: 77 }];
            let processor = Processor { msrs, tsc_khz: 2_800_000, ..Processor::default() };
            let chips = Chips { clock: [&clock.to_le_bytes()[..], &[3; 40]].concat(), irqchips: vec![vec![1; 9]] };
            let state = State { cpus: 1, processors: vec![processor], chips: Some(chips), ..State::default() };
            [&MAGIC[..], &VERSION.to_le_bytes(), &state.encode_to_vec()].concat()
        };
        let later = later(&with(5_000, 1_000), std::time::Duration::from_micros(1500)).unwrap();
        assert_eq!(later, with(5_000 + 4_200_000, 1_000 + 1_500_000));
    }

    #[test]
    fn a_state_says_when_it_was_saved_if_the_kernel_noted_it() {
        let with = |flags: u32| {
            let clock = [&7u64.to_le_bytes()[..], &flags.to_le_bytes(), &[0; 4], &1_500_000_000u64.to_le_bytes(), &[0; 24]].concat();
            saved_at(&State { chips: Some(Chips { clock, ..Chips::default() }), ..State::default() })
        };
        assert_eq!(with(14), Some(std::time::UNIX_EPOCH + std::time::Duration::from_millis(1500)));
        assert_eq!((with(2), saved_at(&State::default())), (None, None));
    }

    #[test]
    fn a_processor_that_has_counted_less_than_went_by_is_behind() {
        let seconds = std::time::Duration::from_secs;
        let of = |data| State {
            processors: vec![Processor { msrs: vec![Msr { index: 0x10, data }], tsc_khz: 1_000, ..Processor::default() }],
            ..State::default()
        };
        assert_eq!(behind(&of(9_000_000), 2_000_000, seconds(10)), seconds(3));
        assert_eq!(behind(&of(9_000_000), 2_000_000, seconds(6)), seconds(0));
        assert_eq!(behind(&of(1), 2_000_000, seconds(6)), seconds(6));
        assert_eq!(behind(&State::default(), 0, seconds(6)), seconds(0));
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
