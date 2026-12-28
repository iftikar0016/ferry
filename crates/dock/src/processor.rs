//! Whether a machine can go on on this worker's processors.
//!
//! A running machine knows what its processor can do, and uses it: its programs chose their code by it when they
//! started. It can go on only where all of that is there. So the processor is written on the bill when the machine
//! leaves, compared here before anything else is brought, and then tried: a processor of its own is made with KVM and
//! given the machine's state, without running it. What KVM does not take there it would not take from virtax either.

use std::collections::BTreeMap;

use anyhow::{Context as _, Result};
use ferry_bill::{CpuidLeaf, Processor as Shown};
use kvm_bindings::{
    CpuId, KVM_MAX_CPUID_ENTRIES, Msrs, kvm_cpuid_entry2, kvm_debugregs, kvm_lapic_state,
    kvm_mp_state, kvm_msr_entry, kvm_regs, kvm_sregs, kvm_userspace_memory_region, kvm_vcpu_events, kvm_xcrs, kvm_xsave,
};
use kvm_ioctls::{Cap, Kvm, VcpuFd, VmFd};

use crate::state::{Processor, State};

const TSC: u32 = 0x10;
const TSC_DEADLINE: u32 = 0x6e0;
/// The most a processor's clock may differ before KVM has to scale it, in millionths.
const TOLERATED: u64 = 250;

/// What a register of CPUID says, and what it takes for a machine to go on that was shown it.
enum Says {
    /// Each of these bits is something the processor can do: it has to be here as well.
    Can(u32),
    /// Numbers, by their lowest bit and how many bits they have: here it may be no less.
    Up(&'static [(u32, u32, &'static str)]),
}
use Says::{Can, Up};

/// The registers of CPUID that say what a processor can do, and which of their bits a machine is shown as the host
/// has them.
const FEATURES: &[(u32, u32, usize, Says)] = &[
    (1, 0, 2, Can(!(1 << 31 | 1 << 24 | 1 << 27))),
    (1, 0, 3, Can(!(1 << 28 | 1 << 9))),
    (6, 0, 0, Can(u32::MAX)),
    (6, 0, 2, Can(u32::MAX)),
    (7, 0, 1, Can(u32::MAX)),
    (7, 0, 2, Can(!(1 << 4))),
    (7, 0, 3, Can(u32::MAX)),
    (7, 1, 0, Can(u32::MAX)),
    (7, 1, 1, Can(u32::MAX)),
    (7, 1, 2, Can(u32::MAX)),
    (7, 1, 3, Can(u32::MAX)),
    (7, 2, 3, Can(u32::MAX)),
    (0xa, 0, 0, Up(&[(0, 8, "version of the performance counters"), (8, 8, "performance counters")])),
    (0xa, 0, 3, Up(&[(0, 5, "fixed performance counters")])),
    (0xd, 0, 0, Can(u32::MAX)),
    (0xd, 0, 3, Can(u32::MAX)),
    (0xd, 1, 0, Can(u32::MAX)),
    (0xd, 1, 2, Can(u32::MAX)),
    (0xd, 1, 3, Can(u32::MAX)),
    // What KVM itself does for a machine that asks it.
    (0x4000_0001, 0, 0, Can(u32::MAX)),
    (0x8000_0001, 0, 2, Can(u32::MAX)),
    (0x8000_0001, 0, 3, Can(u32::MAX)),
    (0x8000_0007, 0, 3, Can(u32::MAX)),
    (0x8000_0008, 0, 0, Up(&[(0, 8, "bits of memory addresses")])),
    (0x8000_0008, 0, 1, Can(u32::MAX)),
    (0x8000_000a, 0, 3, Can(u32::MAX)),
    (0x8000_001f, 0, 0, Can(u32::MAX)),
    (0x8000_0021, 0, 0, Can(u32::MAX)),
    (0x8000_0021, 0, 2, Can(u32::MAX)),
    (0x8000_0022, 0, 0, Can(u32::MAX)),
    (0x8000_0022, 0, 1, Up(&[(0, 4, "performance counters")])),
];

