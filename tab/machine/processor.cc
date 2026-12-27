// The processors: Bochs's, given the state a machine left virtax with. Bochs (bochs.sourceforge.io, LGPL) does the
// work of every instruction; here are its few ties to the rest of a computer, which it finds under Bochs's own names.
#include <algorithm>
#include <cmath>
#include <cstdarg>
#include <cstdio>
#include <cstdlib>
#include <cstring>
#include <map>
#include <string>

// The processor's state is private to Bochs, and there is no other way to put one in place: this file is compiled with
// -fno-access-control.
#define NEED_CPU_REG_SHORTCUTS 1
#include "bochs.h"
#include "cpu/cpu.h"
#include "cpu/apic.h"
#include "cpu/cpuid.h"
#include "cpu/icache.h"
#include "cpu/msr.h"
#include "gui/siminterface.h"
#include "iodev/iodev.h"
#include "param_names.h"
#include "pc_system.h"

// Bochs has macros of these names.
#undef u8
#undef u16
#undef u32
#undef u64
#include "board.h"

using ferry::u16;
using ferry::u32;
using ferry::u64;
using ferry::u8;

// --- what Bochs finds under its own names ---------------------------------------------------------------------------

// The timers first: a processor registers its own as it is made.
bx_pc_system_c bx_pc_system;
BOCHSAPI BX_CPU_C bx_cpu;
BOCHSAPI BX_MEM_C bx_mem;
BOCHSAPI bx_devices_c bx_devices;
static logfunctions plugin_words;
BOCHSAPI logfunctions *pluginlog = &plugin_words;
bx_debug_t bx_dbg;
bool simulate_xapic = true;
Bit32u apic_id_mask = 0xff;

namespace {
/// Every setting Bochs asks for, answered by a parameter of its own kind.
class Settings : public bx_simulator_interface_c {
 public:
  bx_param_num_c *get_param_num(const char *name, bx_param_c *) override {
    static bx_param_num_c one(nullptr, "one", "", "", 0, BX_MAX_BIT64S, 1), width(nullptr, "width", "", "", 0, 64, 46);
    return strcmp(name, BXPN_CPU_MAXPHYADDR) ? &one : &width;
  }
  bx_param_bool_c *get_param_bool(const char *name, bx_param_c *) override {
    static bx_param_bool_c no(nullptr, "no", "", "", 0), yes(nullptr, "yes", "", "", 1);
    return strcmp(name, BXPN_RESET_ON_TRIPLE_FAULT) ? &no : &yes;
  }
  bx_param_string_c *get_param_string(const char *, bx_param_c *) override {
    static bx_param_string_c none(nullptr, "none", "", "", "", 4);
    return &none;
  }
  bx_param_enum_c *get_param_enum(const char *, bx_param_c *) override {
    static const char *choices[] = {"none", nullptr};
    static bx_param_enum_c none(nullptr, "none", "", "", choices, 0, 0);
    return &none;
  }
} settings;

struct InterruptController : bx_ioapic_stub_c {
  void receive_eoi(Bit8u vector) override { ferry::ioapic_finished(vector); }
} interrupt_controller;
}  // namespace
BOCHSAPI bx_simulator_interface_c *SIM = &settings;

BOCHSAPI_CYGONLY int logfunctions::default_onoff[N_LOGLEV];
logfunctions::logfunctions() : name(nullptr), prefix(nullptr), logio(nullptr) { memset(onoff, 0, sizeof onoff); }
logfunctions::~logfunctions() {}
void logfunctions::put(const char *, const char *) {}
void logfunctions::put(const char *) {}
void logfunctions::ldebug(const char *, ...) {}
void logfunctions::info(const char *, ...) {}
void logfunctions::lwarn(const char *, ...) {}
void logfunctions::error(const char *format, ...) {
  char words[256];
  va_list list;
  va_start(list, format);
  vsnprintf(words, sizeof words, format, list);
  va_end(list);
  host_note(words);
}
static void fails(const char *format, va_list list) {
  char words[256];
  vsnprintf(words, sizeof words, format, list);
  host_failed(words);
}
void logfunctions::panic(const char *format, ...) { va_list list; va_start(list, format); fails(format, list); }
void logfunctions::fatal1(const char *format, ...) { va_list list; va_start(list, format); fails(format, list); }
static logfunctions general;
BOCHSAPI logfunctions *genlog = &general;
logfunctions *siminterface_log = &general;
bx_list_c *root_param = nullptr;
bx_gui_c *bx_gui = nullptr;

bx_devices_c::bx_devices_c() {}
bx_devices_c::~bx_devices_c() {}
Bit32u bx_devices_c::inp(Bit16u port, unsigned size) { return ferry::port_read(port, size); }
void bx_devices_c::outp(Bit16u port, Bit32u value, unsigned size) { ferry::port_write(port, value, size); }

BX_MEMORY_STUB_C::BX_MEMORY_STUB_C() {}
BX_MEMORY_STUB_C::~BX_MEMORY_STUB_C() {}
BX_MEM_C::BX_MEM_C() {}
BX_MEM_C::~BX_MEM_C() {}
Bit64u BX_MEMORY_STUB_C::get_memory_len() { return ~0ull; }
Bit8u *BX_MEM_C::getHostMemAddr(BX_CPU_C *, bx_phy_address at, unsigned way) {
  Bit8u *page = ferry::ram.page(at, way != BX_READ && way != BX_EXECUTE);
  return page ? page + (at & 4095) : nullptr;
}
void BX_MEM_C::readPhysicalPage(BX_CPU_C *, bx_phy_address at, unsigned size, void *into) {
  if (ferry::ram.page(at, false)) return ferry::ram.read(at, into, size);
  if (size > 8) { memset(into, 0xff, size); return; }
  Bit64u value = ferry::board_read(at, size);
  memcpy(into, &value, size);
}
void BX_MEM_C::writePhysicalPage(BX_CPU_C *, bx_phy_address at, unsigned size, void *from) {
  if (ferry::ram.page(at, true)) {
    return ferry::ram.write(at, from, size);
  }
  if (size > 8 || ferry::ram.page(at, false)) return;
  Bit64u value = 0;
  memcpy(&value, from, size);
  ferry::board_write(at, value, size);
}
bool BX_MEM_C::dbg_fetch_mem(BX_CPU_C *, bx_phy_address at, unsigned size, Bit8u *into) {
  ferry::ram.read(at, into, size);
  return true;
}

// --- time -----------------------------------------------------------------------------------------------------------

