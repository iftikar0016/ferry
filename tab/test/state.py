"""state.py CAME WENT: compares two states of a machine as virtax saves them, field by field, down to the kernel's structures,
and says what differs. Ends with 1 when something does that must not.

What may differ after a stay is given with --ran: then only what never changes is compared."""
import struct, sys

def fields(b):
    at, out = 0, []
    def number():
        nonlocal at
        r = s = 0
        while True:
            c = b[at]; at += 1; r |= (c & 127) << s; s += 7
            if c < 128: return r
    while at < len(b):
        tag = number(); kind = tag & 7
        if kind == 0: out.append((tag >> 3, number()))
        elif kind == 2: n = number(); out.append((tag >> 3, b[at:at + n])); at += n
        else: raise SystemExit('a kind of field nobody knows')
    return out

def one(b, n, otherwise=0): return next((x for m, x in fields(b) if m == n), otherwise)
def all_(b, n): return [x for m, x in fields(b) if m == n]

def named(names, b):
    """`names` is a list of (name, format). Whatever is left of `b` goes in too, by its place."""
    out, at = {}, 0
    for name, form in names:
        n = struct.calcsize('<' + form)
        if at + n > len(b): break
        v = struct.unpack_from('<' + form, b, at); out[name] = v[0] if len(v) == 1 else v; at += n
    for i in range(at, len(b)):
        if b[i]: out[f'byte {i}'] = b[i]
    return out

SEGMENT = ['base Q', 'limit I', 'selector H', 'type B', 'present B', 'dpl B', 'db B', 's B', 'l B', 'g B', 'avl B', 'unusable B', 'padding B']
split = lambda words: [tuple(w.split()) for w in words]
REGS = split(f'{r} Q' for r in 'rax rbx rcx rdx rsi rdi rsp rbp r8 r9 r10 r11 r12 r13 r14 r15 rip rflags'.split())
SREGS = split([f'{s}.{w}' for s in 'cs ds es fs gs ss tr ldt'.split() for w in SEGMENT] + [f'{t}.{w}' for t in ('gdt', 'idt') for w in ('base Q', 'limit H', 'padding 3H')] + [f'{r} Q' for r in 'cr0 cr2 cr3 cr4 cr8 efer apic_base'.split()] + ['interrupt_bitmap 4Q'])
DEBUG = split(['db 4Q', 'dr6 Q', 'dr7 Q', 'flags Q', 'reserved 9Q'])
EVENTS = split(['exception.injected B', 'exception.nr B', 'exception.has_error_code B', 'exception.pending B', 'exception.error_code I', 'interrupt.injected B', 'interrupt.nr B', 'interrupt.soft B', 'interrupt.shadow B',
                'nmi.injected B', 'nmi.pending B', 'nmi.masked B', 'nmi.pad B', 'sipi_vector I', 'flags I', 'smi.smm B', 'smi.pending B', 'smi.inside_nmi B', 'smi.latched_init B', 'triple_fault B'])
CLOCK = split(['clock Q', 'flags I', 'pad0 I', 'realtime Q', 'host_tsc Q', 'pad 4I'])
XSAVE = split(['fcw H', 'fsw H', 'ftw B', 'reserved B', 'fop H', 'fip Q', 'fdp Q', 'mxcsr I', 'mxcsr_mask I'] + [f'st{i} 16s' for i in range(8)] + [f'xmm{i} 16s' for i in range(16)] + ['rest 48s', 'programs 48s', 'xstate_bv Q', 'xcomp_bv Q', 'header 48s'])
APIC = {0x20: 'id', 0x30: 'version', 0x80: 'tpr', 0x90: 'apr', 0xa0: 'ppr', 0xb0: 'eoi', 0xc0: 'rrd', 0xd0: 'ldr', 0xe0: 'dfr', 0xf0: 'spurious', 0x280: 'error', 0x2f0: 'lvt cmci', 0x300: 'icr low', 0x310: 'icr high', 0x320: 'lvt timer',
        0x330: 'lvt thermal', 0x340: 'lvt counters', 0x350: 'lvt lint0', 0x360: 'lvt lint1', 0x370: 'lvt error', 0x380: 'timer initial', 0x390: 'timer current', 0x3e0: 'timer divide',
        **{0x100 + 16 * i: f'isr{i}' for i in range(8)}, **{0x180 + 16 * i: f'tmr{i}' for i in range(8)}, **{0x200 + 16 * i: f'irr{i}' for i in range(8)}}

