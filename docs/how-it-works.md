# How Ferry works

[Back to the README](../README.md)

## The public demo

The [demo](https://iftikar0016.github.io/ferry/) is a small made-up web shop: its own program picks the customers. Its badge, drawn at random when it started and kept only in memory, is still `amber-gull-548`. Every visitor meets the same customers in the same order: the shop had drawn its random numbers in advance, and they came along in its memory.

## What is new

- **A running machine leaves its virtax cluster.** virtax moves machines between the workers of one cluster. As far as we know, no running machine had left one before.
- **A real server goes on in a browser tab.** Others start a system in a browser, or take up again what had run in one ([earlier work](#earlier-work)). This is an ordinary virtual machine that was running on a server a moment ago, in the middle of its work.
- **It starts before it has all arrived.** While a machine is pushed, a copy of it is tried out, to learn what a visitor needs first. A browser then fetches 3 to 12 MB to open a shell, out of up to 520. In another cluster, `ferry land --early` lets a machine run after its disks are there, while its memory still comes.

## How it works

**Getting a running machine out of virtax whole.** virtax can capture a machine to a point and start others from it, inside one cluster. It has no way to take one out. A virtax worker keeps a few monitors waiting, each behind a socket, and hands one of them a machine when it is needed. Ferry puts sockets of its own in their places, for a few seconds, and asks the cluster for a copy of the machine. The worker hands that copy to Ferry as it would to its own monitor (a machine that is not Ferry's is passed on to the monitor that waited there): the state of the processors, the memory (read through virtax's own kernel module, by its public interface) and the disks (over vhost-user, from virtax's own storage server). No machine stops for it.

**Putting it into another.** The same the other way round. Ferry asks the second cluster for an empty machine of the same shape, is handed it, fills its memory and disks, and then has *the cluster* capture it. That makes a genuine virtax point, and virtax's own monitor starts the machine from it. What lands is a machine like any other: it can be captured, moved, hibernated and pushed on.

**Going on with another processor.** A machine is shown what its server's processor can do when it starts, and may rely on that ever after. Two servers of the same make and year, in two clouds, differ in what they hide. `ferry ready` starts a machine under virtax's own monitor with a filter that shows it x86-64-v3 and little more. Before it lands anywhere, Ferry compares what the machine was shown with what is there, then has KVM take the very state on trial. What cannot go on is refused before anything is fetched, in words, with an exit code of its own. Only registers that say nothing and that the other server does not know are left out.

**The browser.** The page runs the processor of [Bochs](https://bochs.sourceforge.io), compiled to WebAssembly, with a board of our own around it: the devices virtax's monitor gives a machine (disk, network card, vsock, memory, clock, interrupt controllers), taken up in the middle of what they were doing. It gets into the machine the way virtax does, by gRPC to the init that virtax puts into every machine, so a shell needs nothing prepared inside. A web server in the machine is shown beside the shell.

**Starting before it is all there.** A machine that goes on touches little of what it holds, scattered all over it. While a push reads the machine, a throwaway copy of it runs for a few seconds in the same software processor, opens a shell and asks its web servers for a page. Every page of memory and disk it touched goes into two small files, one for the shell and one for what came after, and the browser fetches those first. The rest comes when it is touched.

**Moving a machine.** virtax's kernel module notes which pages a machine writes; virtax's own moves ask it for them, and so does Ferry. For the disks there is no such list, but virtax's storage server writes every disk as a log: each batch of writes is a numbered record with checksums, added at the end. Ferry takes one capture as the base, then reads along in that log while the machine runs, and needs only its last lines when the machine is held still. The new place is an ordinary machine of the other cluster, paused. Ferry fills it and gives it to virtax's own monitor with the state of the processors, still paused, so letting it go on is an ordinary "resume". The packets are sent on by small programs in the kernel that go before virtax's own at the machine's two ports, through a Geneve tunnel inside a WireGuard line. All of that is the kernel's and stays when Ferry ends.

**A visit.** The software processor asks before the first write to each page after every round. So the tab knows what has changed, keeps what stood there before, and sends only the words that differ, with the state of the processor and the devices as virtax itself would save it. The server writes a round down whole before it lays it, and laying it twice changes nothing. What a round writes to the machine's disks goes into a log on the server's own disk first, and is flushed there before the round's answers go out. After a power cut that log makes the disks what they were at the last whole round. To take the machine back it has virtax stop the old one and start it anew, takes it over as it does for a landing, fills it, and gives it to virtax's own monitor, held still. Two things there took us long to find. For a moment nothing at the server has the machine's address, and the server's own network would answer that nobody is there. And virtax forgets the connections of an address that was free for a moment: Ferry notes them before and gives them back, and until then nothing goes in or out.

**Only what changed.** Memory and disks are cut into pieces of 64 KiB, named by a keyed hash. The next push under the same link finds the pieces that are there and sends the others.

## What we found in virtax

**A machine is refused for registers that hold nothing.** When virtax saves a machine, it writes down every register that the server's kernel lists, also those of features the machine was never shown, with nothing in them (`read_msrs` and `save_processor` in [`worker/vmm/src/vm/arch/x86_64/state.rs`](https://github.com/boxd-sh/virtax/blob/v0.1.21/worker/vmm/src/vm/arch/x86_64/state.rs)). To start it again, another server must know each of them by number; what they hold is not looked at (`restore_processor` in the same file). A move is refused by the same comparison before it begins (`lacks_msrs` in [`worker/bin/src/peers.rs`](https://github.com/boxd-sh/virtax/blob/v0.1.21/worker/bin/src/peers.rs)). So a machine that could go on is turned away where the processor or its kernel is another, although the file says that a restore asks the host for no more than what the machine was shown.

We let virtax 0.1.21 try it on GitHub's computers, with a Ferry that leaves those registers in ([`virtax.yml`](../.github/workflows/virtax.yml), [`proof/virtax`](../proof/virtax)). On six of six, virtax's own monitor would not start the machine: "this host does not take the machine's MSR 0x3a" on AMD, 0x48 on Intel. Without the 19 or 10 registers that hold nothing, the same machine went on there in about 2 s ([run](https://github.com/iftikar0016/ferry/actions/runs/51989737322)). Ferry leaves them out at a landing.

We suspected two more things and could not prove them, so they are no findings: commands that get lost while a worker gives a machine its own init (some 7,200 asked in those seconds and after, [none lost](https://github.com/iftikar0016/ferry/actions/runs/51983579340)), and the race behind our own slow push, which virtax's monitor avoids by waiting as Ferry does now.

## Earlier work

- **Systems in a browser:** [JSLinux](https://bellard.org/jslinux/) and [v86](https://github.com/copy/v86) run whole computers in a page, v86 also from a state it saved itself. [container2wasm](https://github.com/container2wasm/container2wasm) turns ordinary containers into WebAssembly, with Bochs as the processor as well, and starts them there. Ferry does not start a system: it takes up one that was running under a hypervisor, with its memory, and with that hypervisor's devices in the middle of their work.
- **One face for many processors:** `ferry ready` does what VMware's Enhanced vMotion Compatibility (EVC) does for a cluster, and Firecracker's CPU templates for its machines: it shows a machine only what all servers have. Ferry does it from outside, for virtax's own monitor.
- **Moving a machine to another place with its disks and its open connections** is not new: Bradford and others did it on Xen in 2007 ([Live wide-area migration of virtual machines including local persistent state](https://doi.org/10.1145/1254810.1254834)), also by copying while it runs and with a tunnel from the old host for the old connections. virtax itself moves machines between the workers of one cluster. `ferry move` does it between two virtax clusters that know nothing of each other, from outside, without changing virtax.
- **Switching a running system between a hypervisor and an emulator** was done in 2006: Ho and others moved one back and forth between Xen and QEMU on one computer, to follow data from the network through it ([Practical taint-based protection using demand emulation](https://doi.org/10.1145/1218063.1217939), EuroSys). `ferry visit` does it between a server and a browser on another computer, with the machine's connections going on.
- **Holding answers back until a checkpoint is safe** is how [Remus](https://www.usenix.org/legacy/event/nsdi08/tech/full_papers/cully/cully_html/index.html) of 2008 keeps a second server ready to take over. A visit uses the same rule, so that a closed tab loses nothing.
- **Running before the memory has arrived** is known as post-copy, and moving a machine's whole state over a network goes back at least to Internet Suspend/Resume of 2002. `ferry land --early` does it between two virtax clusters.

## Build it

```
cargo build --release --target x86_64-unknown-linux-musl         # ferry
tab/build.sh native out/native                                    # what a push learns with
tab/build.sh web out/web                                          # the page's processor; needs Emscripten
```

[`check.yml`](../.github/workflows/check.yml) has every step.