namespace ferry {
Clock machine_clock;
namespace {
/// How many instructions run between two looks at the clock.
constexpr u32 LOOK = 20000;
double host_began, ticks_began;
double until;
u64 ran;

u64 ticks_now() {
  if (!machine_clock.follows) return u64(ticks_began + double(ran) * machine_clock.each);
  return u64(ticks_began + (host_now() - host_began) * machine_clock.khz);
}
}  // namespace

void code_changed(u64 address, u32 size) {
  // Bochs looks at the first and the last byte of a write alone, since a processor never writes much at once, and keeps
  // decoded code by stretches of 128 bytes. A disk writes whole pages.
  for (u64 at = address & ~127ull; at < address + size; at += 128) pageWriteStampTable.decWriteStamp(at, 1);
}

void leave() {
  bx_pc_system.kill_bochs_request = 1;
  BX_CPU(0)->async_event = 1;
}
}  // namespace ferry

const Bit64u bx_pc_system_c::NullTimerInterval = 0xffffffff;
bx_pc_system_c::bx_pc_system_c() {
  memset(timer, 0, sizeof timer);
  numTimers = 0, ticksTotal = 0, currCountdown = currCountdownPeriod = 1, kill_bochs_request = 0, a20_mask = ~bx_phy_address(0), HRQ = 0, enable_a20 = 1;
}
int bx_pc_system_c::register_timer_ticks(void *of, bx_timer_handler_t does, Bit64u ticks, bool again, bool active, const char *) {
  unsigned index = numTimers++;
  timer[index].inUse = 1, timer[index].funct = does, timer[index].this_ptr = of;
  timer[index].period = ticks, timer[index].continuous = again, timer[index].active = active, timer[index].timeToFire = time_ticks() + ticks;
  return int(index);
}
void bx_pc_system_c::activate_timer_ticks(unsigned index, Bit64u ticks, bool again) {
  timer[index].period = ticks, timer[index].continuous = again, timer[index].active = 1, timer[index].timeToFire = time_ticks() + ticks;
  // The next look at the clock must not come after it.
  Bit32u passed = currCountdownPeriod - currCountdown;
  if (ticks < currCountdown) {
    ticksTotal += passed;
    currCountdownPeriod = currCountdown = Bit32u(ticks ? ticks : 1);
  }
}
void bx_pc_system_c::deactivate_timer(unsigned index) { timer[index].active = 0; }
void bx_pc_system_c::TLB_disable_host_ptr(Bit64u) {}
int bx_pc_system_c::Reset(unsigned) {
  char words[120];
  snprintf(words, sizeof words, "the machine resets itself after a fault it cannot handle, at %llx", (unsigned long long)BX_CPU(0)->prev_rip);
  host_note(words);
  ferry::powered_off = ferry::starts_anew = true;
  ferry::leave();
  return 0;
}

void bx_pc_system_c::countdownEvent() {
  using namespace ferry;
  const bool waits = BX_CPU(0)->activity_state != BX_CPU_C::BX_ACTIVITY_STATE_ACTIVE;
  if (!waits) ran += currCountdownPeriod;
  ticksTotal += currCountdownPeriod;
  currCountdownPeriod = currCountdown = 1;
  // Time never goes back: the instructions since the last look may have counted a little more than went by.
  ticksTotal = std::max(ticksTotal, ticks_now());
  Bit64u soonest = ~0ull;
  for (unsigned i = 0; i < numTimers; i++) {
    if (!timer[i].active) continue;
    if (timer[i].timeToFire <= ticksTotal) {
      if (timer[i].continuous) timer[i].timeToFire += std::max<Bit64u>(timer[i].period, 1);
      else timer[i].active = 0;
      triggeredTimer = i;
      timer[i].funct(timer[i].this_ptr);
    }
    if (timer[i].active) soonest = std::min(soonest, timer[i].timeToFire);
  }
  if (host_now() >= until) leave();
  if (waits) {
    // Nothing runs until something happens: whoever runs the machine is told how long that takes.
    if (soonest > ticksTotal && !(BX_CPU(0)->pending_event & ~BX_CPU(0)->event_mask)) {
      if (machine_clock.follows) leave();
      else ticks_began += double(soonest == ~0ull ? 0 : soonest - ticksTotal), soonest == ~0ull ? leave() : void();
    }
    return;
  }
  Bit64u next = soonest > ticksTotal ? soonest - ticksTotal : 1;
  currCountdownPeriod = currCountdown = Bit32u(std::min<Bit64u>(next, LOOK));
}

// --- the one processor model: what the machine was shown -------------------------------------------------------------