/// Leaves of which nothing more has to be here than `FEATURES` says: the rest of them is a name, the size of a cache, where
/// the processor sits, or is set by the monitor or by the machine itself.
const NO_MATTER: &[u32] = &[
    0, 1, 2, 4, 5, 6, 7, 0xa, 0xb, 0x15, 0x16, 0x1f, 0x4000_0000, 0x4000_0001, 0x8000_0000, 0x8000_0001, 0x8000_0002, 0x8000_0003,
    0x8000_0004, 0x8000_0005, 0x8000_0006, 0x8000_0007, 0x8000_0008, 0x8000_000a, 0x8000_0019, 0x8000_001a, 0x8000_001d,
    0x8000_001e, 0x8000_001f, 0x8000_0021, 0x8000_0022, 0x8000_0026,
];

/// The leaf that says where each part of the vector registers lies when they are saved. It is not the same everywhere: AMD puts
/// some parts elsewhere than Intel.
const LIES: u32 = 0xd;

/// What the bits a machine may miss are called: leaf, index, register, bit.
const CALLED: &[(u32, u32, usize, u32, &str)] = &[
    (1, 0, 2, 5, "vmx"), (1, 0, 2, 12, "fma"), (1, 0, 2, 17, "pcid"), (1, 0, 2, 21, "x2apic"),
    (1, 0, 2, 22, "movbe"), (1, 0, 2, 25, "aes"), (1, 0, 2, 28, "avx"), (1, 0, 2, 29, "f16c"),
    (1, 0, 2, 30, "rdrand"), (1, 0, 3, 27, "ss"),
    (7, 0, 1, 0, "fsgsbase"), (7, 0, 1, 1, "tsc_adjust"), (7, 0, 1, 3, "bmi1"), (7, 0, 1, 4, "hle"),
    (7, 0, 1, 5, "avx2"), (7, 0, 1, 6, "fdp_excptn_only"), (7, 0, 1, 7, "smep"), (7, 0, 1, 8, "bmi2"),
    (7, 0, 1, 9, "erms"), (7, 0, 1, 10, "invpcid"), (7, 0, 1, 11, "rtm"), (7, 0, 1, 13, "zero_fcs_fds"),
    (7, 0, 1, 16, "avx512f"), (7, 0, 1, 17, "avx512dq"), (7, 0, 1, 18, "rdseed"), (7, 0, 1, 19, "adx"),
    (7, 0, 1, 20, "smap"), (7, 0, 1, 21, "avx512ifma"), (7, 0, 1, 23, "clflushopt"), (7, 0, 1, 24, "clwb"),
    (7, 0, 1, 28, "avx512cd"), (7, 0, 1, 29, "sha_ni"), (7, 0, 1, 30, "avx512bw"), (7, 0, 1, 31, "avx512vl"),
    (7, 0, 2, 1, "avx512vbmi"), (7, 0, 2, 2, "umip"), (7, 0, 2, 3, "pku"), (7, 0, 2, 6, "avx512_vbmi2"),
    (7, 0, 2, 7, "shstk"), (7, 0, 2, 8, "gfni"), (7, 0, 2, 9, "vaes"), (7, 0, 2, 10, "vpclmulqdq"),
    (7, 0, 2, 11, "avx512_vnni"), (7, 0, 2, 12, "avx512_bitalg"), (7, 0, 2, 14, "avx512_vpopcntdq"),
    (7, 0, 2, 16, "la57"), (7, 0, 2, 22, "rdpid"),
    (7, 0, 3, 4, "fsrm"), (7, 0, 3, 10, "md_clear"), (7, 0, 3, 14, "serialize"), (7, 0, 3, 20, "ibt"),
    (7, 0, 3, 22, "amx_bf16"), (7, 0, 3, 23, "avx512_fp16"), (7, 0, 3, 24, "amx_tile"), (7, 0, 3, 25, "amx_int8"),
    (7, 0, 3, 26, "spec_ctrl"), (7, 0, 3, 27, "stibp"), (7, 0, 3, 28, "flush_l1d"),
    (7, 0, 3, 29, "arch_capabilities"), (7, 0, 3, 31, "ssbd"),
    (7, 1, 0, 4, "avx_vnni"), (7, 1, 0, 5, "avx512_bf16"),
    (0xd, 0, 0, 2, "xsave of avx"), (0xd, 0, 0, 5, "xsave of avx-512 masks"),
    (0xd, 0, 0, 6, "xsave of avx-512"), (0xd, 0, 0, 7, "xsave of avx-512, upper registers"),
    (0xd, 0, 0, 9, "xsave of pku"),
    (0xd, 1, 0, 0, "xsaveopt"), (0xd, 1, 0, 1, "xsavec"), (0xd, 1, 0, 2, "xgetbv1"), (0xd, 1, 0, 3, "xsaves"),
    (0x8000_0001, 0, 2, 2, "svm"), (0x8000_0001, 0, 2, 5, "abm"), (0x8000_0001, 0, 2, 6, "sse4a"),
    (0x8000_0001, 0, 2, 8, "3dnowprefetch"), (0x8000_0001, 0, 3, 26, "pdpe1gb"), (0x8000_0001, 0, 3, 27, "rdtscp"),
    (0x8000_0008, 0, 1, 0, "clzero"), (0x8000_0008, 0, 1, 2, "xsaveerptr"), (0x8000_0008, 0, 1, 9, "wbnoinvd"),
    (0x8000_0008, 0, 1, 12, "ibpb"), (0x8000_0008, 0, 1, 14, "ibrs"), (0x8000_0008, 0, 1, 15, "stibp (amd)"),
    (0x8000_0008, 0, 1, 24, "ssbd (amd)"), (7, 0, 3, 8, "avx512_vp2intersect"), (0x8000_0008, 0, 1, 17, "stibp that is always on"),
    (0x8000_0008, 0, 1, 20, "word that an old mode of segments is absent (efer_lmsle_mbz), which virtax asks for as well"),
    (0x8000_0008, 0, 1, 28, "psfd"), (0x8000_0008, 0, 1, 30, "ibpb that clears return addresses (ibpb_ret)"),
    (7, 1, 3, 4, "avx_vnni_int8"), (7, 1, 3, 5, "avx_ne_convert"), (7, 1, 3, 14, "prefetchi"), (7, 1, 3, 19, "avx10"),
    (0xd, 1, 0, 4, "xfd"), (0x4000_0001, 0, 0, 11, "kvm's way to wake other processors (pv_send_ipi)"),
    (0x8000_0007, 0, 3, 8, "a clock that never changes its pace (invariant tsc)"),
];