def read(path):
    b = open(path, 'rb').read(); assert b[:12] == b'virtax-s\1\0\0\0', f'{path} is no state'
    out, b = {}, b[12:]
    for n, name in ((1, 'architecture'), (2, 'cpus'), (3, 'memory'), (8, 'present'), (9, 'queues'), (10, 'possible'), (11, 'growth'), (12, 'assets'), (13, 'owed')): out[name] = one(b, n)
    for n, x in fields(b):
        if n > 13: out[f'field {n}'] = x
    for k, p in enumerate(all_(b, 4)):
        where, leaves = f'cpu{k}.', {}
        for c in all_(p, 1):
            f, i, flags, *regs = struct.unpack_from('<7I', c); out[f'{where}cpuid {f:x}.{i}'] = (flags, *regs); leaves[f, i] = regs
        out[where + 'mp_state'] = struct.unpack('<I', one(p, 2))[0]
        for n, name, form in ((3, 'regs', REGS), (4, 'sregs', SREGS), (7, 'debug', DEBUG), (10, 'events', EVENTS)):
            for key, v in named(form, one(p, n)).items(): out[f'{where}{name}.{key}'] = v
        area = one(p, 5)
        for key, v in named(XSAVE, area[:576]).items(): out[f'{where}xsave.{key}'] = v
        for i in range(576, len(area), 8):
            part = next((n for n in range(2, 32) if (0xd, n) in leaves and leaves[0xd, n][1] <= i < leaves[0xd, n][1] + leaves[0xd, n][0]), None)
            v = area[i:i + 8]; out[f'{where}xsave.part {part} at {i}'] = v.hex()
        for i in range(struct.unpack_from('<I', one(p, 6))[0]): out[f'{where}xcr{struct.unpack_from("<I", one(p, 6), 8 + 16 * i)[0]}'] = struct.unpack_from('<Q', one(p, 6), 16 + 16 * i)[0]
        page = one(p, 8)
        for i in range(0, len(page), 4): out[f'{where}apic.{APIC.get(i, hex(i))}'] = struct.unpack_from('<I', page, i)[0]
        out[where + 'msrs, in their order'] = [one(m, 1) for m in all_(p, 9)]
        for m in all_(p, 9): out[f'{where}msr {one(m, 1):#x}'] = one(m, 2)
        out[where + 'tsc_khz'] = one(p, 11)
    chips = one(b, 5)
    for key, v in named(CLOCK, one(chips, 1)).items(): out[f'clock.{key}'] = v
    for k, c in enumerate(all_(chips, 2)):
        if k < 2: out[f'pic{k}'] = c
        else: out.update({f'ioapic.{key}': v for key, v in named(split(['chip I', 'pad I', 'base Q', 'select I', 'id I', 'irr I', 'pad2 I'] + [f'pin{i} Q' for i in range(24)]), c).items()})
    legacy = one(b, 6, b'')
    for n, name in enumerate('divisor_low divisor_high interrupt_enable interrupt_identification line_control line_status modem_control modem_status scratch in_buffer'.split(), 1): out[f'serial.{name}'] = one(one(legacy, 1, b''), n)
    out['clock index'], out['pci address'] = one(legacy, 2), one(legacy, 3)
    for d in all_(b, 7):
        where = one(d, 2, b'').decode() + '.'
        for n, name in ((1, 'kind'), (6, 'slot'), (7, 'config'), (8, 'plugged'), (9, 'next_port'), (10, 'pairs')): out[where + name] = one(d, n)
        out.update({f'{where}pci {i:#x}': c for i, c in enumerate(one(d, 3)) if c})
        t, m = one(d, 4, b''), one(d, 5, b'')
        for n, name in enumerate('device_select driver_select features config_vector status generation queue_select'.split(), 1): out[where + name] = one(t, n)
        out[where + 'started_again'] = one(t, 9)
        for i, q in enumerate(all_(t, 8)):
            for n, name in enumerate('size vector enabled desc avail used'.split(), 1): out[f'{where}queue{i}.{name}'] = one(q, n)
            place = one(q, 7, None); out[f'{where}queue{i}.next'] = None if place is None else (one(place, 1), one(place, 2))
        out[where + 'msix'] = (one(m, 1), one(m, 2))
        for i, v in enumerate(all_(m, 3)): out[f'{where}msix{i}'] = tuple(one(v, n) for n in range(1, 6))
    return out

def differences(came, went):
    return [(key, came.get(key), went.get(key)) for key in [*came, *(k for k in went if k not in came)] if came.get(key) != went.get(key)]

def shows(state):
    """What the machine was shown and has switched on, of what a machine made ready has not."""
    leaf = lambda f, i, r: state.get(f'cpu0.cpuid {f:x}.{i}', (0,) * 5)[1 + r]
    has = [n for n, f, i, r, b in (('avx512', 7, 0, 1, 16), ('pku', 7, 0, 2, 3), ('shadow stacks', 7, 0, 2, 7), ('ibt', 7, 0, 3, 20), ('amx', 7, 0, 3, 24), ('la57', 7, 0, 2, 16), ('fsrm', 7, 0, 3, 4), ('lass', 7, 1, 0, 6), ('fred', 7, 1, 0, 17), ('uintr', 7, 0, 3, 5)) if leaf(f, i, r) >> b & 1]
    return f"shown: {', '.join(has) or 'none of them'}; the parts of xsave it may have {leaf(0xd, 0, 0):#x}, has on {state['cpu0.xcr0']:#x}, for the kernel {state.get('cpu0.msr 0xda0', 0):#x}; cr4 {state['cpu0.sregs.cr4']:#x}, S_CET {state.get('cpu0.msr 0x6a2', 0):#x}, U_CET {state.get('cpu0.msr 0x6a0', 0):#x}"

if __name__ == '__main__':
    if '--shows' in sys.argv: print(shows(read(sys.argv[1]))); sys.exit(0)
    paths = [a for a in sys.argv[1:] if not a.startswith('--')]; came, went = read(paths[0]), read(paths[1]); found = differences(came, went)
    for key, a, b in found: print(f'{key}: {a:#x} -> {b:#x}' if isinstance(a, int) and isinstance(b, int) else f'{key}: {a} -> {b}')
    print(f'{len(came)} fields, {len(found)} differ; the files are {"the same" if open(paths[0], "rb").read() == open(paths[1], "rb").read() else "not the same"} byte for byte')
    sys.exit(1 if found else 0)