namespace {
const ferry::Processor *shown;

class Carried : public bx_cpuid_t {
 public:
  explicit Carried(BX_CPU_C *cpu) : bx_cpuid_t(cpu) {
    const char *amd = "AuthenticAMD";
    ferry::Leaf first = leaf(0, 0), one = leaf(1, 0), seven = leaf(7, 0), again = leaf(7, 1), wide = leaf(0xd, 1), more = leaf(0x80000001, 0),
                last = leaf(0x80000008, 0);
    bool is_amd = !memcmp(&first.ebx, amd, 4);
    set_vendor(is_amd ? AuthenticAMD : GenuineIntel);
    set_max_leaf(first.eax, leaf(0x80000000, 0).eax);
    const auto has = [&](u32 word, u32 bit, unsigned feature) { if (word >> bit & 1) enable_cpu_extension(feature); };
    for (unsigned feature : {BX_ISA_X87, BX_ISA_486, BX_ISA_PENTIUM, BX_ISA_MSR, BX_ISA_P6, BX_ISA_LONG_MODE, BX_ISA_XAPIC, BX_ISA_DEBUG_EXTENSIONS}) enable_cpu_extension(feature);
    // The two makers found different ways to say the same, and Bochs takes one of them.
    enable_cpu_extension(is_amd ? BX_ISA_SPEC_CTRL_AMD : BX_ISA_SPEC_CTRL);
    if (is_amd) enable_cpu_extension(BX_ISA_AMD);
    has(one.edx, 1, BX_ISA_VME), has(one.edx, 3, BX_ISA_PSE), has(one.edx, 6, BX_ISA_PAE), has(one.edx, 11, BX_ISA_SYSENTER_SYSEXIT);
    if (!is_amd) has(one.edx, 11, BX_ISA_SYSENTER_SYSEXIT_LONGMODE);
    has(one.edx, 12, BX_ISA_MTRR), has(one.edx, 13, BX_ISA_PGE), has(one.edx, 16, BX_ISA_PAT), has(one.edx, 19, BX_ISA_CLFLUSH);
    has(one.edx, 23, BX_ISA_MMX), has(one.edx, 25, BX_ISA_SSE), has(one.edx, 26, BX_ISA_SSE2);
    has(one.ecx, 0, BX_ISA_SSE3), has(one.ecx, 1, BX_ISA_AES_PCLMULQDQ), has(one.ecx, 9, BX_ISA_SSSE3), has(one.ecx, 12, BX_ISA_AVX_FMA), has(one.ecx, 13, BX_ISA_CMPXCHG16B);
    has(one.ecx, 17, BX_ISA_PCID), has(one.ecx, 19, BX_ISA_SSE4_1), has(one.ecx, 20, BX_ISA_SSE4_2), has(one.ecx, 21, BX_ISA_X2APIC), has(one.ecx, 22, BX_ISA_MOVBE);
    has(one.ecx, 23, BX_ISA_POPCNT), has(one.ecx, 24, BX_ISA_TSC_DEADLINE), has(one.ecx, 26, BX_ISA_XSAVE), has(one.ecx, 28, BX_ISA_AVX), has(one.ecx, 29, BX_ISA_AVX_F16C), has(one.ecx, 30, BX_ISA_RDRAND);
    has(seven.ebx, 0, BX_ISA_FSGSBASE), has(seven.ebx, 1, BX_ISA_TSC_ADJUST), has(seven.ebx, 3, BX_ISA_BMI1), has(seven.ebx, 5, BX_ISA_AVX2), has(seven.ebx, 6, BX_ISA_FDP_DEPRECATION);
    has(seven.ebx, 7, BX_ISA_SMEP), has(seven.ebx, 8, BX_ISA_BMI2), has(seven.ebx, 10, BX_ISA_INVPCID), has(seven.ebx, 13, BX_ISA_FCS_FDS_DEPRECATION), has(seven.ebx, 16, BX_ISA_AVX512);
    has(seven.ebx, 17, BX_ISA_AVX512_DQ), has(seven.ebx, 18, BX_ISA_RDSEED), has(seven.ebx, 19, BX_ISA_ADX), has(seven.ebx, 20, BX_ISA_SMAP), has(seven.ebx, 21, BX_ISA_AVX512_IFMA52);
    has(seven.ebx, 23, BX_ISA_CLFLUSHOPT), has(seven.ebx, 24, BX_ISA_CLWB), has(seven.ebx, 28, BX_ISA_AVX512_CD), has(seven.ebx, 29, BX_ISA_SHA), has(seven.ebx, 30, BX_ISA_AVX512_BW);
    has(seven.ecx, 1, BX_ISA_AVX512_VBMI), has(seven.ecx, 2, BX_ISA_UMIP), has(seven.ecx, 3, BX_ISA_PKU), has(seven.ecx, 6, BX_ISA_AVX512_VBMI2), has(seven.ecx, 8, BX_ISA_GFNI);
    has(seven.ecx, 9, BX_ISA_VAES_VPCLMULQDQ), has(seven.ecx, 11, BX_ISA_AVX512_VNNI), has(seven.ecx, 12, BX_ISA_AVX512_BITALG), has(seven.ecx, 14, BX_ISA_AVX512_VPOPCNTDQ), has(seven.ecx, 16, BX_ISA_LA57);
    has(seven.ecx, 22, BX_ISA_RDPID), has(seven.ecx, 27, BX_ISA_MOVDIRI), has(seven.ecx, 28, BX_ISA_MOVDIR64B), has(seven.edx, 14, BX_ISA_SERIALIZE), has(seven.edx, 23, BX_ISA_AVX512_FP16);
    has(again.eax, 4, BX_ISA_AVX_VNNI), has(again.eax, 5, BX_ISA_AVX512_BF16);
    has(wide.eax, 0, BX_ISA_XSAVEOPT), has(wide.eax, 1, BX_ISA_XSAVEC), has(wide.eax, 3, BX_ISA_XSAVES);
    has(more.ecx, 0, BX_ISA_LM_LAHF_SAHF), has(more.ecx, 4, BX_ISA_ALT_MOV_CR8), has(more.ecx, 5, BX_ISA_LZCNT), has(more.ecx, 6, BX_ISA_SSE4A), has(more.ecx, 7, BX_ISA_MISALIGNED_SSE);
    has(more.edx, 20, BX_ISA_NX), has(more.edx, 25, BX_ISA_FFXSR), has(more.edx, 26, BX_ISA_1G_PAGES), has(more.edx, 27, BX_ISA_RDTSCP), has(last.ebx, 0, BX_ISA_CLZERO);
    has(last.ebx, 4, BX_ISA_RDPRU);
    // What only a machine that was never made ready was shown.
    has(one.ecx, 3, BX_ISA_MONITOR_MWAIT), has(more.ecx, 29, BX_ISA_MONITORX_MWAITX), has(seven.ecx, 5, BX_ISA_WAITPKG);
    has(seven.ecx, 7, BX_ISA_CET), has(seven.edx, 20, BX_ISA_CET);
// AMX is left out: a machine of virtax's may see it in CPUID, but the kernel gives its registers to nobody who has not asked
    // for them, and virtax does not. Without them each such instruction is an unknown one, there as here.
    has(again.eax, 0, BX_ISA_SHA512), has(again.eax, 1, BX_ISA_SM3), has(again.eax, 2, BX_ISA_SM4), has(again.eax, 6, BX_ISA_LASS), has(again.eax, 7, BX_ISA_CMPCCXADD), has(again.eax, 19, BX_ISA_WRMSRNS);
    has(again.eax, 23, BX_ISA_AVX_IFMA), has(again.edx, 4, BX_ISA_AVX_VNNI_INT8), has(again.edx, 5, BX_ISA_AVX_NE_CONVERT), has(again.edx, 10, BX_ISA_AVX_VNNI_INT16);
  }

  const char *get_name() const override { return "ferry"; }

  static ferry::Leaf leaf(u32 function, u32 index) {
    for (const ferry::Leaf &leaf : shown->cpuid)
      if (leaf.function == function && (leaf.index == index || !(leaf.flags & 1))) return leaf;
    return {};
  }

  unsigned get_hardware_cpuid_leaf(Bit32u, Bit32u, cpuid_function_t *leaf) const override {
    get_reserved_leaf(leaf);
    return 0;
  }