fn called(leaf: u32, index: u32, register: usize, bit: u32) -> String {
    CALLED
        .iter()
        .find(|known| (known.0, known.1, known.2, known.3) == (leaf, index, register, bit))
        .map_or_else(
            || format!("cpuid {leaf:#x}.{index} {} bit {bit}", ["eax", "ebx", "ecx", "edx"][register]),
            |known| known.4.to_owned(),
        )
}

/// The kernel's structure in `bytes`.
fn raw<T>(bytes: &[u8], what: &str) -> Result<T> {
    anyhow::ensure!(
        bytes.len() == size_of::<T>(),
        "the machine's {what} takes {} bytes, and this ferry knows {}",
        bytes.len(),
        size_of::<T>()
    );
    // SAFETY: the size is right, and every T used here is one of the kernel's structures of plain numbers.
    Ok(unsafe { bytes.as_ptr().cast::<T>().read_unaligned() })
}

fn entries(processor: &Processor) -> Result<Vec<kvm_cpuid_entry2>> {
    processor.cpuid.iter().map(|entry| raw(entry, "CPUID")).collect()
}

fn leaves(entries: &[kvm_cpuid_entry2]) -> Vec<CpuidLeaf> {
    entries
        .iter()
        .map(|entry| CpuidLeaf(entry.function, entry.index, [entry.eax, entry.ebx, entry.ecx, entry.edx]))
        .collect()
}

fn vendor(leaves: &[CpuidLeaf]) -> String {
    let Some(CpuidLeaf(_, _, [_, b, c, d])) = leaves.iter().find(|leaf| leaf.0 == 0) else {
        return String::new();
    };
    String::from_utf8_lossy(&[b.to_le_bytes(), d.to_le_bytes(), c.to_le_bytes()].concat()).into_owned()
}

fn signature(leaves: &[CpuidLeaf]) -> u32 {
    leaves.iter().find(|leaf| leaf.0 == 1).map_or(0, |leaf| leaf.2[0])
}

/// What this host's processors are called.
fn model() -> String {
    let info = std::fs::read_to_string("/proc/cpuinfo").unwrap_or_default();
    info.lines()
        .find_map(|line| line.strip_prefix("model name")?.split_once(':'))
        .map(|(_, model)| model.trim().to_owned())
        .unwrap_or_default()
}

