"""asks.py MACHINE SECONDS [reads]: asks virtax's kernel module again and again which pages of a running machine were written, and
nothing else: no ferry, no capture. With `reads` it also reads those pages, as a copy does. The interface is virtax's (worker/kernel/zig/abi.zig)."""
import ctypes as c, fcntl, sys, time
Name = c.c_char * 64
class Listed(c.Structure): _fields_ = [('region', Name), ('own', Name), ('memory', Name), ('size', c.c_uint64), ('held', c.c_uint64), ('away', c.c_uint64), ('taken', c.c_uint32), ('mapped', c.c_uint32)]
class Regions(c.Structure): _fields_ = [(n, c.c_uint64) for n in ('entries', 'capacity', 'start', 'count', 'total')]
class Pages(c.Structure): _fields_ = [('start', c.c_uint64), ('size', c.c_uint64)]
class Written(c.Structure): _fields_ = [('region', Name)] + [(n, c.c_uint64) for n in ('runs', 'capacity', 'count', 'start', 'next')] + [('failure', c.c_uint32), ('reserved', c.c_uint32)]
class Read(c.Structure): _fields_ = [('region', Name)] + [(n, c.c_uint64) for n in ('start', 'size', 'buffer', 'zeros', 'capacity', 'count')] + [('failure', c.c_uint32), ('reserved', c.c_uint32)]
module = open('/dev/virtax-control', 'r+b', buffering=0)
def ask(number, what): fcntl.ioctl(module, 3 << 30 | c.sizeof(what) << 16 | ord('x') << 8 | number, what)
listed = (Listed * 256)(); all_ = Regions(entries=c.addressof(listed), capacity=256); ask(16, all_)
one, = [x for x in listed[:all_.count] if x.memory == b'virtax-' + sys.argv[1].encode()]
runs, buffer, zeros = (Pages * 16384)(), c.create_string_buffer(1 << 20), (Pages * 256)()
asked = pages = 0; end = time.time() + float(sys.argv[2])
while time.time() < end:
    start = 0
    while start != 2**64 - 1:
        w = Written(region=one.region, runs=c.addressof(runs), capacity=16384, start=start); ask(6, w); assert w.failure == 0, w.failure; start = w.next
        for run in runs[:w.count]:
            pages += run.size // 4096
            for at in range(run.start, run.start + run.size, 1 << 20) if 'reads' in sys.argv else ():
                r = Read(region=one.region, start=at, size=min(1 << 20, run.start + run.size - at), buffer=c.addressof(buffer), zeros=c.addressof(zeros), capacity=256); ask(14, r); assert r.failure == 0, r.failure
    asked += 1; time.sleep(.1)
print(f'asked {asked} times, {pages} pages')
