# Ferry

Ferry takes a running [virtax](https://virtax.dev) machine out of its cluster, while it runs: as a link, by a move to another cluster, or on a visit to a browser tab.

**[Try it now: a running server, inside your browser](https://iftikar0016.github.io/ferry/).** It is a small made-up web shop: its own program picks the customers. It ran on a server until Ferry took a copy, and in your tab it goes on: its badge, drawn at random when it started and kept only in memory, is still `amber-gull-548`. Buy something, look around in its shell, or break it: it is yours alone. That is a copy. To have a live server itself visit your tab takes [three steps](#try-a-visit-yourself-in-three-steps).

- **A link** (`ferry push`): a copy of the machine goes on wherever the link is opened. In a browser that is right there in the tab, with nothing to install and no server behind it. In another virtax cluster it is at full speed.
- **A move** (`ferry move`): the machine itself goes to another cluster. It keeps its address, and whoever is connected to it stays connected ([how](#moving-a-machine-to-another-cluster)). Behind a front, a small server of its own, its old server can be switched off afterwards ([how](#switching-the-old-server-off)).
- **A visit** (`ferry visit`): the live server itself runs in a browser tab for a while, its users stay connected, and then it comes home ([how](#a-visit-to-a-browser-tab)).

No program starts again. A counter counts on, a database keeps its clients, an open file stays open. Nothing of virtax is changed.

## The strongest points

- **From Intel to AMD, live.** A server with a busy Postgres moved from an Intel to an AMD server over the internet: held still for 0.41 s, the middle one of five moves, and no connection broke ([measured](#moving-measured)). The machine is restarted once beforehand, to make it ready. Moving a machine with its connections is no world first: that was done [in 2007](#earlier-work).
- **The old server can go.** On rented servers at Google a machine with a busy Postgres moved five times between Intel and AMD behind a [front](#switching-the-old-server-off). Then its old server was deleted for good, and the same 31 connections went on ([measured](#google-measured)).
- **Through a browser tab into another cluster.** A live server went into a tab and straight on to another cluster: 33 trips, 14 of them between Intel and AMD, and no connection broke ([measured](#visit-measured)).
- **22 visits in one hour, the same four clients.** They stayed connected through all of them ([measured](#hours-measured)).
- **A test for everyone:** open the [demo](https://iftikar0016.github.io/ferry/), look at its shop, and buy nothing. After #42 Lars the next "random" customers are Ada, Ada, Jun, Kaya, Ivo, Dana and Mina, for every visitor ([the next ones too](#the-customers), if you come to its shop later). The shop had drawn its random numbers in advance, and they came along in its memory.
- **What was hard:** getting a running machine out of a virtax that nobody changed, our own versions of virtax's devices in the tab, and keeping connections that virtax has forgotten ([how it works](#how-it-works)).
- **We broke 37 safety rules on purpose,** and the tests notice every one ([the list](#its-safety-rules-broken-on-purpose)).
- **We found something in virtax:** it refuses machines that could go on ([what we found](#what-we-found-in-virtax)).

## Contents

- **Start:** [Try a visit yourself](#try-a-visit-yourself-in-three-steps) · [What is new](#what-is-new) · [Which virtax](#which-virtax) · [Try it on your own cluster](#try-it-on-your-own-cluster)
- **Use:** [A move](#moving-a-machine-to-another-cluster) · [Switching the old server off](#switching-the-old-server-off) · [A visit](#a-visit-to-a-browser-tab) · [A link gives everything away](#a-link-gives-everything-away) · [What it cannot do](#what-it-cannot-do) · [Starting early](#starting-early-in-a-cluster)
- **Proof:** [What was measured](#what-was-measured): [the final test](#final-measured), [links](#links-measured), [in a tab](#tab-measured), [moves](#moving-measured), [without a restart](#asis-measured), [an old server that is gone](#front-measured), [at Google](#google-measured), [visits](#visit-measured), [programs nobody changed](#programs-measured), [one hour](#hours-measured), [power cuts](#power-measured), [more than one worker](#workers-measured) · [Safety rules, broken on purpose](#its-safety-rules-broken-on-purpose)
- **Inside:** [How it works](#how-it-works) · [What we found in virtax](#what-we-found-in-virtax) · [Earlier work](#earlier-work) · [Build it](#build-it) · [Licences](#licences)

## For judges

| The question | The short answer | Look here |
|---|---|---|
| What does it do with virtax? | It stands in for a worker's spare monitor, so that virtax itself hands it running machines and takes them back. It uses virtax's API, its kernel module, its storage server and its captures. | [How it works](#how-it-works), [`crates/dock`](crates/dock) |
| How hard is it? | A machine goes on in another cluster, on another maker's processor, and in software in a browser, in the middle of its work and with its connections. | [Moving](#moving-a-machine-to-another-cluster), [a visit](#a-visit-to-a-browser-tab), [`tab/machine`](tab/machine) |
| How was it tested? | On real clusters, in public runs, with clients outside that notice every connection that breaks and every confirmed write that is missing. Ferry, the browser, the line and the power were cut off on purpose. What failed is written down too. | [What was measured](#what-was-measured), [`proof`](proof) |

**Why someone needs it.** A fault that shows in one running machine can be handed on as that very machine, in the middle of what it was doing: whoever opens the link looks around in a copy, and the real one is not touched. A machine can move to another virtax cluster, or to another provider, without its programs starting again. And anyone can try a server that is ready and running, with nothing to install.

**Made for the [virtax holiday hackathon](https://virtax.dev/hackathon/)** (21 December 2026 to 2 January 2027). Everything in this repository was made during it: the [first commit](https://github.com/iftikar0016/ferry/commit/1126cfe) is of 25 December 2026. Not ours are the processor of Bochs, which the build fetches, and the libraries that `Cargo.toml` names.

## What is new

- **A running machine leaves its virtax cluster.** virtax moves machines between the workers of one cluster. As far as we know, no running machine had left one before.
- **A real server goes on in a browser tab.** Others start a system in a browser, or take up again what had run in one ([earlier work](#earlier-work)). This is an ordinary virtual machine that was running on a server a moment ago, in the middle of its work.
- **It starts before it has all arrived.** While a machine is pushed, a copy of it is tried out, to learn what a visitor needs first. A browser then fetches 3 to 12 MB to open a shell, out of up to 520. In another cluster, `ferry land --early` lets a machine run after its disks are there, while its memory still comes.

## Try a visit yourself, in three steps

A live server comes from a computer of GitHub's into your own browser tab, while clients outside stay connected to it. Then it goes home. You need a GitHub account and nothing else.

1. **[Fork this repository](https://github.com/iftikar0016/ferry/fork).** In your fork open *Actions*, and allow workflows with the green button.
2. **Choose *try* on the left, then *Run workflow*.** After about three minutes, or up to fifteen when Cloudflare is slow ([why](#link-takes)), the page of that run shows a link, under *your link*. If it says that Cloudflare gave no link, **start it again**: *Run workflow* once more.
3. **Open the link and press the button.** The server comes into your tab. *Send it home* takes it back, and so does closing the tab.

The page shows how many clients are connected, how many of their writes were confirmed, and how many are lost: that has to stay 0. Type `redis-cli monitor` in the shell there, and you see each write arrive in your browser.

- **What it is:** Redis as it comes from its own image, in a machine of virtax 0.1.25. Eight clients on the same computer, but outside of virtax, each count over one connection ([`try`](try)). Redis answers each write with the new count, so a lost one shows at once.
- **The link works once,** for whoever presses the button first, because others can read the log of a public run. If somebody is faster than you, start the workflow again.
- **It ends by itself** about 20 minutes after the start, and calls the server home before that. You have 12 minutes at least. Nothing is kept.
- **The way to you** is a [Quick Tunnel](https://developers.cloudflare.com/tunnel/get-started/quick-tunnels/) of Cloudflare's, as nobody can reach GitHub's computers from outside. Cloudflare sees your address, the page and those numbers. The server itself, with its memory and its disk, goes through it encrypted, and the key is behind the `#` of the link, which your browser sends to nobody. But the key is in the run's public log too, and the page comes through Cloudflare. So you trust Cloudflare not to read the one or change the other. There is nothing in this server but the counting.
- <a id="link-takes"></a>**How long the link takes** depends on Cloudflare. It gives a tunnel its name at once, but publishes that later: on 28 December after a few seconds in the morning, after 79 to 167 seconds in the afternoon, and after more than seven minutes in the evening ([test](https://github.com/iftikar0016/ferry/actions/runs/52344480067)), and once not within fourteen. Up to 0.5.2 we waited one minute for each tunnel, and so a try could end without a link ([run](https://github.com/iftikar0016/ferry/actions/runs/52330200510)). Now three are opened before anything else, and waited for up to 14 minutes. If even that is not enough, the run ends red and says so: start it again.

## Which virtax

**Ferry 0.6.0 is tested with virtax 0.1.25,** with everything we have ([the final test](#final-measured)). Use that version if you can. Ferry works beside virtax and relies on parts of it that nobody promised to keep, so another version may not fit: Ferry 0.5.0 does not work with virtax 0.1.24.

With virtax 0.1.24 a smaller part ran, and went as well: 25 visits, and landings that began early. [A small test](https://github.com/iftikar0016/ferry/actions/workflows/daily.yml) tries the newest virtax every day; when it is red, stay with 0.1.25.

To install exactly this version, take the installer of 0.1.25 and name the version in your `cluster.toml` as well:

```
curl -fsSLO https://storage.googleapis.com/virtax-releases/releases/0.1.25/virtax-install-linux-x86_64
curl -fsSL https://storage.googleapis.com/virtax-releases/releases/0.1.25/SHA256SUMS | sha256sum -c --ignore-missing
chmod +x virtax-install-linux-x86_64
```

```
[release]
url = "https://storage.googleapis.com/virtax-releases"
version = "0.1.25"
```

```
./virtax-install-linux-x86_64 up cluster.toml
```

On a Linux computer that you can throw away afterwards, `proof/cluster.sh 0.1.25` in this repository does all of it and makes a cluster of one server.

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

**3. Make the machine ready to travel.** This restarts it once, with a processor that nearly every server has. For a link that is only opened in browsers you can leave this out.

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

To try it without a push of your own, land the machine of the public demo. Its link was made before Ferry 0.3.7 and does not say what the machine may send to the outside, so Ferry asks first:

```
ferry land 'https://iftikar0016.github.io/ferry#shop.fOV19tF2CmD83f9STiLzPQ6Nicl6WaWDK9XK7KuJbcA' --as shop
```

`vx machine list` now shows it, a machine like any other. Over a slow line, add `--early`: the machine runs as soon as its disks are here (see [below](#starting-early-in-a-cluster)).

**7. Remove Ferry again.** Your machines stay.

```
ferry uninstall
```

Two more commands: `ferry look LINK` says what a link holds, and `ferry fits LINK` whether that machine can go on here.

## Moving a machine to another cluster

A link makes a copy. `ferry move` moves the machine itself: it keeps its address, and what the world has open to it goes on. On the new server, on a worker of the other cluster:

```
ferry receive --at 203.0.113.9
```

It prints one line to say on the old server. Whoever has that line can send this server one machine:

```
ferry move shop '203.0.113.9:7600#5c0a91be.…'
```

What happens then:

1. **The machine is copied while it runs,** memory and disks, and then again and again what it changed meanwhile.
2. **It is held still only for the last changes,** 0.14 to 1.64 seconds in our tests ([measured](#moving-measured)). Then it goes on at the new server, with its address, its memory and its disks as they were.
3. **The old server sends its packets after it.** The world still looks for the machine at its old place. What comes for it there goes over an encrypted line to its new place, and its answers go back the same way. New connections the machine opens itself leave by the new server.

**Without a front the old server has to stay on until its old connections end.** The same goes for the new ones that still come to the old address or its public ports. `ferry moves` says how many go on through it. Once you have pointed your names at the new cluster and none is left, `ferry moves --off shop` ends the forwarding, stops what is left there, and says that this server can be switched off. `ferry moves --end shop` does it at once, whoever still goes through.

### Without a restart, or made ready first

**Between servers with similar processors the machine moves as it is.** Before anything is copied, Ferry holds it still for a moment (0.02 to 0.04 s in our tests), reads what its processor was shown to have, and asks the new server. That one compares every feature, and gives the machine's state to a processor of its own that never runs. Then `ferry move` says one of three things:

- `shop can move as it is, to AMD EPYC 9V45: all that its processor was shown to have is there`, and the move goes on.
- It lacks something there. Ferry names it, says that nothing was copied, and that `ferry ready shop` helps, which restarts it once. The machine runs on where it is. The new server still waits, so the same `ferry move` can be said again after that.
- It lacks something that `ferry ready` would not help with either. Then it can go to another server only.

`ferry ready` stays the way for a move between Intel and AMD, or to a server with an older processor.

### There are never two of it

The new server gets the machine held still and may not let it go on before the old one says so. The old one first writes down for good that the machine is gone. If Ferry is killed or the line is cut before that, the machine goes on at its old place. After that it goes on at the new one, as soon as the new server hears it. Until it is known to run there, the old one stays paused, and what it would send reaches nobody even if somebody resumed it. If one of the two servers is lost for ever in that very moment, only you can know: `ferry moves --take-back shop` on the old one, or `ferry moves --take-over shop` on the new one, lets it go on there.

What it needs, and what it cannot do:

- **What counts is what the machine was shown when it was last started,** and that is all its server's processor can do. So it goes to the same model, or to one that has more, in the same maker's line. Clouds hide different things on the same model, so only the check knows.
- **What Ferry does not know, it refuses.** A leaf of the processor's description that this Ferry has no rule for has to be the same on both servers.
- **The machine's kernel keeps the guards it chose.** Linux looks once, when it starts, which faults of its processor it has to guard against, such as Meltdown. After a move to another model it goes on with the old choice, and may lack a guard that the new processor needs, until it is started anew. Ferry says so when the models differ. The same is true after `ferry ready`, and was before.
- Both servers need the same version of Ferry. 0.6.0 and 0.5.x do not move machines to each other, and say so.
- A machine that waits for its tab (`ferry visit`) does not move before that visit is ended.
- Both servers run Linux 6.6 or newer with systemd. The old one reaches the new one at one UDP port, 7600 if you name no other.
- The new cluster needs the machine's address to be free, in a network that has it. Ferry makes one with the same range when there is none.
- Machines with one network card, for now. Its public ports and names in the old cluster stay there; set them anew in the other.
- A machine that writes faster than the line carries is slowed down for the last moments.
- What goes through the old server waits while that is off, and breaks if it stays off. After a restart Ferry takes the forwarding up again by itself, and virtax brings the old machine back paused, so leave it so.
- While Ferry copies it, virtax's own move of the same machine would take changes from it. Ferry notices, and the machine stays where it is.

### Switching the old server off

After a move the old server has to stay on, because the old connections still come to its address. If the machine stands behind a **front** from the start, that ends. A front is one more small Linux server. Clients connect to its address, and it sends their packets on to whatever server the machine is on. It needs no virtax.

On the front:

```
ferry front --at 198.51.100.7
```

It prints one line to say on the machine's server, with the ports that are to be open:

```
ferry behind shop '198.51.100.7:7700#0000165e.…' --open 5432 --open 443:8443
```

From then on clients reach the machine at `198.51.100.7:5432`. A move is the same as before (`ferry receive` on the new server, `ferry move` on the old one), and then, on the old server:

```
ferry moves --off shop
```

It says what still needs this server, waits until nothing does, and then says that it can be switched off. A connection that is just ending counts until Linux in the machine has forgotten it, so that takes a minute or a little more.

What happens:

1. **The front changes one address and nothing else.** It writes the machine's address over its own, leaves the client's address as it is, and sends the packet through an encrypted line. So the machine sees who its clients are, and the front has no connections to remember. It can be started anew and they go on.
2. **Before the machine is copied, the new server gets a line of its own to the front.** If it does not reach the front, nothing is moved.
3. **The front follows, it does not decide.** Whose the machine is, the two servers settle between them, as with every move. Once it runs at the new server, that one tells the front, and the front sends there from the next packet on. Until then the old server passes on what still comes to it. So nothing waits for the front, and Ferry can be killed or a line cut at any step.
4. **The old server is asked for only as long as it is needed.** Two kinds of connections do not come by the front: those that clients opened to the old server's own address, and those that the machine opened itself. They go on through the old server, as before. Ferry counts them, also the ones that say nothing. It asks the machine about each of them, with an empty packet, so that one that ended long ago does not count.

What it costs, and what it cannot do:

- **Clients have to use the front's address from the start.** Whoever connects to the server itself needs that server.
- **The front has to stay on.** If it is off, those who come by it wait, and after some time their connections break. It is one more server to look after.
- **Every packet takes a detour** over the front and back. A short question to Postgres takes about as much longer as a packet needs between the front and the server and back: 1.0 ms in place of 0.2 where the front was 0.8 ms away, and 17 to 50 ms where it was 20 to 46 ms away. So the front belongs near its servers or near its clients.
- **Connections that the machine opened itself end with the old server.** Most programs open them again. `ferry moves` lists them, so that you can decide.
- The front has to be reached at one UDP port (7700) by every server the machine moves to, and at the ports you name by the clients. Everything else on it stays as it was.
- IPv4, TCP and UDP. A UDP packet that is too large for one piece (more than 1,422 bytes) does not get through.
- One machine for one line of `ferry front`. Several machines can stand behind the same front, with other ports.
- A connection between the machine and a neighbour in its old cluster that began before `ferry behind`, and has said nothing since, is not known to Ferry.
- **The front follows Ferry's moves only.** If virtax itself moves the machine to another worker of its cluster, those who come by the front do not reach it there.
- **A machine behind a front cannot visit a browser tab yet.** `ferry visit` refuses it, and `ferry behind` refuses one that is on a visit or waits for its tab. When a machine comes home from a tab it gets a new port, and until the front's programs are there again its clients would lose their connections.

## A visit to a browser tab

`ferry visit` sends no copy. The live machine itself goes into a browser tab, while people are connected to it, runs there for a while, and comes home.

```
ferry visit shop
```

It prints a link. Whoever opens it has the machine in their browser. The button on the page sends it home, and so does closing the tab, or `ferry visits --home shop` on the server.

What happens then:

1. **It is copied into the tab while it runs,** its memory first, and then what it changed meanwhile. It is held still only for the last changes.
2. **Its server passes on what the world sends it.** The connections, the address and the public ports stay as they are. The answers come from the tab.
3. **The tab tells its server everything the machine changes,** in rounds, many times a second. The server holds each answer back until it has the whole round before it. So nobody outside ever hears of something that only the tab knows.
4. **It comes home** while it still runs in the tab, and is held still only for the last round. If the tab is closed, crashes or loses its line, the server goes on from the last whole round.

**There are never two of it.** Everything the machine says goes through its server. Once that has decided to go on by itself, it lets nothing out that still comes from the tab.

**Straight on to another cluster:** while the machine is in the tab, `ferry move shop '…'` takes it from there to the server that said `ferry receive`.

What it needs, and what it cannot do:

- **Machines with one processor and one network card.** They need not be made ready, except to go on to another cluster.
- **It is much slower in the tab** than on its server, as every machine in a tab is ([measured](#visit-measured)).
- **The old server has to stay on,** and the line to it has to hold. Everything goes through it.
- **If that server loses its power during a visit,** the machine starts anew when the server is back, by itself, from its disks as they were at the last round. Whatever a program had flushed to its disk before it confirmed something is there ([measured](#power-measured)). What was only in the machine's memory is gone, and connections break, as with every power cut. For this the server writes what the machine writes in the tab to its own disk before the answers go out.
- **Only in a cluster with one worker.** To take the machine home virtax has to stop it and start it again. A stopped machine belongs to no worker, and virtax starts it on any that has room. Usually that is the old one, but nothing promises it, and only the old one has the visit. `ferry visit` refuses in a larger cluster. [What we tried](#workers-measured).
- The server needs room for a second copy of the machine's memory and disks meanwhile.
- While a machine is away, virtax shows it as paused, and `vx machine exec` does not reach it.
- The page is served on this computer alone unless you say `--listen`. What goes over the line is encrypted with the key in the link, but the page itself is not: put it behind a web server with `https` for use over the internet, and say its address with `--at`.
- Should the machine ever not come home, `ferry visits` says why. `ferry visits --give-up shop` then lets it go on without what it did in the tab.

## A link gives everything away

Whoever has the link has the machine: its memory and its disks, with every password and key in them. Ferry says so and asks before it makes one.

The files themselves are encrypted. The key is only in the link, after the `#`, and a browser sends that part to no server.

## What it cannot do

- **Between Intel and AMD, or to an older processor, the machine has to be made ready first**, which restarts it once ([more](#without-a-restart-or-made-ready-first)). A browser tab takes it as it is.
- **In a tab, only machines with one processor run.** They have no network to the outside, and they are 30 to 60 times slower than on the server: four small jobs that took 0.09 to 0.26 s there took 3.4 to 10 s in the tab. A shell, a small web server and a database answer well. Building a large program does not.
- **The tab needs a browser from the last few years:** Chrome or Edge 112, Firefox 121, Safari 18.2, or newer.
- **Its rules for what it may send to the outside come along** since 0.3.7. A link made before does not have them: `land` says so and asks, or needs `--yes`.
- **A machine that lands from a link gets a new address.** Connections to the outside have to be made again. Those inside the machine go on. To keep them, [move it](#moving-a-machine-to-another-cluster).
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

Everything here was run, not estimated. The [proof](proof) and [tab/test](tab/test) folders have the programs. A number is linked to the public run on GitHub's computers that it comes from, or, where it was measured elsewhere, to the program that measured it. Among [all runs](https://github.com/iftikar0016/ferry/actions) are failed ones: the earlier ones are from development, and where a red one counts here, it says so. GitHub keeps the logs for 90 days.

<a id="final-measured"></a>**The final test of 0.6.0, on virtax 0.1.25.** Everything was run once more on exactly its code. This counts what the logs show, not how many jobs were green.

| What | How much | Broke or lost | Run |
|---|---|---|---|
| Visits, with Postgres at work: short ones, three of 10 minutes, on a slow line and on a far one | 65 | 0 of 260 connections, 0 of 2,543,979 writes | [visits, red](https://github.com/iftikar0016/ferry/actions/runs/52347093096) |
| Visits on a far line in which 24 MiB were read from the disk for the first time | 9 | 0 of 36 connections, 0 of 1,055,736 writes | the same |
| First visits of machines that had only just been made | 72 | 0 of 288 connections, 0 of 1,241,079 writes | the same |
| Visits in which Ferry, the browser or the line was killed or cut, or the machine switched off | 51 | 0 of 188 connections, 0 of 671,611 writes | the same |
| From the tab on to another cluster, 7 of them killed or cut | 14 | 0 of 56 connections, 0 of 428,307 writes | the same |
| Visits and moves of nginx, Redis and OpenSSH as they come | 24 and 12 | 0 of 228 clients | the same |
| Moves to another cluster, three of them compared byte for byte ([how](#moving-measured)) | 21 | 0 of 608 connections, 0 of 361,415 writes | [moves](https://github.com/iftikar0016/ferry/actions/runs/52347124447) |
| Moves without a restart, or refused and then made ready ([how](#asis-measured)) | 4 and 2 | 0 of 256 connections, 0 of 277,927 writes | the same |
| Moves in which Ferry was killed or its line cut | 48 | 0 of 192 connections, 0 of 1,028,439 writes | the same |
| Moves behind a [front](#front-measured), and its old server ended or cut off | 7 | 0 of 63 connections, 0 of 224 clients that came and went, 0 of 182,731 writes | [front, red](https://github.com/iftikar0016/ferry/actions/runs/52347112982) |
| The same, with Ferry killed or a line cut on one of the three servers | 55 | 0 of 220 connections, 0 of 417,872 writes | the same, and [one part again](https://github.com/iftikar0016/ferry/actions/runs/52359970195) |
| Power cuts during a visit | 30 | 0 of 14,908 rows | [power, red](https://github.com/iftikar0016/ferry/actions/runs/52347101072) |
| Commands in a tab and on the server | 138 | all the same | [commands](https://github.com/iftikar0016/ferry/actions/runs/52347809419) |

- **Also green:** landings that began early, on [0.1.25](https://github.com/iftikar0016/ferry/actions/runs/52347815700) and [0.1.24](https://github.com/iftikar0016/ferry/actions/runs/52352172621); [the whole way](https://github.com/iftikar0016/ferry/actions/runs/52347822286); [33 rules](https://github.com/iftikar0016/ferry/actions/runs/52347116676) and five more of a visit, each broken on purpose and noticed, and the four that need three computers ([1](https://github.com/iftikar0016/ferry/actions/runs/52360677677), [2](https://github.com/iftikar0016/ferry/actions/runs/52360687830), [3](https://github.com/iftikar0016/ferry/actions/runs/52360695285), [4](https://github.com/iftikar0016/ferry/actions/runs/52360703165), each red as it has to be); the demo in [five browsers](https://github.com/iftikar0016/ferry/actions/runs/52352156639) and on [bad lines](https://github.com/iftikar0016/ferry/actions/runs/52352162268); the [one-click try](#try-a-visit-yourself-in-three-steps) with a visitor who [sends the server home](https://github.com/iftikar0016/ferry/actions/runs/52352200159), one who [closes the tab](https://github.com/iftikar0016/ferry/actions/runs/52360533006), and [none at all](https://github.com/iftikar0016/ferry/actions/runs/52352217810); and on virtax 0.1.24 another 25 visits.
- **Why the visits are red: the machine's clock.** In two of the 65 it was 0.26 and 0.37 s behind afterwards, and the test allows 0.25 s. Its time of day was right. Ferry sets the clock forward to the moment at which the machine should go on at home, and reckons with 0.08 s for the last step. Those two servers were slow, and needed longer. To the machine that is like standing still for a moment longer.
- **Why the front is red:** one part tested nothing, as its three computers were not given at the same time. It was run again.
- **Why the power cuts are red:** 48 of the 66 jobs got a computer without a processor of Intel's, and tested nothing. And new machines fell silent on two computers with a Xeon Platinum 8573C: one before Ferry had done anything with it, and 3 of 10 on their first visit. That was probably the memory of the test servers ([see below](#power-measured)).
- **One green job had tested nothing:** the hour of moves without a restart had got two processors between which that cannot be. It was run again on 16 pairs, and five fitted ([run](https://github.com/iftikar0016/ferry/actions/runs/52360521307), [run](https://github.com/iftikar0016/ferry/actions/runs/52363206726), red for the others): on each the same machine moved four times in 11 minutes. Of 1,025 clients that came and went none broke, and of 837,171 rows none was lost. Such a job is red from now on.
- **One of the four tries ended without a link:** [Cloudflare](https://github.com/iftikar0016/ferry/actions/runs/52352209014) had not published the name of any of three tunnels in 14 minutes.
- **Moves of Postgres at full work** between AMD servers were held still for 0.49 s, the middle one of ten, and for 0.57 s at worst.
- **The same test of 0.5.2 on virtax 0.1.25** broke and lost nothing either: [visits](https://github.com/iftikar0016/ferry/actions/runs/52286167815), [moves](https://github.com/iftikar0016/ferry/actions/runs/52286285877), and [power cuts](https://github.com/iftikar0016/ferry/actions/runs/52286277291), red as here.

<a id="links-measured"></a>**Into another cluster.** A server of ours at Google (Intel Cascade Lake) pushed running machines at different moments: test machines, and Postgres 17 with eight clients of pgbench at full work. They were landed in 14 clusters that `proof/cluster.sh` had just made on computers of GitHub's.

| virtax there | Landed on | Test machines | Postgres under load | Run |
|---|---|---|---|---|
| 0.1.19 | AMD EPYC 9V45 | 20 of 20 whole | 1 of 1 whole | [run](https://github.com/iftikar0016/ferry/actions/runs/51792395499) |
| 0.1.19 | Intel Xeon 6973P-C | 20 of 20 whole | 1 of 1 whole | [run](https://github.com/iftikar0016/ferry/actions/runs/51792395499) |
| 0.1.21 | Intel Xeon 6975P-C | 20 of 20 whole | 1 of 1 whole | [run](https://github.com/iftikar0016/ferry/actions/runs/51796636045) |
| 0.1.21 | AMD EPYC 9V74 | 20 of 20 whole | 0 of 1: it did not answer the test, see below | [the same, red](https://github.com/iftikar0016/ferry/actions/runs/51796636045) |
| 0.1.21 | AMD EPYC 9V45, twice | 8 of 8 whole | 12 of 12 whole | [one](https://github.com/iftikar0016/ferry/actions/runs/51798460357), [two](https://github.com/iftikar0016/ferry/actions/runs/51802727974) |
| 0.1.21 | AMD EPYC 7763, three times | 12 of 12 whole | 18 of 18 whole | [one](https://github.com/iftikar0016/ferry/actions/runs/51798460357), [two](https://github.com/iftikar0016/ferry/actions/runs/51802727974) |
| 0.1.21 | AMD EPYC 7763, 9V74 and 9V45, with Ferry 0.3.0 | 60 of 60 whole | 15 of 15 whole | [run](https://github.com/iftikar0016/ferry/actions/runs/51837530701) |
| 0.1.21 | Intel Xeon 8573C, twice, with Ferry 0.3.0 | 8 of 8 whole | 12 of 12 whole | [run](https://github.com/iftikar0016/ferry/actions/runs/51835181095) |

A test machine of 80 MB went on after 2 to 6 s. *Whole* means: the same secret in memory; a counter that goes on from where it was; the SHA-256 of a file in memory and of one on disk, read again from below the cache; and a log on disk without a gap. For Postgres: the four sums that every transaction of pgbench keeps equal are equal, all eight clients still work, and Postgres's own checker (`pg_amcheck --heapallindexed`) finds every table and index whole.

The one that is missing: a worker of 0.1.21 puts its own, newer init into a machine that comes from an older virtax, within the first seconds, and our question fell into that moment. The test then took the machine away without a second look, so we do not count it as whole. Since then the test asks again. It had to ten times in the five clusters after that ([one](https://github.com/iftikar0016/ferry/actions/runs/51798460357), [two](https://github.com/iftikar0016/ferry/actions/runs/51802727974)), and each of those machines was whole.

In seven of the clusters one more machine stayed for seven minutes, since there are things Linux asks of its processor only every five. All seven were whole, and their kernels had nothing to complain of ([one](https://github.com/iftikar0016/ferry/actions/runs/51802727974), [two](https://github.com/iftikar0016/ferry/actions/runs/51835181095), [three](https://github.com/iftikar0016/ferry/actions/runs/51837530701)).

Before `ferry ready`, 120 landings in six clusters on the same kinds of computers were all refused ([one](https://github.com/iftikar0016/ferry/actions/runs/51783732253), [two](https://github.com/iftikar0016/ferry/actions/runs/51784009722)), clearly and before the machine was fetched: each of them hides something our server shows.

**Between AMD and Intel**, with Ferry 0.3.6. The machine of the public demo was taken on an AMD EPYC 7763. Landed by its web address, it went on, now on an Intel Xeon 6975P-C. Pushed on from there, it was landed in ten more clusters: on AMD EPYC 7763, 9V45 and 9V74, and on Intel Xeon 8370C, 8573C and 6973P-C. In each it was landed twice the ordinary way and three times early, all from a folder beside it, where everything has arrived the moment it starts: 50 of 50 went on ([run](https://github.com/iftikar0016/ferry/actions/runs/51943011653)). Up to 0.3.5 such a machine was refused when its last server had a newer kernel than the next: it brought registers for features it was never shown, with nothing in them. Those are left out now.

For the film of this project it was done once more, and recorded. The demo's machine was landed by its web address on an Intel Xeon Platinum 8573C (140 MiB; 6.7 s in the recording) and pushed on from there while it ran ([run](https://github.com/iftikar0016/ferry/actions/runs/51949422111)). That push went on in a browser, with a shell open after 3.8 of 151 MiB, and in five of five other clusters: on AMD EPYC 7763 and 9V74, and on Intel Xeon 6975P-C ([run](https://github.com/iftikar0016/ferry/actions/runs/51950913844)).

<a id="the-customers"></a>**The same memory, seen from inside.** The shop of the demo picks its customers at random, but Node draws random numbers in advance. In two visits to the public demo's machine, in a time-lapse, all 566 orders that were compared were the same ([`tab/test/in-node.mjs`](tab/test/in-node.mjs) opens a machine so, on any computer). So were those of the film's machine and of its copies in a tab and in five other clusters, after they had parted: 133 of 133. (The machines are those of [this run](https://github.com/iftikar0016/ferry/actions/runs/51950913844); the orders were compared on a computer of ours.)

The shop's page shows its last nine orders, and a new one comes every two seconds of the machine's time. These are the customers from #42 on, unless you buy something yourself:

> 42 Lars, 43 Ada, 44 Ada, 45 Jun, 46 Kaya, 47 Ivo, 48 Dana, 49 Mina, 50 Hana, 51 Otto, 52 Elif, 53 Jun, 54 Lars, 55 Kaya, 56 Hana, 57 Priya, 58 Noor, 59 Chidi, 60 Ada, 61 Otto, 62 Bram, 63 Dana, 64 Elif, 65 Ivo

**Starting early in a cluster** ([`proof/early-many.sh`](proof/early-many.sh)), over a line of 150 Mbit/s. All landed whole, on AMD EPYC and Intel Xeon:

| | Whole | Ran after | All here and an ordinary machine after | Held still for |
|---|---|---|---|---|
| Test machines ([one](https://github.com/iftikar0016/ferry/actions/runs/51832372132), [two](https://github.com/iftikar0016/ferry/actions/runs/51834280249)) | 40 of 40 | 2.6 to 3 s | 8.3 to 9.5 s | 0.2 to 1.5 s |
| Postgres with eight clients at full work ([one](https://github.com/iftikar0016/ferry/actions/runs/51832372132), [two](https://github.com/iftikar0016/ferry/actions/runs/51834280249)) | 10 of 10 | 14 s | 23 to 28 s | 1.8 to 2.9 s |

Over 60 Mbit/s ([`proof/early.sh`](proof/early.sh)), a machine with 167 MB to fetch ran after 4.7 s and answered its first command 6 s later. Landed the ordinary way it ran after 25 s ([run](https://github.com/iftikar0016/ferry/actions/runs/51832445102)). The same script tries what must never go wrong (last [run](https://github.com/iftikar0016/ferry/actions/runs/51970374488)). A capture asked for too early waited, and a machine started from it was whole. A hibernation and a pause asked for too early were refused. A line that was dead for 12 s only made it take longer. When the line was lost for good, and when ferry was killed halfway, nothing wrong was saved, and the other machines on that worker ran on. Moving to another worker at that moment is refused in the same way, by the same check, but was not tried: that needs a cluster of two workers.

**The whole way**, in one cluster each of 0.1.20 and 0.1.21, by [`proof/round.sh`](proof/round.sh) ([run](https://github.com/iftikar0016/ferry/actions/runs/51908458289)): installed by its installer, a machine made ready, pushed five times while it ran, landed five times, pushed on from where it had landed and landed again; then paused, hibernated and woken, captured, stopped and started like any other; and Ferry removed again, with nothing of it left.

<a id="tab-measured"></a>**In a tab.** From one push, 119 everyday commands ran on the server and in the same machine open in real Chrome 159 ([`commands.yml`](.github/workflows/commands.yml)): text tools, archives, gcc and g++, git, Python, Perl, Node, OpenSSL. So did 19 for Postgres, with a client selling in it all the while. All 138 gave the same output, letter for letter, and ended the same way. That was run nine times, on machines from Intel and from AMD servers ([1](https://github.com/iftikar0016/ferry/actions/runs/51817652771), [2](https://github.com/iftikar0016/ferry/actions/runs/51820410455), [3](https://github.com/iftikar0016/ferry/actions/runs/51823285909), [4](https://github.com/iftikar0016/ferry/actions/runs/51834280239), [5](https://github.com/iftikar0016/ferry/actions/runs/51900892813), [6](https://github.com/iftikar0016/ferry/actions/runs/51907492232), [7](https://github.com/iftikar0016/ferry/actions/runs/51908458163), [8](https://github.com/iftikar0016/ferry/actions/runs/51917917084), [9](https://github.com/iftikar0016/ferry/actions/runs/51920657001); the first, second and eighth are red for what else they tried: the long stay in its first form, and a time-lapse that did not know a new part of the page). And they last: seven times a Node and a Postgres machine each stayed open in real Chrome for 12 minutes, went on counting and selling, and their kernels had nothing to complain of (in runs 3 to 9). Longer times are tested faster than the clock: twelve machines lived an hour each in a time-lapse ([`tab/test/long.mjs`](tab/test/long.mjs), the tab's code run in Node) without a word from their kernels, two in each of six runs ([1](https://github.com/iftikar0016/ferry/actions/runs/51834280239), [2](https://github.com/iftikar0016/ferry/actions/runs/51900892813), [3](https://github.com/iftikar0016/ferry/actions/runs/51907492232), [4](https://github.com/iftikar0016/ferry/actions/runs/51908458163), [5](https://github.com/iftikar0016/ferry/actions/runs/51920657001), [6](https://github.com/iftikar0016/ferry/actions/runs/51970353898)). The tab runs about 185 million instructions a second on an Apple M6 (in Node 26, whose engine is Chrome's, by [`tab/test/in-node.mjs`](tab/test/in-node.mjs)).

**The public demo** ([`browsers.yml`](.github/workflows/browsers.yml)), at its real address on GitHub Pages, each time in a browser that had nothing of it ([all five](https://github.com/iftikar0016/ferry/actions/runs/51908458270), and [20 more in Firefox](https://github.com/iftikar0016/ferry/actions/runs/51908458141)):

| | Visits that went well | Shell open after | Its shop open after |
|---|---|---|---|
| Chrome | 10 of 10 | 0.6 to 0.7 s, the first 1.7 s | 1.2 to 1.3 s, the first 2.7 s |
| Chrome as on a phone | 10 of 10 | 0.8 to 1 s | 1.4 to 1.7 s |
| Firefox | 30 of 30 | 1.1 to 3.7 s, one 6.1 s | 2 to 4.5 s, one 8.2 s and one 12.4 s |
| Safari | 10 of 10 | 1.1 to 1.8 s, the first 3.2 s | 1.9 to 2.7 s, the first 4.1 s |
| Safari on an iPhone, in Apple's simulator | 10 of 10 | 1.9 to 4.1 s, the first 39 s | 2.7 to 9.1 s, the first 45 s |

Those browsers ran on GitHub's computers, close to the host. The first iPhone visit was slow because the simulator had only just started: the page had come after 0.2 s and stood still for 28. From a home line far away that gave 4 to 10 Mbit/s that hour, 10 of 10 visits in Chromium went well ([`tab/test/browser.mjs`](tab/test/browser.mjs), no public run): the shell was open after 1.7 to 6.6 s and the shop after 3.4 to 7.9 s. When the host's cache is empty, the first visit takes longer: up to 25 s until the shop. A visit fetches about 10 MB of 152.

**On a bad line.** The page keeps what has come of every file, fetches over up to three connections at once, and says what it waits for. If nothing comes for half a minute it offers to try again. This was tried over a line that the Linux kernel makes bad ([`tab/test/line.sh`](tab/test/line.sh), [`lossy.yml`](.github/workflows/lossy.yml)), to a host that speaks HTTP/2 and paces itself by BBR, each visit with up to 300 s to open the shop, or 120 s where connections die. Before: [loss](https://github.com/iftikar0016/ferry/actions/runs/51915623686), [every 8 s](https://github.com/iftikar0016/ferry/actions/runs/51917166172), [every 3 s](https://github.com/iftikar0016/ferry/actions/runs/51915877426). Now: [loss](https://github.com/iftikar0016/ferry/actions/runs/51920851932), [every 8 s](https://github.com/iftikar0016/ferry/actions/runs/51922090936), [every 3 s](https://github.com/iftikar0016/ferry/actions/runs/51922090719).

| The line | Before, 0.3.3 | Now | Shell open after | Shop open after |
|---|---|---|---|---|
| 10 % of pings lost, 80 ms | 3 of 3 | 4 of 4 | 5 to 7 s | 11 to 14 s |
| 30 % lost, 80 ms | 3 of 3 | 4 of 4 | 7 to 12 s | 14 to 49 s |
| 30 % lost, 600 ms | 1 of 3 | 3 of 4 | 21 to 34 s | 32 to 58 s |
| 50 % lost, 80 ms | 0 of 3 | 2 of 4 | 13 to 71 s | 96 and 232 s |
| no loss, but one open connection after another goes dead, every 8 s | 2 of 4 | 6 of 6 | 5 s | 9 to 32 s |
| the same, every 3 s | 0 of 6 | 3 of 6 | 5 to 54 s | 72 to 108 s |

To a host that takes every lost packet for a full line (CUBIC), all of it takes much longer: at 10 % loss 34 to 39 s for the shell ([run](https://github.com/iftikar0016/ferry/actions/runs/51915279988)). With half of all pings lost, a machine often does not come; the page then says so.

**When the network goes away altogether.** The demo's page fetches only what its machine touches, so without a network it stands still at the first piece it lacks: in five tries that was after 1 to 99 s (on a computer of ours, no public run). Opened by its whole link, `https://iftikar0016.github.io/ferry/#shop.fOV…`, the page also fetches the rest, all 152 MiB, while the machine runs. Once all of it is here nothing more is fetched. So it was for the film: the tab had been in use for almost 4 minutes when that computer's network was switched off, and the shop sold on for the 172 s that were recorded, 81 orders, with 4.3 s at the most between two of them. That was recorded on a computer of ours; the film is the evidence.

On hosts that lose, break off or delay answers ([`tab/test/host.mjs`](tab/test/host.mjs)) it was opened in all five browsers as well ([run](https://github.com/iftikar0016/ferry/actions/runs/51915663877)).

**The demo got practice that your own link does not.** Before it was published, real Chrome visited it five times ([`demo/soon.mjs`](demo/soon.mjs)), and every piece that those visits had to wait for lies ready in files of its own, for the page to fetch first. A link that `ferry push` makes has only what its own trial copy touched. So expect your own to open somewhat more slowly than the times above, above all on a bad line; the table further down shows links without that practice.

Known and not explained: in one of more than a hundred visits in the iPhone simulator, on a computer that was overloaded, the shop's own program died inside the machine. We could not make it happen again. Loading the page anew starts the machine as it was taken.

**How long until a shell is open in the tab.** The tab's own code, run in Node on the server, with the waits of three kinds of line put in ([`tab/test/in-node.mjs`](tab/test/in-node.mjs) with `DELAY` and `RATE`, no public run):

| Machine, and all of it pressed | 40 Mbit/s, 50 ms away | 8 Mbit/s, 150 ms | 2.4 Mbit/s, 300 ms | Fetched until then |
|---|---|---|---|---|
| Alpine, 82 MB | 1.6 s | 4.0 s | 16 s | 3 to 4 MB in 1 to 3 requests |
| Node 24 on Debian, 520 MB | 3.4 s | 10 s | 30 s | 7 to 8 MB in 13 to 18 |
| Postgres 17 on Debian, 276 MB | 3.0 s | 10 s | 30 s | 8 MB in 3 |

Without learning at the push, the same three fetched 27, 36 and 44 MB in 94, 131 and 149 requests, one after another. In a Chromium beside the server the shell stood after 1 to 2 s. What is learned differs a little from push to push, and so do these numbers.

**What the pushed machine notices** ([`proof/pause.sh`](proof/pause.sh)). The demo's shop was asked for its state all the while, one question right after the other, some 3,000 a second. In 18 pushes on three computers its longest wait was 104 ms, and 35 to 71 ms in the other 17. Left alone, the same shop once took 19 to 61 ms. One of the 18 pushes took 42 s and not 6 to 9 ([run](https://github.com/iftikar0016/ferry/actions/runs/51957714014)).

**The slow push, found and fixed** in 0.3.7. A copy that is tried out is told that its old connections are gone, and then gets a new one from Ferry. When it read the first only after the second, it dropped the new connection as well, without a word, and the push waited for it until its limit of 40 s. It takes a machine that is copied at a bad moment: 1 of 224 more pushes was slow, one of the 160 while the shop was being asked ([run](https://github.com/iftikar0016/ferry/actions/runs/51966768560)). A browser tab could hang the same way at its shell. Now the new connection waits until the machine has read that the old ones are gone. With that, none of another 224 pushes was slow ([run](https://github.com/iftikar0016/ferry/actions/runs/51970023401)). The machine of the slow push, tried 720 times each way on four of GitHub's computers, hung once before and never after ([run](https://github.com/iftikar0016/ferry/actions/runs/51971331907)); in a tab with its clock 22 to 40 times too fast, as on a very slow computer, 19 of 30 times before and never in 30 after ([`tab/test/in-node.mjs`](tab/test/in-node.mjs) with `PACE`, no public run). The machine of the public demo opened 30 of 30 times that way with the old page, too.

<a id="moving-measured"></a>**Moving a machine** ([`proof/move`](proof/move)). All of this is from [one run](https://github.com/iftikar0016/ferry/actions/runs/52050533201) of the released code, by the workflow [`move.yml`](.github/workflows/move.yml), which fails for every connection, write or byte that is not as it has to be. Each part had two of GitHub's computers with a virtax cluster of their own and nothing shared, joined over the open internet by a path they found through GitHub's network. Where two found none, two others tried. That happened once in this run. Clients outside the old cluster held 24 connections: 20 conversations, three large downloads and one that the machine had opened itself. Every answer carries a hash of all before it, so a lost or doubled byte would show.

| The machine | Servers | Moves | Held still, the middle one | The worst | Longest wait of any client | Connections broken |
|---|---|---|---|---|---|---|
| Only talks to its clients | AMD to AMD, 1 ms apart | 8 | 0.16 s | 0.20 s | 0.23 s | 0 of 192 |
| Postgres at full work as well, 8 more clients write | Intel to AMD, 39 ms apart | 5 | 0.41 s | 0.43 s | 0.51 s | 0 of 160 |
| The same | AMD to AMD, 38 ms apart | 5 | 0.67 s | 1.64 s | 1.60 s | 0 of 160 |

- **With virtax 0.1.23.** The run's log does not name the version. It asked for the latest one, which had been 0.1.23 for 36 minutes when the run began, with none newer since. The test says it from now on.
- **The slow one:** in the move that took 1.64 s all changes were across after 0.44 s. The rest went by in the handover, and that run did not record which part of it was slow. Since then every step is timed. In [32 moves](https://github.com/iftikar0016/ferry/actions/runs/52068194714) of that Postgres the steps on the new server took about 0.1 s together, but for three of them: the two times it writes down for good whose the machine is took up to 0.30 s, and virtax's last step up to 0.27 s. Its disk was still busy with the machine that had just come. Now the new server finishes writing while the machine still runs at its old place. In [32 more moves](https://github.com/iftikar0016/ferry/actions/runs/52070285287) none of the three took more than 0.02 s, and the longest hold was 0.55 s in place of 0.64. The middle one stayed at 0.38 s. That the 1.64 s had this very cause is likely, but not shown.
- **No confirmed write was lost:** those 8 clients noted each row only once Postgres had confirmed it. After those 10 moves all 243,110 were there, each once. Inside, Postgres's own checker found every table and index whole each time.
- **From AMD to Intel** eleven moves went well in [an earlier run](https://github.com/iftikar0016/ferry/actions/runs/52014404537) (red: two of its kill trials began too early), three of them compared byte for byte. GitHub decides which computers one gets, and this run got none in that order.
- **Without the forwarding every connection breaks:** when it was ended right after the move, 48 of 48 did.
- **Byte for byte:** in three more moves of that Postgres both servers compared the whole memory and the whole disk while the machine was held still, the old disk read by virtax's own capture. They were the same. The comparison held those moves still for 19 s, and no connection broke either.
- **Killed and cut on purpose** ([`proof/move/trials.sh`](proof/move/trials.sh)): Ferry was killed, and in another move its line cut for 8 seconds, at each of 19 steps, on both sides, with Postgres in the machine and four clients writing. Each time exactly one machine went on: at the old place before it was given away, at the new one after. Six more moves: one without any trouble, one taken back at the old server and one taken over at the new one while the other said nothing, and one each with an old server that lost everything of Ferry's as in a restart, that lost the line alone, and on which somebody resumed the old machine after it had moved. All 44 were right, no connection broke, and of 886,145 confirmed writes none was lost. The clients waited at most 0.6 s when Ferry was killed, and 15 s when the line was cut for 8. Where it was cut for longer, and somebody took the machine back or over by hand, they waited 19 and 37 s.

**What failed on the way there.** [An earlier run](https://github.com/iftikar0016/ferry/actions/runs/52022725800) had 5 wrong results in 88 trials:

- Four were a fault of Ferry's: after the old server was restarted, or lost the line, the old connections stayed dead. The queue that holds packets back while a machine is held still begins closed, and after a restart nobody opened it. It now begins open.
- One began too early: its clients got "connection refused" before the move had started, though the test had seen Postgres ready inside the machine. We could not find out why. The same beginning, repeated [445 times](https://github.com/iftikar0016/ferry/actions/runs/52054704866), was never refused, and 200 of 200 [newly routed ports](https://github.com/iftikar0016/ferry/actions/runs/52053289949) answered at once. The test now begins only when Postgres has answered a query from outside, and says so when it had to wait. In the run above it never had to.
- Before that run a review of the code, not a test, had found that an invitation used a second time could have removed a machine that had already moved. It cannot any more, and a program test stands guard.

<a id="found-at-google"></a>Found later, the first three [at Google](#google-measured), and right since 0.6.0:

- **`ferry ready` was not enough at Google.** Its AMD servers hide one word about their processors, `erms`. It only says that one way to copy memory is fast. But a machine made ready was shown it, and so it was refused there: `ferry move` said so, nothing was copied, and nobody noticed anything. There was just no way out. Now a machine made ready is not shown that word. Of one made ready before 0.6.0 `ferry move` says that it needs `ferry ready` once more. Machines in older links have the same trouble there.
- **At Google a move crawled.** The packets of its encrypted line had up to 1,480 bytes. The internet usually takes 1,500, but Google's servers send no more than 1,460, so every full one was cut in two, and Google lets hardly any such pieces through. Between two of its servers the line carried less than 1 MB/s, three times in three, and 143 to 355 MB/s with shorter packets. One move hung for over two minutes, with the machine slowed down to 10 %, until we made its packets shorter by hand; another took a minute. Now none is longer than 1,460. Other networks that take less than 1,480 may have had the same trouble.
- **A move was given up because the machine wrote too much in its first seconds.** virtax removes a part of a disk's log, 64 MiB, as soon as everything in it has been written over. Ferry keeps each part open until it has read it, but began with that only after virtax had made the copies. On a fast server at Google a busy Postgres had filled the first part by then: one of seven moves ended with "try again", and the machine ran on where it was, with all its clients. Now Ferry begins before the copies. `ferry visit` could meet the same.
- **A move could begin while a visit still waited for its tab.** Had somebody opened the tab in the middle of it, both would have taken the machine for theirs. A review of the code found this, not a test. Now it is refused.
- **Two moments in which Ferry was killed:** right after the machine was given away, the old server did not always keep the old copy from being heard, if somebody woke it. And when a move was being ended, the new server could go on sending into a line that was gone.

<a id="asis-measured"></a>**Moving without a restart** ([`proof/move/asis.sh`](proof/move/asis.sh)), virtax 0.1.25, two of GitHub's computers with a cluster each and the open internet between them. In each machine Postgres was at full work, beside a program that uses every feature its processor was shown to have, again and again, and compares what comes out ([`uses.c`](proof/move/uses.c)). Outside were 24 connections and 8 clients that wrote. What has to happen does not come from Ferry: the test compares the two computers itself, and fails when Ferry decides otherwise. Which computers one gets is luck.

| From | To | What happened | Held still | Connections broken |
|---|---|---|---|---|
| Intel Xeon 8573C | the same model | moved as it is | 0.38 s | 0 of 32 |
| AMD EPYC 7763 | the same model | moved as it is | 0.47 s | 0 of 32 |
| AMD EPYC 7763 | EPYC 9V74, newer | moved as it is | 0.57 s | 0 of 32 |
| AMD EPYC 9V74 | EPYC 9V45, newer | moved as it is | 0.41 s | 0 of 32 |
| AMD EPYC 9V45 | EPYC 7763, older: no AVX-512 | refused, then moved after `ferry ready` | 0.41 s | 0 of 32, twice |
| AMD EPYC 9V74 | EPYC 7763, older | refused, though Linux names nothing that is missing; then moved after `ferry ready` | 0.45 s | 0 of 32, twice |
| AMD EPYC 9V45 | Intel Xeon 8573C | refused, then moved after `ferry ready` | 0.57 s | 0 of 32, twice |
| AMD EPYC 7763 | Intel Xeon 8573C | refused, then moved after `ferry ready` | 0.78 s | 0 of 32, twice |
| Intel Xeon 8370C | AMD EPYC 9V45 | refused, then moved after `ferry ready` | 0.32 s | 0 of 32, twice |

- **After each move without a restart every feature still worked:** 37 or 38 kinds on the newer models, among them AVX-512. None of 480,089 confirmed writes of these tests was lost, and Postgres's own checker found every table whole.
- **Back and forth without ever being made ready** ([`proof/move/hour.sh`](proof/move/hour.sh)): between an EPYC 9V74 and a 9V45 the same machine with Postgres moved four times in 11 minutes, held still for 0.28 to 0.49 s, while 212 clients came and went. None broke, of 173,054 confirmed rows none was lost, and the machine had been up all the time.
- **One refusal looks strict and is right:** from EPYC 9V74 to the older 7763 one bit was missing, which only says that an old mode of the processor is absent. No program would notice. But virtax compares it too, and would not take the machine.
- **The look beforehand** held the machine still for 0.03 to 0.04 s. A refusal came 1.1 to 1.6 s after the command. Nothing of the try was left on either server, and the machine had not been started anew.
- **Killed and cut on purpose** ([`proof/move/trials.sh`](proof/move/trials.sh)), now at 21 steps, with the look and the answer among them: 48 trials, all right. Of 1,012,243 confirmed writes none was lost, and no connection broke. The clients waited at most 0.7 s when Ferry was killed and 14 s when the line was cut for 8.
- Runs: [1](https://github.com/iftikar0016/ferry/actions/runs/52272501323), [2](https://github.com/iftikar0016/ferry/actions/runs/52275091222), [3](https://github.com/iftikar0016/ferry/actions/runs/52277165475), [4](https://github.com/iftikar0016/ferry/actions/runs/52284878043), [5](https://github.com/iftikar0016/ferry/actions/runs/52298966207), [6](https://github.com/iftikar0016/ferry/actions/runs/52300198084), [7](https://github.com/iftikar0016/ferry/actions/runs/52303516478). In 6 the back and forth is red, because the test took a right refusal for a fault; 7 has it right. In them some pairs of computers found no path to each other, and nothing was tested on those.
- **These numbers are from several runs,** while small things were still changed. The final code ran all of it once more in [the final test](#final-measured).

<a id="front-measured"></a>**A front, and an old server that is ended for good** ([`proof/front`](proof/front)), virtax 0.1.25. Three of GitHub's computers, a front, an old and a new server, joined over the open internet. In the machine Postgres was at full work. By the front came 20 conversations, 3 large downloads, 8 clients that wrote, one long question that Postgres answers only after 3 minutes of silence (95 seconds in the third run), clients that came and went, and questions over UDP. Two connections did not come by the front: a silent one to the old server's own address, and one that the machine had opened itself. After the move the test asked `ferry moves --off`. It had to name those two and say no. Once they had ended it had to say yes. Then all of virtax and Ferry on the old server was killed and its lines were cut, while the clients went on.

| From | To | Held still | Went on without the old server | Long connections broken | Clients that came and went, broken | Confirmed writes lost |
|---|---|---|---|---|---|---|
| AMD EPYC 9V45 | EPYC 7763 | 0.52 s | 109 s | 0 of 32 | 0 of 61 | 0 of 46,232 |
| AMD EPYC 9V45 | EPYC 9V74 | 0.38 s | 87 s | 0 of 32 | 0 of 59 | 0 of 59,962 |
| Intel Xeon 8370C | AMD EPYC 9V45 | 0.31 s | 110 s | 0 of 32 | 0 of 67 | 0 of 72,314 |
| AMD EPYC 9V45 | EPYC 7763 | 0.43 s | 37 s | 0 of 32 | 0 of 46 | 0 of 22,488 |

- **The first** is from [the last round](https://github.com/iftikar0016/ferry/actions/runs/52309241664), which was green as a whole, and the second from [an earlier one](https://github.com/iftikar0016/ferry/actions/runs/52299403526). The third is from a run in which a rule about something else was broken on purpose (below).
- **The last is [a red run](https://github.com/iftikar0016/ferry/actions/runs/52282908855),** the first in which all of this worked: Ferry never said that the old server can be switched off, and the test ended it all the same. The cause was Ferry's own. It asked the machine about each old connection twice a second, and by the rules of TCP each question begins the last minute of an ending connection anew. Now it asks once, and again only after 75 seconds.
- **The longest wait** of a client on a long connection was 0.64 s, and of one that came and went 1.31 s. Of 32,967 questions over UDP 28 got no answer.
- **"It can be switched off"** came 67 to 91 s after the last connection that needed the old server had ended, because of others that were just ending. Where there were none it came after 2 s.
- **Killed and cut on purpose** ([`proof/front/trials.sh`](proof/front/trials.sh)): 55 trials with Postgres in the machine and four clients that write by the front. Ferry was killed, and in another move a line cut for 8 seconds, at each of 23 steps, on all three servers. Nine more: one without any trouble; a front that lost its services, lines and programs in the middle; one that was off when the move was to begin, so that nothing moved; one that was deaf after the machine had been given away, so that Ferry had to say no until it heard again; an old server that was started anew; a new one that lost its lines; an old machine that somebody woke up; one taken back by hand; and a front killed while the machine was put behind it. All 55 were right. After each move the old server was cut off from everything as soon as Ferry said that it may be switched off, and the clients went on. No connection broke, and of 369,047 confirmed writes none was lost. The clients waited at most 0.8 s when Ferry was killed, and 16 s when a line was cut for 8.
- **Back and forth on the same connections** ([`proof/front/again.sh`](proof/front/again.sh), [run](https://github.com/iftikar0016/ferry/actions/runs/52307683249)): a machine moved between two clusters 6 times in 9 minutes, and another 8 times in 12. After each move Ferry said that the server it had left can be switched off, and that one was cut off from the front and from the other until it was to get the machine again. The same 31 connections went on through all of it, 20 conversations, 3 downloads and 8 clients that wrote. None broke, nor did any of 361 clients that came and went, and of 317,419 confirmed writes none was lost. The machine was held still for 0.31 to 0.63 s each time, and nobody waited longer than 0.89 s. One part of that run is red: the test took an empty line for a packet.
- **Without virtax,** on one computer ([`proof/front/alone.sh`](proof/front/alone.sh)): the services of a front and of a server are killed, and then all their lines and packet programs are taken away, while 23 clients talk. None broke, and the longest wait was 2 s.
- **These numbers are from several runs,** while small things were still changed. The final code ran all of it once more in [the final test](#final-measured).

<a id="google-measured"></a>**On real servers, at Google Cloud** ([`proof/cloud`](proof/cloud)), virtax 0.1.25, on 28 December 2026. GitHub's computers are lent for an hour and join by a trick. These were four rented servers with addresses of their own: an Intel one in Iowa (n2-standard-8, Cascade Lake), an AMD one in South Carolina (n4d-standard-8, EPYC 9B45), 33 ms apart, and in Virginia a front and a computer for the clients. In one machine Postgres was at full work, and it moved back and forth, made ready once at the beginning. Each time 20 conversations, 3 downloads and 8 clients that write came over the internet.

| From | To | Moves | Held still, the middle one | The worst | Longest wait of any client | Connections broken | Confirmed writes lost |
|---|---|---|---|---|---|---|---|
| Intel | AMD | 5 | 0.58 s | 0.66 s | 3.74 s | 0 of 156 | 0 of 57,958 |
| AMD | Intel | 5 | 0.69 s | 1.01 s | 1.26 s | 0 of 155 | 0 of 82,488 |

- **Then a front, and an old server that is really gone.** The machine moved five times behind the front, held still for 0.37 to 0.87 s, while the same 31 connections stayed. After each move Ferry said that the server it had left can be switched off: 3 to 4 s later, and once 79 s, for connections that were just ending. After the fifth the Intel server was deleted at Google, with its disk. The same 31 connections went on for 654 s more. None broke, and of 376,016 writes confirmed over them none was lost.
- **The wait of 3.74 s** was that of one conversation in the first move. We did not look into why. All others waited 1.98 s at most.
- **Afterwards** the machine had been up all the time, and Postgres's own checker found every table whole after each of the ten moves and at the end.
- **No program crashed there,** in a machine or outside. The [crashes in our virtual servers on GitHub's computers](#power-measured) did not show there.
- **It took four tries,** as three faults of Ferry's came to light there that GitHub's computers had not shown. They are [above](#found-at-google).
- **There is no public run.** The logs of the last try are in [`proof/cloud/2026-12-28`](proof/cloud/2026-12-28). It can be done again with the scripts, for about $3, as [`servers.sh`](proof/cloud/servers.sh) says.
<a id="visit-measured"></a>**A visit to a browser tab** ([`proof/visit`](proof/visit)). Real Chrome on GitHub's computers, each with a virtax 0.1.23 cluster of its own. Inside the machine Postgres 17 is at work for a client of its own, and four clients outside write to it as fast as they can, each over one connection. The test fails when a connection breaks, a confirmed write is missing, the machine has started anew, a clock in it is off by a quarter of a second, or Postgres's own checker finds a table broken. The numbers are from [one whole run](https://github.com/iftikar0016/ferry/actions/runs/52095327020) of the final code and [80 more visits](https://github.com/iftikar0016/ferry/actions/runs/52097638125) with the same build: 139 home to the old cluster, 116 of them on AMD and 23 on Intel.

| The visits | How many | Held still on the way in: the middle one, the worst | On the way home | Connections broken |
|---|---|---|---|---|
| 8 to 30 s long, sent home from the page or called home from the server | 78 | 0.05 s, 0.08 s | 0.11 s, 0.35 s | 0 of 312 |
| As long, and the tab was closed or loaded anew | 52 | 0.04 s, 0.08 s | 0.90 s, 1.30 s | 0 of 208 |
| 10 minutes long, one of them ended by closing the tab | 3 | 0.05 s, 0.07 s | 0.64 s, 1.39 s | 0 of 12 |
| The browser behind a line of 20 Mbit/s | 3 | 0.22 s, 0.30 s | 0.24 s, 0.99 s | 0 of 12 |
| The browser 120 ms away and back | 3 | 0.41 s, 0.42 s | 0.28 s, 0.95 s | 0 of 12 |

- **No confirmed write was lost:** 3,100,544 were confirmed in these 139 visits, and all of them were there afterwards, each once.
- **How long a client waits for an answer:** at home 1 ms, the middle one. In the tab 0.07 s, on the slow line 0.18 s. On a fast line nobody waited longer than 0.5 s on the way in, and 1.9 s on the way home, but for two who met what comes next.
- **Now and then much longer, up to 10 s.** Then Postgres made a new file of 16 MiB for its log, and everybody who writes waits for that. In the tab it takes seconds. Five visits had a wait of more than 6 s. In four of them Postgres said so itself, for about as long. The fifth was a visit of ten minutes, and what Postgres did at that moment is not kept.
- **Its clocks** were never off by more than 0.09 s afterwards, also after ten minutes.
- **Ten minutes in the tab** made 49,474 to 79,639 rounds, with 2.4 to 3.2 GiB of changes.
- **Straight on to another cluster:** 33 visits went on from the tab to a cluster 6 to 67 ms away, 10 from Intel to AMD, 4 from AMD to Intel and 19 between AMD servers. The machine was held still for 0.26 s on that way, the middle one, and 0.72 s at worst. None of the 132 connections broke, and none of 562,870 confirmed writes was lost. The longest wait was 3.6 s, and 1.1 s in the 32 others. Three are from the run above, 15 from [another](https://github.com/iftikar0016/ferry/actions/runs/52101003474), and 15 from [one that is red](https://github.com/iftikar0016/ferry/actions/runs/52098955808) only because its list of other tests was empty, which GitHub takes for an error.
- **Killed and cut on purpose** ([`proof/visit/trials.sh`](proof/visit/trials.sh)): Ferry was killed, Chrome was killed, and the line between them was cut, at each of 14 steps. Nine more: one without trouble; somebody lets the old machine go on, also with Ferry killed right after; Chrome stands still for three seconds; strangers come to the line without the key; and the machine switches itself off or starts anew in the tab, each also with Ferry killed over it. Another 14 on the way to another cluster. All 65 were right: each time exactly one machine went on, no connection broke, and none of 1,217,130 confirmed writes was lost. The longest wait was 29 s, where the new cluster said nothing and somebody took the machine back.
- **Five rules broken on purpose** ([`proof/visit/broken`](proof/visit/broken)), and each was noticed: packets are not passed on; one changed page in twenty is left out; answers go out before the changes are safe; answers go out while virtax has forgotten the connections; the machine's time stands still.
- **Machines that were never made ready** go on in a tab as they are: 12 of 12 made on Intel and AMD opened in Chrome ([run](https://github.com/iftikar0016/ferry/actions/runs/52063283768)), and all 138 commands said the same as on the server ([run](https://github.com/iftikar0016/ferry/actions/runs/52069213264)).

**What failed on the way there:**

- **1 in 10 visits cost somebody a connection.** In [the first whole run](https://github.com/iftikar0016/ferry/actions/runs/52075472978), 5 of 53 visits and one trial broke 8 connections, all when the tab still ran while its server got ready for it. For about 0.2 s virtax has forgotten the connections then, and an answer leaves under an address that nobody outside knows. Whoever gets it says that there is no such connection, and the machine drops it. Now the answers wait for that moment. With that moment stretched to one second, 4 of 4 connections broke without the change and 0 of 8 with it ([run](https://github.com/iftikar0016/ferry/actions/runs/52078565137), red because of other tests, and because this one is made to fail when nothing breaks).
- **On a slow line the machine never got into the tab.** Every small change went in a message of its own, and waited for the line and back. Now many go together, and only what differs. On fast lines the hold on the way in went from about 0.09 to 0.05 s with that.
- **The clock was off by half a second once:** the time the machine was held still was counted from when virtax was asked to hold it, and virtax had taken half a second for that.
- **The test for the clock did not notice a clock that stood still.** Linux goes on from the time in its memory, and hides what the processor has not counted. The test now reads the processor's own count.
- A review of the code found faults that no test had shown. Ferry could forget, for one, that a machine had switched itself off in the tab, when it was killed in that moment. They are fixed, and there are trials for that now.
- **On a far line a visit sometimes did not begin** ([run](https://github.com/iftikar0016/ferry/actions/runs/52107691108), [another](https://github.com/iftikar0016/ferry/actions/runs/52116155705)). The machine ran on at home, and nobody noticed. The copy took over three minutes there, and more than 2 GB were written meanwhile. While Ferry laid those, for about ten seconds, it did not read on in the disk's log. virtax removes a part of that log as soon as everything in it has been written over. Now Ferry holds each part open until it is read. `ferry move` could give up the same way since 0.4.0, and say "try again". Our first explanation was another one: a write that had only just come, taken for one that was missing before it. That fault was real too, and is gone, but it was not the cause here.
- **When Ferry was killed while it was getting the machine's place at home ready, all clients could lose their connections:** in 7 of 60 kills at that step ([run](https://github.com/iftikar0016/ferry/actions/runs/52227104845)), and in 10 of 60 with older code ([run](https://github.com/iftikar0016/ferry/actions/runs/52227295763)). Ferry came back within a moment and started the machine, and virtax's late report that the last start had ended called the new start off. Nobody tried again for a minute. Now Ferry waits until virtax is done with the last one. After that no client broke in 456 more kills, and in the last 152 of them none waited longer than 8.6 s ([run](https://github.com/iftikar0016/ferry/actions/runs/52239665849)). No confirmed write was lost; in one of the 17 failures the test ended before the machine was back, and could not count them.
- **On a far line a visit could end by itself,** when a program was read from the disk in the tab for the first time. The machine stands still while a piece of its disk is fetched, and each piece cost the way there and back. After 5 s without a word the server took the tab for lost, and took the machine home, with nothing lost. We noticed it in the first [one-click tries](#try-a-visit-yourself-in-three-steps). Since 0.5.2 the pieces that follow come along, and asking for one counts as a sign of life. And the files that virtax shows every machine come while it still runs at home: before, the first command in a tab half a second away waited 19 s for them, and now 0.6 s. A machine that reads 24 MiB for the first time, 120 ms away and back, lost its visit 6 times in 6 before ([run](https://github.com/iftikar0016/ferry/actions/runs/52269117116)) and 0 times in 9 in the final test. Clients wait less there, too: 7.05 s at worst with 0.5.1, and 6 s or longer in 3 of 33 visits ([24 of them](https://github.com/iftikar0016/ferry/actions/runs/52250747247)); now 1.7 s at worst in 18.
- One kill trial took longer than the test waited. virtax lets about 6 s pass before it starts a machine whose monitor was killed.

**Not tested:** other browsers than Chrome, a real home line, and more than one visit at a time on one server.

<a id="programs-measured"></a>**Programs nobody changed** ([`proof/programs`](proof/programs)). nginx 1.29.8 and Redis 8.12.2 from their own images and OpenSSH 10.0 as Debian ships it, each with the settings it comes with, on virtax 0.1.23. Clients were at work on them from outside before, during and after, and everything was checked: every page and hash, every number in its order, every line of a session.

| Program | What its clients did | Visits | Moves to another cluster | Clients that broke |
|---|---|---|---|---|
| nginx | 4 connections ask for pages without a pause, 2 slow downloads of 64 MiB, a new connection five times a second | 8 | 4 | 0 of 72 |
| Redis | 4 connections count, 2 subscribers hear every number that is published, one waits in a queue, a new connection five times a second | 8 | 4 | 0 of 96 |
| OpenSSH | 2 sessions in which a program counts aloud, 2 that send back what they are told, an upload of 48 MiB with `scp` | 8 | 4 | 0 of 60 |

On a visit the machine was held still for 0.03 to 0.05 s on the way in and for 0.08 to 0.14 s on the way home, up to 0.72 s when the tab was closed or loaded anew. In a move it was 0.21 to 0.34 s. A client that wanted to connect in just that moment waited one second, as its first packet has to be sent again. The runs: [visits, and moves of nginx and Redis](https://github.com/iftikar0016/ferry/actions/runs/52110306683) (red because of the test of an hour of moves, which began wrongly), and [moves of OpenSSH](https://github.com/iftikar0016/ferry/actions/runs/52116524270).

<a id="hours-measured"></a>**One hour of going back and forth.** Postgres was in the machine, and about seven clients at a time came from outside. Each stayed for 3 to 45 seconds, wrote one row after the other over its one connection, and went.

| | Times in one hour | Clients that came and went | Broke | Rows confirmed to them | Lost | Longest wait |
|---|---|---|---|---|---|---|
| [`ferry move`](proof/move/hour.sh) between two clusters over the internet ([run](https://github.com/iftikar0016/ferry/actions/runs/52347093096)) | 22 | 1,108 | 0 | 905,735 | 0 | 0.52 s |
| [`ferry visit`](proof/visit/hour.sh) ([run](https://github.com/iftikar0016/ferry/actions/runs/52347093096)) | 22 | 1,005 | 0 | 468,648 | 0 | 9.07 s |

- Four more clients stayed connected through all 22 visits, and 1,127,976 of their rows were confirmed and there. Their longest wait was 9.10 s. In earlier runs such waits in a tab came from Postgres making a new file for its log ([see](#visit-measured)); here it was not looked into.
- Both are from the final test. The same hours with virtax 0.1.23 ([moves](https://github.com/iftikar0016/ferry/actions/runs/52116524270), [visits](https://github.com/iftikar0016/ferry/actions/runs/52110306683)) went as well: 22 of each, 2,178 clients, 1,353,477 rows, nothing broken or lost.
- The machine that moved had been running for one hour without a restart at the end, and Postgres's own checker found every table whole both times.
- **A move back needs the old forwarding to end first.** The paused rest of the machine holds its address at the old place. So new clients went to where the machine was, those that were there finished through the old server, and then `ferry moves --end` made room. A client that never goes would have kept the machine from moving back.

<a id="power-measured"></a>**When the server loses its power during a visit** ([`proof/power`](proof/power)). A virtual server with a virtax cluster in it stood in for a real one. A cut ends it and its disk in the same moment, and whatever was not flushed is gone. Four clients outside wrote to the machine's Postgres and noted each row that was confirmed. The cut came at a random moment. Then the server was started again, nobody helped, and every noted row had to be there.

| When the power went | Cuts | Rows confirmed from the tab | Of these lost | Postgres answers again, after the server |
|---|---|---|---|---|
| While the machine was in the tab | 18 | 11,614 | 0 | 20 to 41 s |
| Right after it left | 4 | 38 | 0 | 22 to 38 s |
| On its way home | 5 | 2,137 | 0 | 20 to 36 s |
| Right after it was home | 3 | 1,119 | 0 | 15 to 32 s |

- These 30 cuts are from [the final test](https://github.com/iftikar0016/ferry/actions/runs/52347101072), with virtax 0.1.25. In [that of 0.5.2](https://github.com/iftikar0016/ferry/actions/runs/52286277291), with the same virtax, 30 lost none of 12,094 rows, and in [that of 0.5.1](https://github.com/iftikar0016/ferry/actions/runs/52243480913), with virtax 0.1.24, 34 lost none of 15,272.
- **40 more with virtax 0.1.23** ([one run](https://github.com/iftikar0016/ferry/actions/runs/52133662497), [another](https://github.com/iftikar0016/ferry/actions/runs/52138066652)) lost none of 13,466 rows either. Both are red: in two cuts no row had been confirmed from the tab yet, and five times the virtual server itself did not start again, which is not counted here.
- **That is more than virtax keeps by itself.** We cut the power 663 more times while the machine was at home, with virtax 0.1.24 ([run](https://github.com/iftikar0016/ferry/actions/runs/52232321220)):

  | Where the machine was | Cuts | Cuts that lost confirmed rows | The most in one cut |
  |---|---|---|---|
  | In the tab, or just leaving or coming home: rows confirmed from the tab (the cuts above) | 134 | 0 | 0 |
  | At home, and Ferry not even installed | 201 | 75 | 181 |
  | At home, while virtax captured and copied it, without Ferry | 402 | 214 | 228 |
  | At home, while Ferry copied it for a visit (a build of ours with a fault: none of its visits began) | 60 | 22 | 804 |

  virtax [documents](https://docs.virtax.dev/internals/storage) this: it takes a flush for done once its storage server has the write, and a power loss can take what is not on the disk yet. A second Postgres on the same server and the same disk, but without virtax, lost none of 3,033,217 rows in these 663 cuts. So the test's disk keeps what was flushed.
- **One damaged database, not explained:** the night before, in 23 cuts with that same faulty build, Postgres did not start again after one, with the machine at home ([run](https://github.com/iftikar0016/ferry/actions/runs/52177518660)). In the 663 cuts it did not happen again, nor in 100 more with that build on virtax 0.1.25 ([run](https://github.com/iftikar0016/ferry/actions/runs/52260022638)). But none of these 160 with Ferry was on that model of processor, a Xeon Platinum 8573C. So we do not know whose fault it was. It was on an 8573C and with ordinary memory, so it may have been the memory of the test's server (see below). We cannot show it any more.
- So the same goes for a machine before its visit and once it is home again: with 0.1.23, in three of the cuts on the way home or right after, 20 rows were lost that had been confirmed when it was home, and with 0.1.25, in two of them, 10 rows.
- **Broken on purpose:** with the server's log only in its memory, 104 to 854 confirmed rows were gone after each cut ([run](https://github.com/iftikar0016/ferry/actions/runs/52123625334), red because of other tests in it), and in the final test 110 to 813 after eleven of twelve; in the twelfth nothing had been confirmed from the tab yet.
- Until Ferry 0.5.0 the machine started from its disk as it was when it left, and everything written during the visit was lost.
- **New machines that crashed: it was our test servers' memory, not Ferry and not virtax.** In these virtual servers, three layers of virtualization deep, a machine that had only just been made sometimes stopped answering, mostly on its first visit: 36 of 507 on GitHub's computers at Microsoft, and none of 447 on those at Amazon. GitHub's own kernel now and then moves the memory of the programs on it, and so that of our servers. At Microsoft, whose virtualization is the layer below, programs in the servers then read what stood in a page before. So [the servers now get memory that is set aside](proof/power/server.sh) before they start and that no kernel moves.

  The author of [transplant](https://github.com/foggysteam/virtax-entry/blob/HEAD/LIMITS.md), another entry, found this first: they saw such crashes with plain virtax machines, disturbed the memory of their servers on purpose, and set it aside. We did the same, with a program that keeps checking all of its memory ([`disturbed.sh`](proof/power/disturbed.sh), [`memory.c`](proof/power/memory.c)). Two servers stood side by side on one computer. Each had two plain virtax machines, and no Ferry:

  | GitHub's computers | Broken with ordinary memory | Broken with memory set aside |
  |---|---|---|
  | At Microsoft: Xeon 8573C, 6973P-C, 8370C | 10 of 10, 4 of them before we disturbed anything | 0 of 10, 8 of them disturbed |
  | At Amazon: Xeon 6975P-C | 0 of 3 | 0 of 3 |

  These are from [the final run](https://github.com/iftikar0016/ferry/actions/runs/52384910907) and four before it ([1](https://github.com/iftikar0016/ferry/actions/runs/52337695204), [2](https://github.com/iftikar0016/ferry/actions/runs/52340433421), [3](https://github.com/iftikar0016/ferry/actions/runs/52350300980), [4](https://github.com/iftikar0016/ferry/actions/runs/52371452513)). In two of the ten tests the ordinary server broke so early that the test ended before anything was disturbed. One of the ten is called unbroken in its log: the first version of the test overlooked that a machine could not find its `sh` any more.

  - **What was wrong:** whole pages of 4 KB held an older state of themselves, or were empty. A program that ran in the Ubuntu server and not in a machine came upon that as well ([run](https://github.com/iftikar0016/ferry/actions/runs/52340433421)).
  - **First visits under the same disturbance** ([`pairs.sh`](proof/power/pairs.sh)): at Microsoft 41 of 41 new machines went on with memory set aside, and not one with ordinary memory, on nine computers. At Amazon 11 of 11 went on with either ([the final run](https://github.com/iftikar0016/ferry/actions/runs/52384910907); [two](https://github.com/iftikar0016/ferry/actions/runs/52363342371) [before it](https://github.com/iftikar0016/ferry/actions/runs/52371452513) were ended early, because jobs waited for broken servers until their time was up).
  - **One crash in the act, undisturbed:** in a first visit Postgres crashed in the same second in which GitHub's kernel moved 6,645 pieces of that server's memory, more than in any other second of that visit ([run](https://github.com/iftikar0016/ferry/actions/runs/52338918084)).
  - **First visits that nobody disturbed** say little by themselves: 2 of 73 went silent with ordinary memory, and 0 of 73 with memory set aside ([run](https://github.com/iftikar0016/ferry/actions/runs/52338918084), [run](https://github.com/iftikar0016/ferry/actions/runs/52350300980)).
  - **One layer less deep** it was never seen: on GitHub's ordinary computers 212 of 212 new machines went on ([run](https://github.com/iftikar0016/ferry/actions/runs/52171380610), [0.5.1](https://github.com/iftikar0016/ferry/actions/runs/52243474419), [0.5.2](https://github.com/iftikar0016/ferry/actions/runs/52286167815)), and [at Google](#google-measured) nothing crashed.
  - **Not proven:** which program is at fault, Linux or Microsoft's. We only know that memory that stays in its place does not break. And the older crashes fit this, but we cannot show for each of them that it was this.
  - **What was measured before** in virtual servers, until the final test of 0.6.0, was measured with ordinary memory. With memory set aside we have tried three power cuts during a visit ([run](https://github.com/iftikar0016/ferry/actions/runs/52350300980)), the refusal on two workers twice, and the rehearsal of the test at Google three times ([run](https://github.com/iftikar0016/ferry/actions/runs/52350300980), [run](https://github.com/iftikar0016/ferry/actions/runs/52371452513)), all right.
- **Not tested:** a real server with a real power cut, and a disk that says something is flushed when it is not. Only Intel's processors could be used here: three layers of virtualization were too slow on AMD's.

<a id="workers-measured"></a>**Clusters with more than one worker: tried, and refused.** On the way home virtax stops the machine and starts it into Ferry's hands. A stopped machine has no worker. With its own worker full, virtax started it on the other one ([run](https://github.com/iftikar0016/ferry/actions/runs/52112848351)), where nothing of the visit is.

- **A way around it, which we did not keep.** When a machine's monitor ends while virtax wants the machine to run, virtax starts it again on the same worker. So Ferry ended the monitor itself. With clients at work, 22 of 22 visits then came home to their worker on three test clusters, and in 5 of them others had taken its room meanwhile ([run](https://github.com/iftikar0016/ferry/actions/runs/52130423515)).
- **In the same run 14 of 14 failed on two other clusters:** the machine did not answer, and had to start anew. Both had the same model of processor, a Xeon Platinum 8573C. Today we think that it was the memory of these virtual servers ([above](#power-measured)). We have not tried it again. In [the run before](https://github.com/iftikar0016/ferry/actions/runs/52126530777) most visits cost a client its connection.
- **Why `ferry visit` refuses:** virtax documents nothing of this, so a new version may change it. And if Ferry itself is killed in the half second in which it holds the empty machine, virtax forgets the worker all the same. The refusal has [a test](proof/workers/refuses.sh).

**Pushing again.** A test machine whose first push sent 88 MB in 5.6 s sent 5 to 5.5 MB in about 4 s each time after: 1 to 1.5 MB that had changed, and a new start for the page. Postgres under full load sent 595 MB in 27 s the first time, and 43 MB in 7.5 s the third ([`proof/postgres.sh`](proof/postgres.sh) on our server, no public run). The machine runs on all the while.

## Its safety rules, broken on purpose

A test that never fails proves little. So we broke 37 rules that keep a machine or its secrets safe, one at a time, and looked whether a test notices ([`proof/rules.sh`](proof/rules.sh), [`rules.yml`](.github/workflows/rules.yml)). Of the first 19 that the programs' own tests can see, only 6 were noticed, and 13 were not ([red run](https://github.com/iftikar0016/ferry/actions/runs/51981559327)). Those 13 have a test now. The cluster test, [`proof/early.sh`](proof/early.sh), overlooked three of the five that it was meant to see ([red run](https://github.com/iftikar0016/ferry/actions/runs/51982807659)): each time a second safeguard had caught the machine, so nothing was harmed and nothing was said. It looks closer now. Every one of the 23 breaks is noticed ([run](https://github.com/iftikar0016/ferry/actions/runs/51995227316)). The rule about what a machine may send was not only untested but missing: until 0.3.6 a machine that was allowed to reach nothing outside could reach everything once it had landed. That is mended in 0.3.7.

| The rule | How it was broken | Noticed by |
|---|---|---|
| [Nothing is captured, hibernated, paused or moved before all of it has arrived.](proof/rules/held-until-whole.patch) | the refusal is gone | both, new |
| [A machine that is not filled yet has no state to give.](proof/rules/no-state-before-filled.patch) | it gives an empty one | program tests, new |
| [A page of memory that has not arrived is waited for, never given out.](proof/rules/missing-is-not-zeros.patch) | it is answered at once with what lies there | both, new |
| [When the rest never comes, whoever waits gets an error and not zeros.](proof/rules/lost-is-an-error.patch) | they are told all is well | program tests, new |
| [Memory counts as whole only when no page is missing.](proof/rules/whole-means-whole.patch) | it always does | program tests, new |
| [What a machine changes while the rest of it arrives is kept.](proof/rules/changes-are-kept.patch) | it is forgotten | cluster test |
| [When virtax was asked to stop or hibernate a machine that still arrives, the landing is given up.](proof/rules/asked-meanwhile.patch) | it goes on | cluster test |
| [When Ferry is killed, the machine whose memory it was bringing ends with it.](proof/rules/killed-ends-it.patch) | it is left running | cluster test |
| [A machine that is not Ferry's goes to virtax's own monitor.](proof/rules/others-pass.patch) | Ferry takes any machine | program tests, new |
| [A machine is refused where the processor lacks something it was shown.](proof/rules/feature-missing.patch) | what is missing is not said | program tests |
| [Between Intel and AMD only a machine made ready may go.](proof/rules/other-maker.patch) | any may | program tests |
| [A register the server does not know is left out only when it says nothing.](proof/rules/register-that-says-something.patch) | it is left out whatever it holds | program tests, new |
| [From a saved state nothing is left out but those registers.](proof/rules/only-empty-registers.patch) | registers are left out by number alone | program tests |
| [A piece is laid only when it is the very one the bill names.](proof/rules/piece-is-the-one-named.patch) | any piece of the same key is | program tests |
| [A piece never unpresses to more than it may hold.](proof/rules/nothing-longer.patch) | it may be any size | program tests, new |
| [A file that is shorter than the bill says is refused.](proof/rules/short-pack.patch) | it is taken as it is | program tests |
| [A link leads to the push before until the new one is there whole.](proof/rules/bill-in-one-step.patch) | the bill is written over in place | program tests, new |
| [A push of which one file was not kept makes no link.](proof/rules/no-bill-for-half.patch) | it goes on as if all were kept | program tests, new |
| [Nothing is read or written beyond the end of a disk.](proof/rules/within-the-disk.patch) | the end is not looked at | program tests, new |
| [`ferry serve` gives out nothing that lies outside its folder.](proof/rules/within-the-folder.patch) | links lead out of it | program tests |
| [What a machine may send to the outside is the same after a landing.](proof/rules/may-send-as-before.patch) | it may send everything | program tests, new |
| [Without somebody to say yes, or `--yes`, no link is made.](proof/rules/asks-first.patch) | it is made all the same | program tests, new |
| [The keys of the links are readable by root alone.](proof/rules/keys-for-root-alone.patch) | everybody can read them | program tests, new |
| [Nothing of a machine is copied before the new server has said that it can go on there.](proof/rules/asked-before-copied.patch) | it is copied whatever the new server says | program tests, new |
| [Asking whether a machine could go on there begins nothing.](proof/rules/who-asks-begins-nothing.patch) | the invitation is used up by it | program tests, new |
| [What KVM itself does for a machine has to be done for it on the new server as well.](proof/rules/what-kvm-does.patch) | it is not compared | program tests, new |
| [What Ferry does not know of a processor has to be the same on the new server.](proof/rules/unknown-is-the-same.patch) | it is passed over | program tests, new |
| [A machine goes only where its vector registers are saved in the same places.](proof/rules/vector-registers-lie-the-same.patch) | that is not looked at | program tests, new |
| [A front sends a machine's packets to the server that says last that it runs there, and never back by something older.](proof/rules/front-follows-the-newest.patch) | it believes whoever says so | program tests, new |
| [Only the server that has the machine lets another one in at the front.](proof/rules/only-who-has-it-lets-in.patch) | any server of the machine may | program tests, new |
| [Only the server that has the machine takes it from behind the front.](proof/rules/only-who-has-it-ends-it.patch) | any server of the machine may | program tests, new |
| [A port of a front leads to one machine alone.](proof/rules/a-door-is-one-machines.patch) | the last machine that asks for it gets it | program tests, new |
| [At a front a machine is heard from one place alone, once it has said where it runs, even if somebody lets a copy go on elsewhere.](proof/rules/only-one-is-heard-at-the-front.patch) | it is heard from wherever it was before | program tests, new |
| [An old server may be switched off only once the front sends to the new one.](proof/rules/off-once-the-front-sends-elsewhere.patch) | the front is not asked | three computers ([red run](https://github.com/iftikar0016/ferry/actions/runs/52302470550)) |
| [A connection that came to the old server itself counts as needing it, also when it says nothing.](proof/rules/silent-connections-count.patch) | only what says something counts | three computers ([red run](https://github.com/iftikar0016/ferry/actions/runs/52301697623)) |
| [The new server is told which connections came by the front.](proof/rules/who-came-by-the-front-is-told.patch) | it is told of none | three computers ([red run](https://github.com/iftikar0016/ferry/actions/runs/52303589605)) |
| [Nothing that the machine at its old place says goes to the front once it runs elsewhere.](proof/rules/the-old-one-is-not-heard-at-the-front.patch) | it goes there: both programs that stop it let it pass | three computers ([red run](https://github.com/iftikar0016/ferry/actions/runs/52309216157)) |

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

We let virtax 0.1.21 try it on GitHub's computers, with a Ferry that leaves those registers in ([`virtax.yml`](.github/workflows/virtax.yml), [`proof/virtax`](proof/virtax)). On six of six, virtax's own monitor would not start the machine: "this host does not take the machine's MSR 0x3a" on AMD, 0x48 on Intel. Without the 19 or 10 registers that hold nothing, the same machine went on there in about 2 s ([run](https://github.com/iftikar0016/ferry/actions/runs/51989737322)). With virtax 0.1.24 and 0.1.25 it was the same, each on six of six, all of them AMD ([run](https://github.com/iftikar0016/ferry/actions/runs/52244641884), [run](https://github.com/iftikar0016/ferry/actions/runs/52287920746)), and with 0.1.25 on three more, all Intel (0x6a0 and 0x48, [run](https://github.com/iftikar0016/ferry/actions/runs/52352178596)); there the machine from Intel named 2 such registers. Ferry leaves them out at a landing.

We suspected two more things and could not prove them, so they are no findings: commands that get lost while a worker gives a machine its own init (some 7,200 asked in those seconds and after, [none lost](https://github.com/iftikar0016/ferry/actions/runs/51983579340)), and the race behind our own slow push, which virtax's monitor avoids by waiting as Ferry does now.

## Earlier work

- **Systems in a browser:** [JSLinux](https://bellard.org/jslinux/) and [v86](https://github.com/copy/v86) run whole computers in a page, v86 also from a state it saved itself. [container2wasm](https://github.com/container2wasm/container2wasm) turns ordinary containers into WebAssembly, with Bochs as the processor as well, and starts them there. Ferry does not start a system: it takes up one that was running under a hypervisor, with its memory, and with that hypervisor's devices in the middle of their work.
- **One face for many processors:** `ferry ready` does what VMware's Enhanced vMotion Compatibility (EVC) does for a cluster, and Firecracker's CPU templates for its machines: it shows a machine only what all servers have. Ferry does it from outside, for virtax's own monitor.
- **Moving a machine to another place with its disks and its open connections** is not new: Bradford and others did it on Xen in 2007 ([Live wide-area migration of virtual machines including local persistent state](https://doi.org/10.1145/1254810.1254834)), also by copying while it runs and with a tunnel from the old host for the old connections. virtax itself moves machines between the workers of one cluster. `ferry move` does it between two virtax clusters that know nothing of each other, from outside, without changing virtax.
- **Switching a running system between a hypervisor and an emulator** is not new either. In 2006 Ho and others moved one back and forth between Xen and QEMU on one computer, to follow data from the network through it ([Practical taint-based protection using demand emulation](https://doi.org/10.1145/1218063.1217939), EuroSys). In 2015 Wei, Yan and Hakim moved live machines from KVM into an emulator, which may be on another computer, to look into them there, and back again ([MOSE: Live Migration Based On-the-Fly Software Emulation](https://doi.org/10.1145/2818000.2818022), ACSAC; [their page](https://webpages.charlotte.edu/jwei8/Jinpeng_Homepage_files/MOSE.html)). `ferry visit` does it between a virtax server and a browser tab, and whoever is connected to the machine stays connected.
- **Holding answers back until a checkpoint is safe** is how [Remus](https://www.usenix.org/legacy/event/nsdi08/tech/full_papers/cully/cully_html/index.html) of 2008 keeps a second server ready to take over. A visit uses the same rule, so that a closed tab loses nothing.
- **Running before the memory has arrived** is known as post-copy, and moving a machine's whole state over a network goes back at least to Internet Suspend/Resume of 2002. `ferry land --early` does it between two virtax clusters.
- **An address that stays while the machine goes** is the idea of [Mobile IP](https://www.rfc-editor.org/rfc/rfc5944) of 1996: a home agent takes the packets and sends them through a tunnel to wherever the computer is. Hirofuchi and others used it in 2012 to move running machines over long distances without preparing them ([Kagemusha](https://hidemotonakada.github.io/publications/dataDir/cloudman12hirofuchi.pdf)). Ferry's front is such an agent for one machine and the ports you name.
- **virtax's own ingress nodes** do the same within one cluster: they leave the client's address as it is and send its packets to the worker the machine is on, also after a move. They know the workers of their own cluster only, so between two clusters they cannot do it.
- [Cleave](https://github.com/VuBui6667/cleave), another entry of this hackathon, hands open connections to a copy of a machine within one cluster. Its `split --edge` puts a small program on an ingress node, so that the original's worker has no part in them any more. That is the same thought for a copy, and it was public before Ferry's front.

## Build it

```
cargo build --release --target x86_64-unknown-linux-musl         # ferry
tab/build.sh native out/native                                    # what a push learns with
tab/build.sh web out/web                                          # the page's processor; needs Emscripten
```

[`check.yml`](.github/workflows/check.yml) has every step.

## Licences

Ferry is under the [Apache License 2.0](LICENSE). The page's `machine.wasm` and `ferry-learn` contain the processor of Bochs, © The Bochs Project, under the [GNU LGPL 2.1 or later](tab/LICENSE.bochs); `tab/build.sh` fetches its source at a fixed commit, applies [our few changes](tab/bochs.patch), and builds both again. The messages in `crates/dock/proto` describe virtax's own interfaces, as far as Ferry uses them.