/// The processor of the machine in `state`, as the machine was shown it, with this host's name for its model.
///
/// # Errors
///
/// When the state's CPUID cannot be read.
pub fn of(state: &State) -> Result<Shown> {
    let first = state.processors.first().context("the state holds no processor")?;
    let leaves = leaves(&entries(first)?);
    Ok(Shown {
        vendor: vendor(&leaves),
        model: model(),
        signature: signature(&leaves),
        tsc_khz: first.tsc_khz,
        msrs: first.msrs.iter().map(|msr| msr.index).collect(),
        leaves,
    })
}

/// The processor this worker can show a machine.
///
/// # Errors
///
/// When KVM is not there.
pub fn here() -> Result<Shown> {
    let kvm = Kvm::new().context("cannot open /dev/kvm")?;
    let leaves = leaves(kvm.get_supported_cpuid(KVM_MAX_CPUID_ENTRIES)?.as_slice());
    let vcpu = kvm.create_vm()?.create_vcpu(0)?;
    Ok(Shown {
        vendor: vendor(&leaves),
        model: model(),
        signature: signature(&leaves),
        tsc_khz: vcpu.get_tsc_khz().unwrap_or(0),
        msrs: kvm.get_msr_index_list()?.as_slice().to_vec(),
        leaves,
    })
}

/// What a machine that was shown `machine` lacks on a worker that has `here`, in words; nothing when it can go on. What this
/// ferry does not know has to be here just as the machine was shown it.
#[must_use]
pub fn lacks(machine: &Shown, here: &Shown) -> Vec<String> {
    if machine.vendor != here.vendor && !crate::is_ready(machine) {
        return vec![format!(
            "a processor made by {}: this worker's are made by {}, and only a machine made ready to travel (`ferry ready`) can change between the two",
            maker(&machine.vendor),
            maker(&here.vendor)
        )];
    }
    let has: BTreeMap<(u32, u32), [u32; 4]> =
        here.leaves.iter().map(|leaf| ((leaf.0, leaf.1), leaf.2)).collect();
    let mut lacks = Vec::new();
    for CpuidLeaf(leaf, index, shown) in &machine.leaves {
        let there = has.get(&(*leaf, *index)).copied().unwrap_or_default();
        for (_, _, register, says) in FEATURES.iter().filter(|known| (known.0, known.1) == (*leaf, *index)) {
            let (shown, there) = (shown[*register], there[*register]);
            match says {
                Can(mask) => {
                    let missing = shown & mask & !there;
                    lacks.extend((0..32).filter(|bit| missing >> bit & 1 == 1).map(|bit| called(*leaf, *index, *register, bit)));
                }
                Up(numbers) => {
                    let of = |all: u32, from: u32, bits: u32| all >> from & ((1 << bits) - 1);
                    lacks.extend(numbers.iter().filter_map(|&(from, bits, what)| {
                        let (shown, there) = (of(shown, from, bits), of(there, from, bits));
                        (shown > there).then(|| format!("{what}: {shown}, and here {there}"))
                    }));
                }
            }
        }
        // Where the parts lie that it has. That a part is not here at all is said above.
        let parts_here = has.get(&(LIES, 0)).map_or(0, |registers| registers[0]);
        let is_part = *leaf == LIES && *index > 1;
        if is_part && 1u32.checked_shl(*index).is_some_and(|part| parts_here & part != 0) && *shown != there {
            lacks.push(format!("its vector registers saved in the same way: part {index} lies elsewhere here"));
        }
        if !is_part && *leaf != LIES && !NO_MATTER.contains(leaf) && *shown != there {
            lacks.push(format!("cpuid {leaf:#x}.{index} as it was shown it: this ferry does not know what that says"));
        }
    }
    lacks
}

/// The processor a machine would be shown by [`Dock::make_ready`](crate::Dock::make_ready) on a worker that has `here`.
#[must_use]
pub fn made_ready(here: &Shown) -> Shown {
    Shown { leaves: here.leaves.iter().filter_map(crate::ready::seen).collect(), ..here.clone() }
}

/// Whether a machine can count time here as fast as where its clock counts at `khz`.
///
/// # Errors
///
/// When KVM is not there.
pub fn counts_at(khz: u32) -> Result<bool> {
    let vcpu = Kvm::new().context("cannot open /dev/kvm")?.create_vm()?.create_vcpu(0)?;
    Ok(khz == 0 || vcpu.get_tsc_khz().unwrap_or(0) == khz || vcpu.set_tsc_khz(khz).is_ok())
}

fn maker(vendor: &str) -> &str {
    match vendor {
        "GenuineIntel" => "Intel",
        "AuthenticAMD" => "AMD",
        other => other,
    }
}

