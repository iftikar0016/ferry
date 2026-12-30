# Ferry

Ferry takes a running [virtax](https://virtax.dev) machine out of its cluster, while it runs. No program starts again, and nothing of virtax is changed.

**[Try it now: a running server, inside your browser](https://iftikar0016.github.io/ferry/).** It is a small made-up web shop. It ran on a server until Ferry took a copy, and in your tab it goes on. Buy something, look around in its shell, or break it: this copy is yours alone.

[![The shop in a tab](pictures/demo.png)](https://iftikar0016.github.io/ferry/)

**Between servers, live:** at Google a busy Postgres, restarted once to make it ready, moved ten times between Intel and AMD, and [no connection broke](MEASURED.md#google-measured).

| | What happens |
|---|---|
| **A link**, `ferry push` | A copy goes on wherever the link is opened: in a browser tab, with nothing to install and no server behind it, or in another virtax cluster at full speed. |
| **A move**, `ferry move` | The machine itself goes to another cluster. It keeps its address, and whoever is connected stays connected. Behind a small front server, its old server can be switched off. |
| **A visit**, `ferry visit` | The live server itself runs in a browser tab for a while. Its users stay connected, and then it comes home. |

**More:** [GUIDE](GUIDE.md): every command and its limits · [MEASURED](MEASURED.md): every test with its run, and what failed · [INSIDE](INSIDE.md): how it works, what we found in virtax, earlier work

## Try a live visit, in three steps

You need a GitHub account and nothing else.

1. **[Fork this repository](https://github.com/iftikar0016/ferry/fork).** In your fork open *Actions*, and allow workflows with the green button.
2. **Choose *try* on the left, then *Run workflow*.** After three to fifteen minutes the page of that run shows a link. If Cloudflare gives none (5 of our last 12 tries), start it again.
3. **Open the link and press the button.** A live Redis comes into your tab, while eight clients outside stay connected to it. *Send it home* takes it back, and so does closing the tab.

The page counts the writes that were confirmed and those that are lost: that has to stay 0. [What runs there, and who can see it](GUIDE.md#try-a-visit-yourself-in-three-steps).

**A test without an account:** open the [demo](https://iftikar0016.github.io/ferry/) and buy nothing. After #42 Lars the next "random" customers are Ada, Ada, Jun, Kaya, Ivo, Dana and Mina, for every visitor. The shop had drawn its random numbers in advance, and they came along in its memory.

## For judges

- **What it does with virtax:** Ferry stands in for a worker's spare monitor, so that virtax itself hands it running machines and takes them back.
- **What was hard:** getting a running machine out of a virtax that nobody changed, taking up virtax's devices in a browser in the middle of their work, and keeping connections that virtax has forgotten.
- **How it was tested:** on real clusters, in public runs. Ferry, the browser, the line and the power were cut off on purpose.
- **Why someone needs it:** a fault can be handed on as the very machine that shows it, and a machine can go to another provider without its programs starting again.

Made for the [virtax holiday hackathon](https://virtax.dev/hackathon/), and all of it during it. Not ours are the processor of Bochs and the libraries that `Cargo.toml` names.

## What we measured

Clients outside notice every connection that breaks and every confirmed write that is missing.

| What | How much | Connections broken | Confirmed writes lost |
|---|---|---|---|
| A busy Postgres moves between Intel and AMD, in two regions of Google Cloud, held still for 0.34 to 1.01 s | 10 moves | 0 of 311 | 0 of 140,446 |
| Then it moves behind a front, its old server is deleted, and the same connections go on for 654 s | 5 moves | 0 of 31 | 0 of 376,016 |
| A live server goes through a browser tab into another cluster | 33 trips | 0 of 132 | 0 of 562,870 |
| One hour of visits to a browser tab | 22 visits | 0 of 1,005 | 0 of 468,648 |
| One hour of moves over the internet | 22 moves | 0 of 1,108 | 0 of 905,735 |
| Ferry, the browser or the line killed or cut at every step, or the machine switched off | 154 trials | 0 of 600 | 0 of 2,117,922 |
| The server loses its power during a visit | 30 cuts | all, as with every power cut | 0 of 14,908 confirmed from the tab |

[Every test, with its run](MEASURED.md#what-was-measured). The test at Google has no public run; its logs are [here](proof/cloud/2026-12-28).

## What is new

- **A running machine leaves its virtax cluster.** As far as we know, none had before.
- **An ordinary server goes on in a browser tab,** in the middle of its work, and comes home with its users still connected.
- **It starts before it has all arrived.** To open a shell, a browser fetches 3 to 12 MB, out of up to 520.

## How it works

- **Out of virtax.** A worker keeps spare monitors waiting, each behind a socket. For a few seconds Ferry puts sockets of its own in their places, and the worker hands it the machine: its processors, its memory through virtax's own kernel module, and its disks from virtax's own storage server.
- **Into another cluster.** Ferry asks for an empty machine of the same shape and fills it, and virtax's own monitor runs it.
- **While it runs.** virtax's kernel module tells which pages were written, and its storage server writes every disk as a log. Ferry reads both, so only the last changes are left when the machine is held still. Small programs in the kernel send its packets on through an encrypted line, and stay when Ferry ends.
- **In the browser.** The page runs the processor of [Bochs](https://bochs.sourceforge.io), compiled to WebAssembly, with our own versions of virtax's devices, taken up in the middle of what they were doing.
- **On a visit.** The tab sends every change to the server in rounds, many times a second. The server writes a round to its own disk before the answers go out.

[The full explanation](INSIDE.md#how-it-works)

## Use it on your own cluster

You need a virtax worker on x86-64 and a machine that runs on it, here called `shop`.

```
curl -fsSL https://github.com/iftikar0016/ferry/releases/latest/download/install.sh | sudo sh
export VIRTAX_API=10.0.0.1 VIRTAX_API_KEY=your-key

ferry ready shop                # restarts it once, so that nearly every server can take it
ferry push shop ~/machines      # prints a link
ferry serve ~/machines          # shows it at http://localhost:7600
ferry land LINK --as shop-2     # goes on in a cluster, this one or another
ferry uninstall                 # your machines stay
```

Ferry 0.6.1 is tested with virtax 0.1.26 and, largely, 0.1.27. Use 0.1.27: Ferry relies on parts of virtax that nobody promised to keep ([how to install it](GUIDE.md#which-virtax)).

**Move it to another cluster:**

```
ferry receive --at 203.0.113.9                    # on the new server; prints one line
ferry move shop '203.0.113.9:7600#5c0a91be.…'     # on the old one
```

It is copied while it runs, and held still only for the last changes. The old server then sends on what still comes for it, and has to stay on until its old connections end.

Between similar processors it moves as it is. Between Intel and AMD, or to an older processor, `ferry ready` restarts it once beforehand. virtax itself does not promise Intel to AMD; `ferry ready` makes it possible. Ferry asks the new server first, and copies nothing if the machine cannot go on there.

**There are never two of it.** The new server may not let the machine go on before the old one has written down for good that it is gone. If Ferry is killed or the line is cut, exactly one goes on ([known gaps](#what-failed-and-what-we-dont-know)). Only if a server is lost for ever in that very moment do you have to decide.

**Switch the old server off:** put the machine behind a front, one more small Linux server, before its clients connect.

```
ferry front --at 198.51.100.7                                    # on the front; prints one line
ferry behind shop '198.51.100.7:7700#0000165e.…' --open 5432     # on the machine's server
ferry moves --off shop                                           # after a move, on the old server
```

The last one says when the old server can be switched off. The front has to stay on, and connections that the machine opened itself end with the old server.

**Let it visit a browser tab:** `ferry visit shop` prints a link, and whoever opens it has the live machine in their browser. Without `--listen` it opens on the server only. Its server holds each answer back until it has every change before it, so nobody hears of something that only the tab knows. If the tab is closed or loses its line, the server goes on from the last whole round.

## A link gives everything away

Whoever has the link has the machine: its memory and its disks, with every password and key in them. Ferry says so and asks before it makes one.

The files themselves are encrypted. The key is only in the link, after the `#`, and a browser sends that part to no server.

## What it cannot do

- **In a tab** only machines with one processor run, 30 to 60 times slower than on the server. A copy opened from a link has no network to the outside there.
- **A visit** needs a cluster with one worker, and its server has to stay on.
- **A machine behind a front** cannot visit a tab yet.
- **A machine that lands from a link** gets a new address. Only a move keeps it.
- **Moves and visits** take machines with one network card, and a move needs the same version of Ferry on both servers.
- Ferry runs as root on the worker.

[All limits](GUIDE.md#what-it-cannot-do)

## What failed, and what we don't know

- **The clock:** after 2 of 65 visits with 0.6.0 it was over 0.25 s behind, our limit. With 0.6.1: 0.10 s at worst.
- **Five weak spots in 0.6.1:** each needs a kill, power cut or command in one short moment. Three were seen on real servers ([which](MEASURED.md#model-measured)).
- **Crashes in our tests:** new machines sometimes crashed in our virtual test servers. It was the memory of those servers, not Ferry and not virtax. We cannot show it for all.
- **One damaged database:** after a power cut in an earlier test, with a faulty build of ours, Postgres did not start again. It may have been the same memory, but we cannot show it.
- **Not tested:** a real server with a real power cut, and visits in other browsers than Chrome.

**We broke 37 safety rules on purpose,** one at a time, and our tests notice every one ([the list](MEASURED.md#its-safety-rules-broken-on-purpose)).

**What we found in virtax:** it refused machines that could go on, because of registers that hold nothing. virtax [confirmed it](https://github.com/boxd-sh/virtax/issues/2963) and mended it in 0.1.27, and we checked it there ([how we know](INSIDE.md#what-we-found-in-virtax)).

## Earlier work

Moving a machine with its open connections is not new: that was done on Xen [in 2007](https://doi.org/10.1145/1254810.1254834). Moving one into an emulator and back was done in 2006 and 2015. Holding answers back until a checkpoint is safe comes from [Remus](https://www.usenix.org/legacy/event/nsdi08/tech/full_papers/cully/cully_html/index.html), of 2008. [Cleave](https://github.com/VuBui6667/cleave), another entry, had the thought behind our front before us. [All earlier work](INSIDE.md#earlier-work)

## Licences

Ferry is under the [Apache License 2.0](LICENSE). The page's `machine.wasm` and `ferry-learn` contain the processor of Bochs, © The Bochs Project, under the [GNU LGPL 2.1 or later](tab/LICENSE.bochs); `tab/build.sh` fetches its source at a fixed commit, applies [our few changes](tab/bochs.patch), and builds both again. The messages in `crates/dock/proto` describe virtax's own interfaces, as far as Ferry uses them.