  /// What KVM answers: the leaf as it was given, with the bits that follow what the machine has switched on.
  unsigned get_cpuid_leaf(Bit32u function, Bit32u index, cpuid_function_t *out) const override {
    ferry::Leaf first = leaf(0, 0), found = leaf(function, index);
    bool known = false;
    for (const ferry::Leaf &one : shown->cpuid) known |= one.function == function;
    // Past the last leaf an Intel processor answers with its last one.
    if (!known && function > first.eax && function < 0x40000000 && vendor == GenuineIntel) found = leaf(first.eax, index), function = first.eax;
    if (function == 1) {
      found.ecx = (found.ecx & ~(1u << 27)) | u32(BX_CPU(0)->cr4.get_OSXSAVE()) << 27;
      found.edx = (found.edx & ~(1u << 9)) | u32(BX_CPU(0)->msr.apicbase >> 11 & 1) << 9;
    }
    if (function == 7 && index == 0) found.ecx = (found.ecx & ~(1u << 4)) | u32(BX_CPU(0)->cr4.get_PKE()) << 4;
    if (function == 0xd && index == 0) found.ebx = area(BX_CPU(0)->xcr0.val, false);
    if (function == 0xd && index == 1) found.ebx = area(BX_CPU(0)->xcr0.val | u32(BX_CPU(0)->msr.ia32_xss), true);
    *out = {found.eax, found.ebx, found.ecx, found.edx};
    return 0;
  }

  /// The size of the area XSAVE writes for these parts.
  static u32 area(u32 parts, bool close) {
    u32 end = 576;
    for (u32 i = 2; i < 32; i++) {
      if (!(parts >> i & 1)) continue;
      ferry::Leaf one = leaf(0xd, i);
      u32 at = close ? (one.ecx & 2 ? (end + 63) & ~63u : end) : one.ebx;
      end = std::max(end, at + one.eax);
    }
    return end;
  }

  /// The registers Bochs does not know: they keep what is written to them, as far as the machine can see.
  int rdmsr(Bit32u index, Bit64u *value) override {
    auto found = kept.find(index);
    if (found == kept.end()) return -1;
    *value = found->second;
    return 1;
  }
  int wrmsr(Bit32u index, Bit64u value) override {
    auto found = kept.find(index);
    if (found == kept.end()) return -1;
    found->second = value;
    return 1;
  }
  static std::map<u32, u64> kept;

  /// The registers KVM answers by itself, which no saved state names, as they are in a machine nobody wrote them in. A
  /// Linux that has long started still reads some of them: every five minutes it asks each of these banks whether the
  /// hardware reported an error, and takes a fault for an answer as proof of broken hardware.
  static void as_kvm() {
    constexpr u32 BANKS = 32;
    kept.emplace(0x179, BANKS);
    for (u32 bank = 0; bank < BANKS; bank++) {
      kept.emplace(0x400 + 4 * bank, ~0ull);
      for (u32 other = 1; other < 4; other++) kept.emplace(0x400 + 4 * bank + other, 0);
    }
    kept.emplace(0xcd, 3 << 24), kept.emplace(0x198, 1000ull | 4ull << 40), kept.emplace(0x11e, 0xbe702111);
    // Error control; platform; what the last branches were; system management; the energy used; the makers' own switches.
    for (u32 quiet : {0x17au, 0x17bu, 0x17u, 0x2au, 0x34u, 0x8bu, 0x140u, 0x1a0u, 0x1d9u, 0x1dbu, 0x1dcu, 0x1ddu, 0x1deu, 0x606u, 0x611u, 0x619u, 0x639u, 0x641u,
                      0xc0010010u, 0xc0010015u, 0xc001001au, 0xc001001du, 0xc001001fu, 0xc0010055u, 0xc0010058u, 0xc0010112u, 0xc0010117u, 0xc0010140u, 0xc0010141u,
                      0xc0011020u, 0xc0011021u, 0xc0011022u, 0xc0011023u, 0xc0011029u, 0xc001102au})
      kept.emplace(quiet, 0);
  }
};
std::map<u32, u64> Carried::kept;
}  // namespace

// The name shim/cpudb.h gives the one model there is.
bx_cpuid_t *create_corei7_haswell_4770_cpuid(BX_CPU_C *cpu) { return new Carried(cpu); }

extern XSaveRestoreStateHelper xsave_restore[];

// --- a processor's state --------------------------------------------------------------------------------------------

