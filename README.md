# Ferry

Ferry turns a running [virtax](https://virtax.dev) machine into a link.

**[Try it now: a running server, inside your browser](https://iftikar0016.github.io/ferry/).** It is a small made-up web shop: its own program picks the customers. It ran on a server until Ferry took a copy, and in your tab it goes on: its badge, drawn at random when it started and kept only in memory, is still `amber-gull-548`. Buy something, look around in its shell, or break it: it is yours alone. Every visitor meets the same customers in the same order: the shop had drawn its random numbers in advance, and they came along in its memory.

- **Open the link in a browser,** and the machine goes on right there in the tab. Nothing to install, and no server behind it.
- **Give the link to another virtax cluster,** and the machine goes on there at full speed.

No program starts again. A counter counts on, a database keeps its clients, an open file stays open. The machine you pushed keeps running and hardly notices: its longest stop was about a tenth of a second.

## What is new

- **A running machine leaves its virtax cluster.** virtax moves machines between the workers of one cluster. As far as we know, no running machine had left one before.
- **A real server goes on in a browser tab.** Other emulators in browsers start small systems made for them. This is an ordinary virtual machine that was running a moment ago, in the middle of its work.
- **It starts before it has all arrived.** While a machine is pushed, a copy of it is tried out, to learn what a visitor needs first. A browser then fetches 3 to 12 MB to open a shell, out of up to 520. In another cluster, `ferry land --early` lets a machine run after its disks are there, while its memory still comes.

## Try it on your own cluster

You need a virtax worker on x86-64 and a machine that runs on it. Here the machine is called `shop`. Do all of this on the worker.

**1. Install Ferry.** It is one program with a few files beside it. It starts nothing and changes nothing of virtax's.

```
curl -fsSL https://github.com/iftikar0016/ferry/releases/latest/download/install.sh | sudo sh
```

**2. Say which cluster it is,** the same way as for `vx`: the address of its API, and a key.

```
export VIRTAX_API=10.0.0.1 VIRTAX_API_KEY=your-key
```

**3. Make the machine ready to travel.** This restarts it once, with a processor that nearly every server has.

```
ferry ready shop
```

**4. Make the link.** Ferry asks first, because a link gives everything away (see below). The machine keeps running.

```
ferry push shop ~/machines
```

The last line it prints is the link, such as `/home/you/machines#shop.eXA2yFlNucQM…`.

A web site inside opens faster in a browser if you name what its visitors ask for after the first page: add `--visit 8080/state`, a port and a path, as often as you like.

**5. Open it in a browser.** This shows the folder on port 7600. Then open `http://localhost:7600/#shop.eXA2yFlNucQM…`, with the part after the `#` from your link.

```
ferry serve ~/machines
```

From another computer, add `--listen 0.0.0.0:7600`. A browser shows web sites inside a machine only over `https` or on `localhost`; the shell works everywhere. Any other web server does as well: the folder is plain files.

**6. Let it go on in a cluster,** this one or any other. The link can be a folder or a web address.

```
ferry land '/home/you/machines#shop.eXA2yFlNucQM…' --as shop-2
```

To try it without a push of your own, land the machine of the public demo:

```
ferry land 'https://iftikar0016.github.io/ferry#shop.fOV19tF2CmD83f9STiLzPQ6Nicl6WaWDK9XK7KuJbcA' --as shop
```

`vx machine list` now shows it, a machine like any other. Over a slow line, add `--early`: the machine runs as soon as its disks are here (see [below](#starting-early-in-a-cluster)).

**7. Remove Ferry again.** Your machines stay.

```
ferry uninstall
```

Two more commands: `ferry look LINK` says what a link holds, and `ferry fits LINK` whether that machine can go on here.

## A link gives everything away

Whoever has the link has the machine: its memory and its disks, with every password and key in them. Ferry says so and asks before it makes one.

The files themselves are encrypted. The key is only in the link, after the `#`, and a browser sends that part to no server.

## What it cannot do

- **The machine has to be made ready first**, which restarts it once. Without that it goes on only where the processor is much like its own.
- **In a tab, only machines with one processor run.** They have no network to the outside, and they are 30 to 60 times slower than on the server: four small jobs that took 0.09 to 0.26 s there took 3.4 to 10 s in the tab. A shell, a small web server and a database answer well. Building a large program does not.
- **The tab needs a browser from the last few years:** Chrome or Edge 112, Firefox 121, Safari 18.2, or newer.
- **It gets a new address in the new cluster.** Connections to the outside have to be made again. Those inside the machine go on.
- Ferry runs as root, on the worker the machine is on.
- Machines whose memory was made larger while they ran are refused.
- Secrets from a cluster's secret store do not come along as entries, and `land` names them. What of them is in the machine's memory does.
- Right after a landing, a command run inside may get no answer for a few seconds, while a newer virtax gives the machine its own init. Run it again.
- Pushing to a container registry is written, but not tested against a real one.

## Starting early in a cluster

`ferry land LINK --early` lets the machine run while its memory still arrives. What it touches first is fetched first.

- **While it arrives, it is called `NAME-empty`.** You can use it with `vx machine exec`. When all of it is here, it is held still for one to three seconds and becomes an ordinary machine called `NAME`, with a new address.
- **virtax cannot capture, hibernate, pause or move it before that,** so no half-arrived memory is ever saved. A capture you ask for too early waits. If you ask for one of the others, the landing is given up, and Ferry says so.
- **If the connection is lost for good, the landing is given up too.** What the machine did in the meantime is then gone. The one you pushed still runs where it was. So let it do real work only once it is called `NAME`.
- Its disks come first and whole. A machine with a large disk gains less.

## What was measured

Everything here was run, not estimated. The [proof](proof) and [tab/test](tab/test) folders have the programs.

**Into another cluster.** A server of ours at Google (Intel Cascade Lake) pushed running machines at different moments: test machines, and Postgres 17 with eight clients of pgbench at full work. They were landed in 14 clusters that `proof/cluster.sh` had just made on computers of GitHub's.

| virtax there | Landed on | Test machines | Postgres under load |
|---|---|---|---|
| 0.1.19 | AMD EPYC 9V45 | 20 of 20 whole | 1 of 1 whole |
| 0.1.19 | Intel Xeon 6973P-C | 20 of 20 whole | 1 of 1 whole |
| 0.1.21 | Intel Xeon 6975P-C | 20 of 20 whole | 1 of 1 whole |
| 0.1.21 | AMD EPYC 9V74 | 20 of 20 whole | 0 of 1: it did not answer the test, see below |
| 0.1.21 | AMD EPYC 9V45, twice | 8 of 8 whole | 12 of 12 whole |
| 0.1.21 | AMD EPYC 7763, three times | 12 of 12 whole | 18 of 18 whole |
| 0.1.21 | AMD EPYC 7763, 9V74 and 9V45, with Ferry 0.3.0 | 60 of 60 whole | 15 of 15 whole |
| 0.1.21 | Intel Xeon 8573C, twice, with Ferry 0.3.0 | 8 of 8 whole | 12 of 12 whole |

A test machine of 80 MB went on after 2 to 6 s. *Whole* means: the same secret in memory; a counter that goes on from where it was; the SHA-256 of a file in memory and of one on disk, read again from below the cache; and a log on disk without a gap. For Postgres: the four sums that every transaction of pgbench keeps equal are equal, all eight clients still work, and Postgres's own checker (`pg_amcheck --heapallindexed`) finds every table and index whole.

The one that is missing: a worker of 0.1.21 puts its own, newer init into a machine that comes from an older virtax, within the first seconds, and our question fell into that moment. The test then took the machine away without a second look, so we do not count it as whole. Since then the test asks again. It had to ten times in the five clusters after that, and each of those machines was whole.

In seven of the clusters one more machine stayed for seven minutes, since there are things Linux asks of its processor only every five. All seven were whole, and their kernels had nothing to complain of.

Before `ferry ready`, 80 landings on the same kinds of computers were all refused, clearly and before the machine was fetched: each of them hides something our server shows.

**Between AMD and Intel**, with Ferry 0.3.6. The machine of the public demo was taken on an AMD EPYC 7763. Landed by its web address, it went on, now on an Intel Xeon 6975P-C. Pushed on from there, it was landed in ten more clusters: on AMD EPYC 7763, 9V45 and 9V74, and on Intel Xeon 8370C, 8573C and 6973P-C. In each it was landed twice the ordinary way and three times early, all from a folder beside it, where everything has arrived the moment it starts: 50 of 50 went on. Up to 0.3.5 such a machine was refused when its last server had a newer kernel than the next: it brought registers for features it was never shown, with nothing in them. Those are left out now.

For the film of this project it was done once more, and recorded. The demo's machine was landed by its web address on an Intel Xeon Platinum 8573C (140 MiB, 6.7 s) and pushed on from there while it ran. That push went on in a browser, with a shell open after 3.8 of 151 MiB, and in five of five other clusters: on AMD EPYC 7763 and 9V74, and on Intel Xeon 6975P-C.

**The same memory, seen from inside.** The shop of the demo picks its customers at random, but Node draws random numbers in advance. In two visits to the public demo's machine, in a time-lapse, all 566 orders that were compared were the same. So were those of the film's machine and of its copies in a tab and in five other clusters, after they had parted: 133 of 133. Whoever opens the demo's shop finds #42 Lars at the top, and then come #43 Ada, #44 Ada, #45 Jun, #46 Kaya, #47 Ivo, #48 Dana and #49 Mina, unless they buy something themselves.

**Starting early in a cluster** ([`proof/early-many.sh`](proof/early-many.sh)), over a line of 150 Mbit/s. All landed whole, on AMD EPYC and Intel Xeon:

| | Whole | Ran after | All here and an ordinary machine after | Held still for |
|---|---|---|---|---|
| Test machines | 40 of 40 | 2.6 to 3 s | 8.3 to 9.5 s | 0.2 to 1.5 s |
| Postgres with eight clients at full work | 10 of 10 | 14 s | 23 to 28 s | 1.8 to 2.9 s |

Over 60 Mbit/s ([`proof/early.sh`](proof/early.sh)), a machine with 167 MB to fetch ran after 4.7 s and answered its first command 6 s later. Landed the ordinary way it ran after 25 s. The same script tries what must never go wrong. A capture asked for too early waited, and a machine started from it was whole. A hibernation and a pause asked for too early were refused. A line that was dead for 12 s only made it take longer. When the line was lost for good, and when ferry was killed halfway, nothing wrong was saved, and the other machines on that worker ran on. Moving to another worker at that moment is refused in the same way, by the same check, but was not tried: that needs a cluster of two workers.

**The whole way**, in one cluster each of 0.1.20 and 0.1.21, by [`proof/round.sh`](proof/round.sh): installed by its installer, a machine made ready, pushed five times while it ran, landed five times, pushed on from where it had landed and landed again; then paused, hibernated and woken, captured, stopped and started like any other; and Ferry removed again, with nothing of it left.

**In a tab.** From one push, 119 everyday commands ran on the server and in the same machine open in real Chrome 159 ([`commands.yml`](.github/workflows/commands.yml)): text tools, archives, gcc and g++, git, Python, Perl, Node, OpenSSL. So did 19 for Postgres, with a client selling in it all the while. All 138 gave the same output, letter for letter, and ended the same way. That was run nine times, on machines from Intel and from AMD servers. And they last: seven times a Node and a Postgres machine each stayed open in real Chrome for 12 minutes, went on counting and selling, and their kernels had nothing to complain of. Longer times are tested faster than the clock: twelve machines lived an hour each in a time-lapse ([`tab/test/long.mjs`](tab/test/long.mjs), the tab's code run in Node) without a word from their kernels. The tab runs about 185 million instructions a second on an Apple M6 (in Node 26, whose engine is Chrome's).

**The public demo** ([`browsers.yml`](.github/workflows/browsers.yml)), at its real address on GitHub Pages, each time in a browser that had nothing of it:

| | Visits that went well | Shell open after | Its shop open after |
|---|---|---|---|
| Chrome | 10 of 10 | 0.6 to 0.7 s, the first 1.7 s | 1.2 to 1.3 s, the first 2.7 s |
| Chrome as on a phone | 10 of 10 | 0.8 to 1 s | 1.4 to 1.7 s |
| Firefox | 30 of 30 | 1.1 to 3.7 s, one 6.1 s | 2 to 2.9 s in the 10 where it was timed |
| Safari | 10 of 10 | 1.1 to 1.8 s, the first 3.2 s | 1.9 to 2.7 s, the first 4.1 s |
| Safari on an iPhone, in Apple's simulator | 10 of 10 | 1.9 to 4.1 s, the first 39 s | 2.7 to 9.1 s, the first 45 s |

Those browsers ran on GitHub's computers, close to the host. The first iPhone visit was slow because the simulator had only just started: the page had come after 0.2 s and stood still for 28. From a home line far away that gave 4 to 10 Mbit/s that hour, 10 of 10 visits in Chromium went well: the shell was open after 1.7 to 6.6 s and the shop after 3.4 to 7.9 s. When the host's cache is empty, the first visit takes longer: up to 25 s until the shop. A visit fetches about 10 MB of 152.

**On a bad line.** The page keeps what has come of every file, fetches over up to three connections at once, and says what it waits for. If nothing comes for half a minute it offers to try again. This was tried over a line that the Linux kernel makes bad ([`tab/test/line.sh`](tab/test/line.sh), [`lossy.yml`](.github/workflows/lossy.yml)), to a host that speaks HTTP/2 and paces itself by BBR, each visit with up to 300 s to open the shop, or 120 s where connections die:

| The line | Before, 0.3.3 | Now | Shell open after | Shop open after |
|---|---|---|---|---|
| 10 % of pings lost, 80 ms | 3 of 3 | 4 of 4 | 5 to 7 s | 11 to 14 s |
| 30 % lost, 80 ms | 3 of 3 | 4 of 4 | 7 to 12 s | 14 to 49 s |
| 30 % lost, 600 ms | 1 of 3 | 3 of 4 | 21 to 34 s | 32 to 58 s |
| 50 % lost, 80 ms | 0 of 3 | 2 of 4 | 13 to 71 s | 96 and 232 s |
| no loss, but one open connection after another goes dead, every 8 s | 2 of 4 | 6 of 6 | 5 s | 9 to 32 s |
| the same, every 3 s | 0 of 6 | 3 of 6 | 5 to 54 s | 72 to 108 s |

To a host that takes every lost packet for a full line (CUBIC), all of it takes much longer: at 10 % loss 35 s for the shell. With half of all pings lost, a machine often does not come; the page then says so.

**When the network goes away altogether.** The demo's page fetches only what its machine touches, so without a network it stands still at the first piece it lacks: in five tries that was after 1 to 99 s. Opened by its whole link, `https://iftikar0016.github.io/ferry/#shop.fOV…`, the page also fetches the rest, all 152 MiB, while the machine runs. Once all of it is here nothing more is fetched. So it was for the film: the tab had been in use for almost 4 minutes when that computer's network was switched off, and the shop sold on for the 172 s that were recorded, 81 orders, with 4.3 s at the most between two of them.

On hosts that lose, break off or delay answers ([`tab/test/host.mjs`](tab/test/host.mjs)) it was opened in all five browsers as well.

Known and not explained: in one of more than a hundred visits in the iPhone simulator, on a computer that was overloaded, the shop's own program died inside the machine. We could not make it happen again. Loading the page anew starts the machine as it was taken.

**How long until a shell is open in the tab.** The tab's own code, run in Node on the server, with the waits of three kinds of line put in:

| Machine, and all of it pressed | 40 Mbit/s, 50 ms away | 8 Mbit/s, 150 ms | 2.4 Mbit/s, 300 ms | Fetched until then |
|---|---|---|---|---|
| Alpine, 82 MB | 1.6 s | 4.0 s | 16 s | 3 to 4 MB in 1 to 3 requests |
| Node 24 on Debian, 520 MB | 3.4 s | 10 s | 30 s | 7 to 8 MB in 13 to 18 |
| Postgres 17 on Debian, 276 MB | 3.0 s | 10 s | 30 s | 8 MB in 3 |

Without learning at the push, the same three fetched 27, 36 and 44 MB in 94, 131 and 149 requests, one after another. In a Chromium beside the server the shell stood after 1 to 2 s. What is learned differs a little from push to push, and so do these numbers.

**What the pushed machine notices** ([`proof/pause.sh`](proof/pause.sh)). The demo's shop was asked for its state all the while, one question right after the other, some 3,000 a second. In 18 pushes on three computers its longest wait was 104 ms, and 35 to 71 ms in the other 17. Left alone, the same shop once took 19 to 61 ms. One of the 18 pushes took 42 s and not 6 to 9.

**The slow push, found and fixed** (after 0.3.6, not in a release yet). A copy that is tried out is told that its old connections are gone, and then gets a new one from Ferry. When it read the first only after the second, it dropped the new connection as well, without a word, and the push waited for it until its limit of 40 s. It takes a machine that is copied at a bad moment: 1 of 224 more pushes was slow, one of the 160 while the shop was being asked. A browser tab could hang the same way at its shell. Now the new connection waits until the machine has read that the old ones are gone. With that, none of another 224 pushes was slow. The machine of the slow push, tried 720 times each way on four of GitHub's computers, hung once before and never after; in a tab with its clock 22 to 40 times too fast, as on a very slow computer, 19 of 30 times before and never in 30 after. The machine of the public demo opened 30 of 30 times that way with the old page, too.

**Pushing again.** A test machine whose first push sent 88 MB in 5.6 s sent 5 to 5.5 MB in about 4 s each time after: 1 to 1.5 MB that had changed, and a new start for the page. Postgres under full load sent 595 MB in 27 s the first time, and 43 MB in 7.5 s the third. The machine runs on all the while.

## How it works

**Getting a running machine out of virtax whole.** virtax can capture a machine to a point and start others from it, inside one cluster. It has no way to take one out. A virtax worker keeps a few monitors waiting, each behind a socket, and hands one of them a machine when it is needed. Ferry puts sockets of its own in their places, for a few seconds, and asks the cluster for a copy of the machine. The worker hands that copy to Ferry as it would to its own monitor (a machine that is not Ferry's is passed on to the monitor that waited there): the state of the processors, the memory (read through virtax's own kernel module, by its public interface) and the disks (over vhost-user, from virtax's own storage server). No machine stops for it.

**Putting it into another.** The same the other way round. Ferry asks the second cluster for an empty machine of the same shape, is handed it, fills its memory and disks, and then has *the cluster* capture it. That makes a genuine virtax point, and virtax's own monitor starts the machine from it. What lands is a machine like any other: it can be captured, moved, hibernated and pushed on.

**Going on with another processor.** A machine is shown what its server's processor can do when it starts, and may rely on that ever after. Two servers of the same make and year, in two clouds, differ in what they hide. `ferry ready` starts a machine under virtax's own monitor with a filter that shows it x86-64-v3 and little more. Before it lands anywhere, Ferry compares what the machine was shown with what is there, then has KVM take the very state on trial. What cannot go on is refused before anything is fetched, in words, with an exit code of its own. Only registers that say nothing and that the other server does not know are left out.

**The browser.** The page runs the processor of [Bochs](https://bochs.sourceforge.io), compiled to WebAssembly, with a board of our own around it: the devices virtax's monitor gives a machine (disk, network card, vsock, memory, clock, interrupt controllers), taken up in the middle of what they were doing. It gets into the machine the way virtax does, by gRPC to the init that virtax puts into every machine, so a shell needs nothing prepared inside. A web server in the machine is shown beside the shell.

**Starting before it is all there.** A machine that goes on touches little of what it holds, scattered all over it. While a push reads the machine, a throwaway copy of it runs for a few seconds in the same software processor, opens a shell and asks its web servers for a page. Every page of memory and disk it touched goes into two small files, one for the shell and one for what came after, and the browser fetches those first. The rest comes when it is touched.

**Only what changed.** Memory and disks are cut into pieces of 64 KiB, named by a keyed hash. The next push under the same link finds the pieces that are there and sends the others.

## Build it

```
cargo build --release --target x86_64-unknown-linux-musl         # ferry
tab/build.sh native out/native                                    # what a push learns with
tab/build.sh web out/web                                          # the page's processor; needs Emscripten
```

[`check.yml`](.github/workflows/check.yml) has every step.

## Licences

Ferry is under the [Apache License 2.0](LICENSE). The page's `machine.wasm` and `ferry-learn` contain the processor of Bochs, © The Bochs Project, under the [GNU LGPL 2.1 or later](tab/LICENSE.bochs); `tab/build.sh` fetches its source at a fixed commit, applies [our few changes](tab/bochs.patch), and builds both again. The messages in `crates/dock/proto` describe virtax's own interfaces, as far as Ferry uses them.