/// What KVM does not take here of a machine's state.
#[derive(Debug, Default)]
pub struct Tried {
    /// What the machine cannot go on without, in words.
    pub refused: Vec<String>,
    /// Registers that say nothing and that KVM does not know here, with what they hold. A newer kernel saves registers for
    /// features that the machine was never shown, such as shadow stacks, and an older one or one of another maker takes them
    /// from nobody, not even as zeros. All the machine was shown is compared before, so it misses nothing without them.
    pub empty: Vec<(u32, u64)>,
}

/// Whether a register holds what it holds in a processor nobody has set up: zero, but for how fast an AMD processor lets the
/// clock of a machine inside this machine go, which is one to one.
fn says_nothing(index: u32, data: u64) -> bool {
    data == 0 || (index, data) == (0xc000_0104, 1 << 32)
}

/// Gives a processor of its own on this worker the state of each of the machine's, and says what KVM does not take of
/// it. Nothing of the machine runs.
///
/// # Errors
///
/// When KVM is not there or the state cannot be read: that says nothing about the machine.
pub fn try_on(state: &State) -> Result<Tried> {
    let kvm = Kvm::new().context("cannot open /dev/kvm")?;
    let vm = kvm.create_vm()?;
    vm.create_irq_chip()?;
    // Some registers name a place in the machine's memory, and KVM takes them only when there is memory there. This is
    // as large as the machine's, holds nothing, and takes no room until something is written to it.
    let _memory = Nothing::under(&vm, state.memory)?;
    let mut all = Tried::default();
    for (id, saved) in state.processors.iter().enumerate() {
        let vcpu = vm.create_vcpu(id as u64)?;
        let one = tried(&kvm, &vcpu, saved)?;
        all.refused.extend(one.refused);
        all.empty.extend(one.empty);
    }
    all.refused.sort();
    all.refused.dedup();
    all.empty.sort_unstable();
    all.empty.dedup();
    Ok(all)
}

/// Memory with nothing in it, for a machine that never runs.
struct Nothing {
    at: *mut libc::c_void,
    size: usize,
}

/// Where the memory below 4 GiB ends, and where the rest goes on, as virtax lays a machine out.
const LOW_END: u64 = 0xc000_0000;
const HIGH: u64 = 1 << 32;

impl Nothing {
    fn under(vm: &VmFd, size: u64) -> Result<Self> {
        let whole = usize::try_from(size)?;
        // SAFETY: a new private mapping, which `drop` takes away once the VM that uses it is gone.
        let at = unsafe {
            libc::mmap(
                std::ptr::null_mut(),
                whole,
                libc::PROT_READ | libc::PROT_WRITE,
                libc::MAP_PRIVATE | libc::MAP_ANONYMOUS | libc::MAP_NORESERVE,
                -1,
                0,
            )
        };
        anyhow::ensure!(at != libc::MAP_FAILED, "no room to try the machine: {}", std::io::Error::last_os_error());
        let memory = Self { at, size: whole };
        let low = size.min(LOW_END);
        for (slot, (guest, offset, size)) in [(0, 0, low), (HIGH, low, size - low)].into_iter().enumerate() {
            if size > 0 {
                let region = kvm_userspace_memory_region {
                    slot: slot as u32,
                    flags: 0,
                    guest_phys_addr: guest,
                    memory_size: size,
                    userspace_addr: at as u64 + offset,
                };
                // SAFETY: the region lies within the mapping, which outlives the VM.
                unsafe { vm.set_user_memory_region(region) }?;
            }
        }
        Ok(memory)
    }
}

impl Drop for Nothing {
    fn drop(&mut self) {
        // SAFETY: the mapping `under` made, with its size.
        unsafe { libc::munmap(self.at, self.size) };
    }
}