namespace ferry {
namespace {

/// One of the kernel's `kvm_segment`s.
void segment(bx_segment_reg_t &into, const Bytes &from, size_t at) {
  bx_descriptor_t &cache = into.cache;
  parse_selector(from.get<u16>(at + 12), &into.selector);
  bool unusable = from.get<u8>(at + 22), present = from.get<u8>(at + 15);
  cache.valid = present && !unusable ? SegValidCache : 0;
  cache.p = present, cache.type = from.get<u8>(at + 14), cache.dpl = from.get<u8>(at + 16), cache.segment = from.get<u8>(at + 18);
  cache.u.segment.base = from.get<u64>(at), cache.u.segment.limit_scaled = from.get<u32>(at + 8);
  cache.u.segment.d_b = from.get<u8>(at + 17), cache.u.segment.l = from.get<u8>(at + 19);
  cache.u.segment.g = from.get<u8>(at + 20), cache.u.segment.avl = from.get<u8>(at + 21);
}

void vectors(BX_CPU_C &cpu, const Processor &saved) {
  const Bytes &area = saved.xsave;
  u64 parts = area.get<u64>(512);
  auto offset = [&](u32 part) { return size_t(Carried::leaf(0xd, part).ebx); };
  if (parts & 1) {
    cpu.the_i387.cwd = area.get<u16>(0);
    u16 status = area.get<u16>(2);
    cpu.the_i387.swd = status & ~0x3800, cpu.the_i387.tos = status >> 11 & 7;
    cpu.the_i387.foo = area.get<u16>(6), cpu.the_i387.fip = area.get<u64>(8), cpu.the_i387.fdp = area.get<u64>(16);
    cpu.the_i387.fcs = cpu.the_i387.fds = 0;
    for (u32 i = 0; i < 8; i++) {
      floatx80 &reg = cpu.the_i387.st_space[(i + cpu.the_i387.tos) & 7];
      reg.signif = area.get<u64>(32 + 16 * i), reg.signExp = area.get<u16>(40 + 16 * i);
    }
    cpu.the_i387.twd = unpack_FPU_TW(&cpu.the_i387, area.get<u8>(4));
  } else {
    cpu.the_i387.init();
  }
  cpu.mxcsr.mxcsr = area.get<u32>(24);
  for (u32 i = 0; i < 32; i++) memset(&cpu.vmm[i], 0, sizeof cpu.vmm[i]);
  for (u32 i = 0; i < 16; i++) {
    if (parts & 2) for (u32 k = 0; k < 2; k++) cpu.vmm[i].zmm64u(k) = area.get<u64>(160 + 16 * i + 8 * k);
    if (parts & 4) for (u32 k = 0; k < 2; k++) cpu.vmm[i].zmm64u(2 + k) = area.get<u64>(offset(2) + 16 * i + 8 * k);
    if (parts & 64) for (u32 k = 0; k < 4; k++) cpu.vmm[i].zmm64u(4 + k) = area.get<u64>(offset(6) + 32 * i + 8 * k);
    if (parts & 128) for (u32 k = 0; k < 8; k++) cpu.vmm[16 + i].zmm64u(k) = area.get<u64>(offset(7) + 64 * i + 8 * k);
  }
  for (u32 i = 0; i < 8; i++) cpu.opmask[i].rrx = parts & 32 ? area.get<u64>(offset(5) + 8 * i) : 0;
  cpu.set_PKeys(parts & 512 && offset(9) ? area.get<u32>(offset(9)) : 0, 0);
}

void local_apic(BX_CPU_C &cpu, const Processor &saved, u64 base) {
  bx_local_apic_c &apic = *cpu.lapic;
  const Bytes &page = saved.lapic;
  auto reg = [&](u32 at) { return page.get<u32>(at); };
  apic.xapic = true;
  apic.set_base(base);
  bool wide = (base >> 10 & 3) == 3;
  apic.apic_id = wide ? reg(0x20) : reg(0x20) >> 24;
  if (wide && apic.apic_id > 0xffff) apic.apic_id >>= 24;
  apic.apic_version_id = reg(0x30);
  apic.task_priority = reg(0x80);
  apic.ldr = wide ? (apic.apic_id >> 4) << 16 | 1u << (apic.apic_id & 15) : reg(0xd0) >> 24;
  apic.dest_format = reg(0xe0) >> 28;
  apic.spurious_vector = u8(reg(0xf0)), apic.software_enabled = reg(0xf0) >> 8 & 1, apic.focus_disable = reg(0xf0) >> 9 & 1;
  for (u32 i = 0; i < 8; i++) apic.isr[i] = reg(0x100 + 16 * i), apic.tmr[i] = reg(0x180 + 16 * i), apic.irr[i] = reg(0x200 + 16 * i);
  apic.error_status = reg(0x280), apic.icr_lo = reg(0x300), apic.icr_hi = reg(0x310);
  static const struct { u32 which, at; } lvts[] = {{APIC_LVT_TIMER, 0x320}, {APIC_LVT_THERMAL, 0x330}, {APIC_LVT_PERFMON, 0x340},
                                                 {APIC_LVT_LINT0, 0x350}, {APIC_LVT_LINT1, 0x360}, {APIC_LVT_ERROR, 0x370}};
  for (auto &one : lvts) apic.lvt[one.which] = reg(one.at);
  apic.timer_initial = reg(0x380), apic.set_divide_configuration(reg(0x3e0));
  apic.timer_current = 0;
  u32 mode = apic.lvt[APIC_LVT_TIMER] >> 17 & 3;
  if (mode == 2) {
    if (u64 deadline = saved.msr(0x6e0)) apic.set_tsc_deadline(deadline);
  } else if (apic.timer_initial && reg(0x390)) {
    // It goes on from where it stood, and begins anew after that only when it is one that does.
    apic.set_initial_timer_count(apic.timer_initial);
    u64 left = u64(reg(0x390)) * apic.timer_divide_factor;
    apic.ticksInitial = bx_pc_system.time_ticks() + left - u64(apic.timer_initial) * apic.timer_divide_factor;
    bx_pc_system.activate_timer_ticks(apic.timer_handle, left, false);
  }
}

/// Bochs's own register of this number, if the machine has it there.
MSR_Descriptor *knows(BX_CPU_C &cpu, u32 index) {
  MSR_Descriptor *own = cpu.get_MSR_descriptor(index);
  return own && cpu.is_cpu_extension_supported(own->get_cpu_feature()) && own->is_enabled() ? own : nullptr;
}

/// From now on what the machine came with answers for this register.
void forgets(BX_CPU_C &cpu, u32 index) {
  if (index < BX_MSR_MAX_INDEX) cpu.msr_desc[index] = nullptr;
  else if (index - 0xc0000000 < BX_EXTENDED_MSR_MAX_INDEX) cpu.ext_msr_desc[index - 0xc0000000] = nullptr;
}

void processor(BX_CPU_C &cpu, const Processor &saved) {
  const Bytes &regs = saved.regs, &sregs = saved.sregs;
  static const u32 order[] = {0, 3, 1, 2, 6, 7, 4, 5, 8, 9, 10, 11, 12, 13, 14, 15};
  for (u32 i = 0; i < 16; i++) cpu.gen_reg[order[i]].rrx = regs.get<u64>(8 * i);
  cpu.gen_reg[BX_64BIT_REG_RIP].rrx = cpu.prev_rip = regs.get<u64>(128);

  // kvm_sregs: cs ds es fs gs ss tr ldt, gdt, idt, cr0 cr2 cr3 cr4 cr8, efer, apic_base, the interrupt to come.
  static const u32 segments[] = {BX_SEG_REG_CS, BX_SEG_REG_DS, BX_SEG_REG_ES, BX_SEG_REG_FS, BX_SEG_REG_GS, BX_SEG_REG_SS};
  for (u32 i = 0; i < 6; i++) segment(cpu.sregs[segments[i]], sregs, 24 * i);
  segment(cpu.tr, sregs, 144), segment(cpu.ldtr, sregs, 168);
  cpu.tr.cache.valid = SegValidCache, cpu.tr.cache.segment = 0;
  cpu.gdtr.base = sregs.get<u64>(192), cpu.gdtr.limit = sregs.get<u16>(200);
  cpu.idtr.base = sregs.get<u64>(208), cpu.idtr.limit = sregs.get<u16>(216);
  cpu.cr0.val = u32(sregs.get<u64>(224)), cpu.cr2 = sregs.get<u64>(232), cpu.cr3 = sregs.get<u64>(240);
  cpu.cr4.val = decltype(cpu.cr4.val)(sregs.get<u64>(248)), cpu.efer.val = u32(sregs.get<u64>(264));
  u64 base = sregs.get<u64>(272);
  cpu.msr.apicbase = base;
  cpu.xcr0.val = 1;
  for (u32 i = 0; i < saved.xcrs.get<u32>(0); i++)
    if (saved.xcrs.get<u32>(8 + 16 * i) == 0) cpu.xcr0.val = saved.xcrs.get<u32>(16 + 16 * i);
  for (u32 i = 0; i < 4; i++) cpu.dr[i] = saved.debug.get<u64>(8 * i);
  cpu.dr6.val = saved.debug.get<u32>(32), cpu.dr7.val = saved.debug.get<u32>(40);
  // The flags follow the mode, and the mode follows all of the above.
  cpu.TLB_flush();
  cpu.invalidate_prefetch_q(), cpu.invalidate_stack_cache();
  cpu.handleCpuModeChange();
  cpu.setEFlags(regs.get<u32>(136));
  vectors(cpu, saved);

  u64 tsc = saved.msr(0x10) + u64(machine_clock.held * machine_clock.khz);
  for (const Msr &msr : saved.msrs) {
    switch (msr.index) {
      case 0x10: case 0x6e0: case 0x1b: case 0xc0000080: case 0xc0000100: case 0xc0000101: continue;
      case 0x3b: cpu.tsc_adjust = Bit64s(msr.data); continue;
      case 0xc0000102: cpu.msr.kernelgsbase = msr.data; continue;
      case 0xda0: cpu.msr.ia32_xss = msr.data; continue;
      case 0xc0000103: cpu.msr.tsc_aux = u32(msr.data); continue;
      case 0xc0000081: cpu.msr.star = msr.data; continue;
      case 0xc0000082: cpu.msr.lstar = msr.data; continue;
      case 0xc0000083: cpu.msr.cstar = msr.data; continue;
      case 0xc0000084: cpu.msr.fmask = u32(msr.data); continue;
      case 0x174: cpu.msr.sysenter_cs_msr = u32(msr.data); continue;
      case 0x175: cpu.msr.sysenter_esp_msr = msr.data; continue;
      case 0x176: cpu.msr.sysenter_eip_msr = msr.data; continue;
      case 0x277: cpu.msr.pat = msr.data; continue;
      case 0x48: cpu.msr.ia32_spec_ctrl = u32(msr.data); continue;
    }
    Carried::kept[msr.index] = msr.data;
    // Bochs has some of them itself. One that does not take what the machine had, such as one that only says what the
    // processor is, answers from here instead.
    if (MSR_Descriptor *own = knows(cpu, msr.index)) {
      Bit64u now = 0;
      if (!own->set(msr.data) || !own->get(&now) || now != msr.data) forgets(cpu, msr.index);
    }
  }
  // What it may write now and again, though its state does not carry it: a barrier each.
  for (u32 command : {0x49u, 0x10bu, 0x79u}) Carried::kept[command] = 0;
  Carried::as_kvm();
  // tsc = ticks - last_reset + adjust, and it goes on from where it stood.
  cpu.tsc_last_reset = bx_pc_system.time_ticks() + u64(cpu.tsc_adjust) - tsc;
  local_apic(cpu, saved, base);
  cpu.handleCpuContextChange();

  // kvm_vcpu_events: exception, interrupt (injected, nr, soft, shadow), nmi (injected, pending, masked).
  const Bytes &events = saved.events;
  if (events.get<u8>(8 + 3)) cpu.inhibit_interrupts(BX_INHIBIT_INTERRUPTS);
  if (events.get<u8>(12 + 2)) cpu.mask_event(BX_EVENT_NMI);
  if (events.get<u8>(12 + 1) || events.get<u8>(12)) cpu.signal_event(BX_EVENT_NMI);
  if (events.get<u8>(8)) {
    // An interrupt that was on its way in: it is asked for again.
    u8 vector = events.get<u8>(9);
    cpu.lapic->isr[vector / 32] &= ~(1u << (vector % 32));
    cpu.lapic->irr[vector / 32] |= 1u << (vector % 32);
  }
  u32 activity = saved.mp_state.get<u32>(0);
  cpu.activity_state = activity == 3 ? BX_CPU_C::BX_ACTIVITY_STATE_HLT : BX_CPU_C::BX_ACTIVITY_STATE_ACTIVE;
  if (activity == 3) cpu.async_event = 1;
  cpu.lapic->service_local_apic();
}

}  // namespace

void processors_restore(const State &state) {
  shown = &state.processors[0];
  if (shown->tsc_khz) machine_clock.khz = shown->tsc_khz;
  if (!machine_clock.follows) machine_clock.each = machine_clock.khz * 1000 / 100e6;
  host_began = host_now(), ticks_began = 1;
  bx_devices.pluginIOAPIC = &interrupt_controller;
  bx_devices.pluginExtFpuIRQ = &bx_devices.stubExtFpuIRQ;
  bx_devices.pluginPicDevice = &bx_devices.stubPic;
  bx_devices.pluginCmosDevice = &bx_devices.stubCmos;
  bx_devices.pluginDmaDevice = &bx_devices.stubDma;
  BX_CPU(0)->initialize();
  BX_CPU(0)->reset(BX_RESET_HARDWARE);
  // Where each part lies in a saved area is the server's processor's to say, and the machine has asked it.
  for (u32 i = 2; i < xcr0_t::BX_XCR0_LAST; i++)
    if (Leaf part = Carried::leaf(0xd, i); part.eax && part.index == i) xsave_restore[i].offset = part.ebx;
  // cpu_loop reads this static once it is set for good.
  processor(*BX_CPU(0), state.processors[0]);
}

namespace {
/// The bytes of one of the kernel's structures while they are written.
struct Room {
  std::vector<u8> bytes;
  explicit Room(size_t size) : bytes(size) {}
  explicit Room(const Bytes &from) : bytes(from.at, from.at + from.size) {}
  template <class T> void put(size_t at, u64 value) {
    T of = T(value);
    if (at + sizeof(T) <= bytes.size()) memcpy(bytes.data() + at, &of, sizeof(T));
  }
  /// What this board has no place for stays as it came.
  void keep(const Bytes &from, size_t at, size_t size) {
    if (at + size <= bytes.size() && at + size <= from.size) memcpy(bytes.data() + at, from.at + at, size);
  }
};

void segment(Room &into, size_t at, const bx_segment_reg_t &from) {
  const bx_descriptor_t &cache = from.cache;
  bool there = cache.valid & SegValidCache;
  into.put<u64>(at, cache.u.segment.base), into.put<u32>(at + 8, cache.u.segment.limit_scaled), into.put<u16>(at + 12, from.selector.value);
  into.put<u8>(at + 14, cache.type), into.put<u8>(at + 15, there), into.put<u8>(at + 16, cache.dpl), into.put<u8>(at + 17, cache.u.segment.d_b);
  into.put<u8>(at + 18, cache.segment), into.put<u8>(at + 19, cache.u.segment.l), into.put<u8>(at + 20, cache.u.segment.g);
  into.put<u8>(at + 21, cache.u.segment.avl), into.put<u8>(at + 22, !there);
}

std::vector<u8> save_vectors(BX_CPU_C &cpu, const Bytes &came) {
  Room area(came.size);
  u64 parts = came.get<u64>(512);
  auto offset = [&](u32 part) { return size_t(Carried::leaf(0xd, part).ebx); };
  const i387_t &fpu = cpu.the_i387;
  area.put<u16>(0, fpu.cwd), area.put<u16>(2, (fpu.swd & ~0x3800) | fpu.tos << 11), area.put<u8>(4, cpu.pack_FPU_TW(fpu.twd));
  area.put<u16>(6, fpu.foo), area.put<u64>(8, fpu.fip), area.put<u64>(16, fpu.fdp), area.put<u32>(24, cpu.mxcsr.mxcsr);
  for (u32 i = 0; i < 8; i++) {
    const floatx80 &reg = fpu.st_space[(i + fpu.tos) & 7];
    area.put<u64>(32 + 16 * i, reg.signif), area.put<u16>(40 + 16 * i, reg.signExp);
  }
  // Says which parts are not as in a fresh processor, and writes them.
  auto part = [&](u32 number, size_t at, size_t size, auto each) {
    if (number > 1 && !Carried::leaf(0xd, number).eax) return;
    bool used = false;
    for (size_t i = 0; i < size / 8; i++) {
      u64 value = each(u32(i));
      used |= value != 0;
      area.put<u64>(at + 8 * i, value);
    }
    if (used) parts |= 1ull << number;
  };
  part(1, 160, 256, [&](u32 i) { return cpu.vmm[i / 2].zmm64u(i % 2); });
  part(2, offset(2), 256, [&](u32 i) { return cpu.vmm[i / 2].zmm64u(2 + i % 2); });
  part(5, offset(5), 64, [&](u32 i) { return cpu.opmask[i].rrx; });
  part(6, offset(6), 512, [&](u32 i) { return cpu.vmm[i / 4].zmm64u(4 + i % 4); });
  part(7, offset(7), 1024, [&](u32 i) { return cpu.vmm[16 + i / 8].zmm64u(i % 8); });
  part(9, offset(9), 8, [&](u32) { return u64(cpu.pkru); });
  if (cpu.xsave_x87_state_xinuse()) parts |= 1;
  area.put<u64>(512, parts);
  // The mask of MXCSR is the server's processor's, and the last bytes of the old area are left to programs.
  area.keep(came, 28, 4), area.keep(came, 464, 48);
  return area.bytes;
}

std::vector<u8> save_apic(BX_CPU_C &cpu, const Bytes &came) {
  bx_local_apic_c &apic = *cpu.lapic;
  Room page(came.size);
  bool wide = (cpu.msr.apicbase >> 10 & 3) == 3;
  auto put = [&](u32 at, u32 value) { page.put<u32>(at, value); };
  put(0x20, wide ? apic.apic_id : apic.apic_id << 24), put(0x30, apic.apic_version_id), put(0x80, apic.task_priority);
  put(0xd0, wide ? apic.ldr : apic.ldr << 24), put(0xe0, apic.dest_format << 28 | 0x0fffffff);
  put(0xf0, apic.spurious_vector | u32(apic.software_enabled) << 8 | u32(apic.focus_disable) << 9);
  int serves = -1;
  for (u32 i = 0; i < 8; i++) {
    put(0x100 + 16 * i, apic.isr[i]), put(0x180 + 16 * i, apic.tmr[i]), put(0x200 + 16 * i, apic.irr[i]);
    if (apic.isr[i]) serves = int(32 * i + 31 - u32(__builtin_clz(apic.isr[i])));
  }
  // KVM works this one out again from the others.
  u32 served = serves < 0 ? 0 : u32(serves) & 0xf0;
  put(0xa0, (apic.task_priority & 0xf0) >= served ? apic.task_priority : served);
  put(0x280, apic.error_status), put(0x300, apic.icr_lo), put(0x310, apic.icr_hi);
  static const struct { u32 which, at; } lvts[] = {{APIC_LVT_TIMER, 0x320}, {APIC_LVT_THERMAL, 0x330}, {APIC_LVT_PERFMON, 0x340},
                                                 {APIC_LVT_LINT0, 0x350}, {APIC_LVT_LINT1, 0x360}, {APIC_LVT_ERROR, 0x370}};
  for (auto &one : lvts) put(one.at, apic.lvt[one.which]);
  put(0x380, apic.timer_initial), put(0x3e0, apic.timer_divconf);
  put(0x390, apic.timer_active ? apic.get_current_timer_count() : 0);
  return page.bytes;
}

u64 tsc_now(BX_CPU_C &cpu) { return cpu.get_TSC(); }

std::vector<u8> save_processor(BX_CPU_C &cpu, const Processor &came) {
  Message made(came.raw);
  bool rests = cpu.activity_state != BX_CPU_C::BX_ACTIVITY_STATE_ACTIVE;
  Room mp(4);
  mp.put<u32>(0, rests ? 3 : 0);
  made.bytes(2, mp.bytes);

  Room regs(144);
  static const u32 order[] = {0, 3, 1, 2, 6, 7, 4, 5, 8, 9, 10, 11, 12, 13, 14, 15};
  for (u32 i = 0; i < 16; i++) regs.put<u64>(8 * i, cpu.gen_reg[order[i]].rrx);
  regs.put<u64>(128, cpu.gen_reg[BX_64BIT_REG_RIP].rrx), regs.put<u64>(136, cpu.read_eflags());
  made.bytes(3, regs.bytes);

  Room sregs(312);
  static const u32 segments[] = {BX_SEG_REG_CS, BX_SEG_REG_DS, BX_SEG_REG_ES, BX_SEG_REG_FS, BX_SEG_REG_GS, BX_SEG_REG_SS};
  for (u32 i = 0; i < 6; i++) segment(sregs, 24 * i, cpu.sregs[segments[i]]);
  segment(sregs, 144, cpu.tr), segment(sregs, 168, cpu.ldtr);
  sregs.put<u64>(192, cpu.gdtr.base), sregs.put<u16>(200, cpu.gdtr.limit), sregs.put<u64>(208, cpu.idtr.base), sregs.put<u16>(216, cpu.idtr.limit);
  sregs.put<u64>(224, cpu.cr0.val), sregs.put<u64>(232, cpu.cr2), sregs.put<u64>(240, cpu.cr3), sregs.put<u64>(248, cpu.cr4.val);
  sregs.put<u64>(256, cpu.lapic->task_priority >> 4), sregs.put<u64>(264, cpu.efer.val), sregs.put<u64>(272, cpu.msr.apicbase);
  made.bytes(4, sregs.bytes);

  made.bytes(5, save_vectors(cpu, came.xsave));
  Room xcrs(came.xcrs);
  for (u32 i = 0; i < came.xcrs.get<u32>(0); i++)
    if (came.xcrs.get<u32>(8 + 16 * i) == 0) xcrs.put<u64>(16 + 16 * i, cpu.xcr0.val);
  made.bytes(6, xcrs.bytes);
  Room debug(came.debug);
  for (u32 i = 0; i < 4; i++) debug.put<u64>(8 * i, cpu.dr[i]);
  debug.put<u64>(32, cpu.dr6.val), debug.put<u64>(40, cpu.dr7.val);
  made.bytes(7, debug.bytes);
  made.bytes(8, save_apic(cpu, came.lapic));

  std::vector<std::vector<u8>> msrs;
  for (const Msr &was : came.msrs) {
    u64 value = was.data;
    switch (was.index) {
      case 0x10: value = tsc_now(cpu); break;
      case 0x3b: value = u64(cpu.tsc_adjust); break;
      case 0x6e0: value = cpu.lapic->get_tsc_deadline(); break;
      case 0x1b: value = cpu.msr.apicbase; break;
      case 0xc0000080: value = cpu.efer.val; break;
      case 0xc0000100: value = cpu.sregs[BX_SEG_REG_FS].cache.u.segment.base; break;
      case 0xc0000101: value = cpu.sregs[BX_SEG_REG_GS].cache.u.segment.base; break;
      case 0xc0000102: value = cpu.msr.kernelgsbase; break;
      case 0xda0: value = cpu.msr.ia32_xss; break;
      case 0xc0000103: value = cpu.msr.tsc_aux; break;
      case 0xc0000081: value = cpu.msr.star; break;
      case 0xc0000082: value = cpu.msr.lstar; break;
      case 0xc0000083: value = cpu.msr.cstar; break;
      case 0xc0000084: value = cpu.msr.fmask; break;
      case 0x174: value = cpu.msr.sysenter_cs_msr; break;
      case 0x175: value = cpu.msr.sysenter_esp_msr; break;
      case 0x176: value = cpu.msr.sysenter_eip_msr; break;
      case 0x277: value = cpu.msr.pat._u64; break;
      case 0x48: value = cpu.msr.ia32_spec_ctrl; break;
      default: {
        Bit64u own = 0;
        if (MSR_Descriptor *of = knows(cpu, was.index); of && of->get(&own)) value = own;
        else if (auto found = Carried::kept.find(was.index); found != Carried::kept.end()) value = found->second;
      }
    }
    msrs.push_back(Message().number(1, was.index).number(2, value).done());
  }
  made.messages(9, msrs);

  // kvm_vcpu_events: nothing is on its way in between two instructions, but what holds interrupts off for one more.
  Room events(came.events.size);
  events.put<u8>(8 + 3, cpu.interrupts_inhibited(BX_INHIBIT_INTERRUPTS_BY_MOVSS) ? 2 : cpu.interrupts_inhibited(BX_INHIBIT_INTERRUPTS) ? 1 : 0);
  events.put<u8>(12 + 1, cpu.is_pending(BX_EVENT_NMI)), events.put<u8>(12 + 2, cpu.is_masked_event(BX_EVENT_NMI));
  events.keep(came.events, 20, 4);
  made.bytes(10, events.bytes);
  return made.done();
}
}  // namespace

void processors_save(const State &came, Message &into) {
  // Only one of them runs here.
  std::vector<std::vector<u8>> all = {save_processor(*BX_CPU(0), came.processors[0])};
  into.messages(4, all);
}

std::vector<u8> clock_save(const State &came) {
  // kvm_clock_data: the clock, flags, then where the server's own clocks stood. The machine reads its time as this clock
  // when it was last written down and what its processor has counted since. So whoever sets it back has to give it what
  // it counted here, or its time would jump back to when it came.
  Room clock(came.clock);
  u64 counted = tsc_now(*BX_CPU(0)) - came.processors[0].msr(0x10);
  clock.put<u64>(0, came.clock.get<u64>(0) + u64(double(counted) * 1e6 / machine_clock.khz));
  return clock.bytes;
}

double processors_run(double milliseconds) {
  until = host_now() + milliseconds;
  bx_pc_system.kill_bochs_request = 0;
  if (powered_off) return -1;
  board_goes_on();
  BX_CPU(0)->cpu_loop();
  if (powered_off) return -1;
  if (BX_CPU(0)->activity_state == BX_CPU_C::BX_ACTIVITY_STATE_ACTIVE) return 0;
  Bit64u now = ticks_now(), soonest = ~0ull;
  for (unsigned i = 0; i < bx_pc_system.numTimers; i++)
    if (bx_pc_system.timer[i].active) soonest = std::min(soonest, bx_pc_system.timer[i].timeToFire);
  if (soonest == ~0ull) return 1000;
  return soonest > now ? std::min(1000.0, double(soonest - now) / machine_clock.khz) : 0;
}

void processors_look() {
  BX_CPU_C &cpu = *BX_CPU(0);
  bx_local_apic_c &apic = *cpu.lapic;
  char words[600];
  int at = snprintf(words, sizeof words, "rip %llx activity %u interrupts %d async %x pending %x masked %x inhibit %x apic mode %u tpr %x timer %d lvt %x irr", (unsigned long long)cpu.gen_reg[BX_64BIT_REG_RIP].rrx,
                    cpu.activity_state, cpu.get_IF() != 0, cpu.async_event, cpu.pending_event, cpu.event_mask, cpu.inhibit_mask, apic.mode, apic.task_priority, apic.timer_active, apic.lvt[APIC_LVT_TIMER]);
  for (u32 i = 0; i < 256; i++) if (apic.irr[i / 32] >> (i % 32) & 1) at += snprintf(words + at, sizeof words - at, " %x", i);
  at += snprintf(words + at, sizeof words - at, " isr");
  for (u32 i = 0; i < 256; i++) if (apic.isr[i / 32] >> (i % 32) & 1) at += snprintf(words + at, sizeof words - at, " %x", i);
  host_note(words);
}

void processors_ask_again() {
  BX_CPU_C &cpu = *BX_CPU(0);
  for (bx_TLB_entry &one : cpu.DTLB.entry) one.accessBits &= ~(TLB_SysWriteOK | TLB_UserWriteOK | TLB_SysWriteShadowStackOK | TLB_UserWriteShadowStackOK);
  cpu.invalidate_stack_cache();
}

void processors_nmi() { BX_CPU(0)->signal_event(BX_EVENT_NMI); }
u64 instructions() { return BX_CPU(0)->icount; }

void message(u32 low, u32, u32 data) {
  apic_dest_t to = low >> 12 & 0xff;
  apic_bus_deliver_interrupt(u8(data), to, u8(data >> 8 & 7), low >> 2 & 1, data >> 14 & 1, data >> 15 & 1, false);
}

}  // namespace ferry