fn tried(kvm: &Kvm, vcpu: &VcpuFd, saved: &Processor) -> Result<Tried> {
    let (mut refused, mut empty) = (Vec::new(), Vec::new());
    let mut step = |what: &str, done: Result<(), kvm_ioctls::Error>| {
        if let Err(error) = done {
            refused.push(format!("{what} ({error})"));
        }
    };
    let cpuid = CpuId::from_entries(&entries(saved)?).map_err(|error| anyhow::anyhow!("{error:?}"))?;
    step("its processor as it was shown it", vcpu.set_cpuid2(&cpuid));
    let here = vcpu.get_tsc_khz().unwrap_or(0);
    if saved.tsc_khz != 0 && saved.tsc_khz != here {
        let scaled = vcpu.set_tsc_khz(saved.tsc_khz);
        if scaled.is_err() {
            let away = u64::from(here.abs_diff(saved.tsc_khz)) * 1_000_000 / u64::from(here.max(1));
            step(
                &format!(
                    "its clock, which counts at {:.1} MHz where this worker counts at {:.1} MHz and {}, {away} millionths away where {TOLERATED} are no matter",
                    f64::from(saved.tsc_khz) / 1000.0,
                    f64::from(here) / 1000.0,
                    if kvm.check_extension(Cap::TscControl) { "can scale" } else { "cannot scale" },
                ),
                scaled,
            );
        }
    }
    step("its running state", vcpu.set_mp_state(raw::<kvm_mp_state>(&saved.mp_state, "running state")?));
    step("its registers", vcpu.set_regs(&raw::<kvm_regs>(&saved.regs, "registers")?));
    step("its control registers", vcpu.set_sregs(&raw::<kvm_sregs>(&saved.sregs, "control registers")?));
    let xsave = raw::<kvm_xsave>(&saved.xsave, "vector registers")?;
    // SAFETY: the area is a whole kvm_xsave, the size KVM reads.
    step("its vector registers", unsafe { vcpu.set_xsave(&xsave) });
    step("its extended control registers", vcpu.set_xcrs(&raw::<kvm_xcrs>(&saved.xcrs, "extended control registers")?));
    step("its debug registers", vcpu.set_debug_regs(&raw::<kvm_debugregs>(&saved.debug_regs, "debug registers")?));
    step("its interrupt controller", vcpu.set_lapic(&raw::<kvm_lapic_state>(&saved.lapic, "interrupt controller")?));
    let mut msrs: Vec<(u32, u64)> = saved.msrs.iter().map(|msr| (msr.index, msr.data)).collect();
    msrs.sort_by_key(|(index, _)| match *index {
        TSC => 0,
        TSC_DEADLINE => 2,
        _ => 1,
    });
    for (index, data) in msrs {
        let one = Msrs::from_entries(&[kvm_msr_entry { index, data, ..Default::default() }])
            .map_err(|error| anyhow::anyhow!("{error:?}"))?;
        match vcpu.set_msrs(&one) {
            Ok(1) => {}
            Ok(_) if says_nothing(index, data) => empty.push((index, data)),
            Ok(_) => refused.push(format!("its register {index:#x} with {data:#x} in it")),
            Err(error) => refused.push(format!("its register {index:#x} ({error})")),
        }
    }
    let events = raw::<kvm_vcpu_events>(&saved.events, "pending events")?;
    if let Err(error) = vcpu.set_vcpu_events(&events) {
        refused.push(format!("its pending events ({error})"));
    }
    Ok(Tried { refused, empty })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn shown(vendor: &str, leaves: Vec<CpuidLeaf>) -> Shown {
        Shown { vendor: vendor.into(), leaves, ..Shown::default() }
    }

    #[test]
    fn what_a_machine_lacks_is_named() {
        let machine = shown("GenuineIntel", vec![CpuidLeaf(7, 0, [0, 1 << 16 | 1 << 5, 0, 0])]);
        let older = shown("GenuineIntel", vec![CpuidLeaf(7, 0, [0, 1 << 5, 0, 0])]);
        assert_eq!(lacks(&machine, &older), ["avx512f"]);
        assert_eq!(lacks(&older, &machine), [""; 0]);
        assert_eq!(lacks(&machine, &shown("GenuineIntel", vec![])), ["avx2", "avx512f"]);
    }

    #[test]
    fn what_kvm_does_for_a_machine_has_to_be_here_as_well() {
        let machine = shown("GenuineIntel", vec![CpuidLeaf(0x4000_0001, 0, [1 << 11, 0, 0, 0])]);
        assert!(lacks(&machine, &shown("GenuineIntel", vec![]))[0].contains("pv_send_ipi"));
    }

    #[test]
    fn a_number_may_be_larger_here_and_not_smaller() {
        let with = |bits: u32| shown("GenuineIntel", vec![CpuidLeaf(0x8000_0008, 0, [48 << 8 | bits, 0, 0, 0])]);
        assert_eq!(lacks(&with(52), &with(46)), ["bits of memory addresses: 52, and here 46"]);
        assert!(lacks(&with(46), &with(52)).is_empty());
    }

    #[test]
    fn what_ferry_does_not_know_has_to_be_the_same() {
        let with = |says| shown("GenuineIntel", vec![CpuidLeaf(0x29, 0, [says, 0, 0, 0])]);
        assert!(lacks(&with(6), &with(7))[0].contains("0x29"), "more is no better when nobody knows what it says");
        assert!(lacks(&with(6), &with(6)).is_empty());
        // How many keys for encrypted machines a server has is set in its firmware, and two of the same model differ in it.
        let keys = |says| shown("AuthenticAMD", vec![CpuidLeaf(0x8000_001f, 0, [2, 0, says, says])]);
        assert!(lacks(&keys(509), &keys(15)).is_empty());
        // Of what is known, only what matters is asked for: a cache may be larger, the processor sit elsewhere.
        let cache = |says| shown("GenuineIntel", vec![CpuidLeaf(4, 0, [says; 4]), CpuidLeaf(0xb, 1, [says; 4])]);
        assert!(lacks(&cache(6), &cache(7)).is_empty());
    }

    #[test]
    fn vector_registers_have_to_lie_where_they_did() {
        let with = |parts: u32, at: u32| shown("GenuineIntel", vec![CpuidLeaf(0xd, 0, [parts, 0, 0, 0]), CpuidLeaf(0xd, 9, [8, at, 0, 0])]);
        assert_eq!(lacks(&with(1 << 9, 2688), &with(1 << 9, 2432)).len(), 1);
        assert!(lacks(&with(1 << 9, 2688), &with(1 << 9, 2688)).is_empty());
        assert_eq!(lacks(&with(1 << 9, 2688), &with(0, 2432)), ["xsave of pku"], "said once");
    }

    #[test]
    fn a_machine_made_ready_is_shown_less_and_known_by_it() {
        let name = |part: u32| CpuidLeaf(0x8000_0002 + part, 0, [0x2020_2020; 4]);
        let here = shown("GenuineIntel", vec![CpuidLeaf(7, 0, [2, 1 << 16 | 1 << 9 | 1 << 5, 0, 0]), CpuidLeaf(7, 1, [16, 0, 0, 0]), CpuidLeaf(0x14, 0, [1; 4]), name(0), name(1), name(2)]);
        let ready = made_ready(&here);
        assert!(crate::is_ready(&ready) && !crate::is_ready(&here));
        // Neither AVX-512, which is on few, nor erms, which a cloud may hide on a processor that has it.
        assert_eq!(ready.leaves[0], CpuidLeaf(7, 0, [0, 1 << 5, 0, 0]));
        assert_eq!(ready.leaves.len(), 4, "leaves that it may not see are not shown at all");
        let other = shown("AuthenticAMD", vec![CpuidLeaf(7, 0, [0, 1 << 5, 0, 0])]);
        assert!(lacks(&ready, &other).is_empty() && !lacks(&here, &other).is_empty());
    }

    #[test]
    fn a_processor_of_another_maker_is_refused_whatever_it_can_do() {
        let machine = shown("GenuineIntel", vec![]);
        let refused = lacks(&machine, &shown("AuthenticAMD", vec![]));
        assert!(refused[0].contains("Intel") && refused[0].contains("AMD"), "{refused:?}");
    }

    #[test]
    fn what_the_monitor_or_the_machine_sets_itself_is_not_asked_of_the_worker() {
        let ours = shown("GenuineIntel", vec![CpuidLeaf(1, 0, [0, 0, 1 << 31 | 1 << 24 | 1 << 27, 1 << 28 | 1 << 9])]);
        assert!(lacks(&ours, &shown("GenuineIntel", vec![])).is_empty());
    }

    #[test]
    fn only_a_register_that_holds_nothing_says_nothing() {
        assert!(says_nothing(0x6a0, 0) && says_nothing(0xc000_0104, 1 << 32));
        assert!(!says_nothing(0x6a0, 1) && !says_nothing(0xc000_0104, 1) && !says_nothing(0x174, 1 << 32));
    }

    #[test]
    #[ignore = "needs /dev/kvm"]
    fn a_machine_can_go_on_on_the_worker_it_is_on() {
        let here = here().unwrap();
        assert!(lacks(&here, &here).is_empty());
        assert!(here.tsc_khz > 0 && !here.model.is_empty());
    }
}
