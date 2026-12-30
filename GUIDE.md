# Ferry: the guide

[Back to the README](README.md) · [MEASURED](MEASURED.md): every test, and what failed · [INSIDE](INSIDE.md): how it works

**On this page**

- [Ferry](#ferry) · [Contents of all pages](#contents)
- [Try a visit yourself, in three steps](#try-a-visit-yourself-in-three-steps)
- [Which virtax](#which-virtax)
- [Try it on your own cluster](#try-it-on-your-own-cluster)
- [Moving a machine to another cluster](#moving-a-machine-to-another-cluster): [without a restart, or made ready first](#without-a-restart-or-made-ready-first) · [there are never two of it](#there-are-never-two-of-it) · [switching the old server off](#switching-the-old-server-off)
- [A visit to a browser tab](#a-visit-to-a-browser-tab)
- [A link gives everything away](#a-link-gives-everything-away)
- [What it cannot do](#what-it-cannot-do)
- [Starting early in a cluster](#starting-early-in-a-cluster)
- [Build it](#build-it)

## Ferry

Ferry takes a running [virtax](https://virtax.dev) machine out of its cluster, while it runs: as a link, by a move to another cluster, or on a visit to a browser tab.

**[Try it now: a running server, inside your browser](https://iftikar0016.github.io/ferry/).** It is a small made-up web shop: its own program picks the customers. It ran on a server until Ferry took a copy, and in your tab it goes on: its badge, drawn at random when it started and kept only in memory, is still `amber-gull-548`. Buy something, look around in its shell, or break it: it is yours alone. That is a copy. To have a live server itself visit your tab takes [three steps](#try-a-visit-yourself-in-three-steps).

- **A link** (`ferry push`): a copy of the machine goes on wherever the link is opened. In a browser that is right there in the tab, with nothing to install and no server behind it. In another virtax cluster it is at full speed.
- **A move** (`ferry move`): the machine itself goes to another cluster. It keeps its address, and whoever is connected to it stays connected ([how](#moving-a-machine-to-another-cluster)). Behind a front, a small server of its own, its old server can be switched off afterwards ([how](#switching-the-old-server-off)).
- **A visit** (`ferry visit`): the live server itself runs in a browser tab for a while, its users stay connected, and then it comes home ([how](#a-visit-to-a-browser-tab)).

No program starts again. A counter counts on, a database keeps its clients, an open file stays open. Nothing of virtax is changed.

## Contents

- **Start:** [Try a visit yourself](#try-a-visit-yourself-in-three-steps) · [What is new](INSIDE.md#what-is-new) · [Which virtax](#which-virtax) · [Try it on your own cluster](#try-it-on-your-own-cluster)
- **Use:** [A move](#moving-a-machine-to-another-cluster) · [Switching the old server off](#switching-the-old-server-off) · [A visit](#a-visit-to-a-browser-tab) · [A link gives everything away](#a-link-gives-everything-away) · [What it cannot do](#what-it-cannot-do) · [Starting early](#starting-early-in-a-cluster)
- **Proof:** [What was measured](MEASURED.md#what-was-measured): [the final test](MEASURED.md#final-measured), [links](MEASURED.md#links-measured), [in a tab](MEASURED.md#tab-measured), [moves](MEASURED.md#moving-measured), [without a restart](MEASURED.md#asis-measured), [an old server that is gone](MEASURED.md#front-measured), [at Google](MEASURED.md#google-measured), [visits](MEASURED.md#visit-measured), [programs nobody changed](MEASURED.md#programs-measured), [one hour](MEASURED.md#hours-measured), [power cuts](MEASURED.md#power-measured), [more than one worker](MEASURED.md#workers-measured), [every state of a small model](MEASURED.md#model-measured) · [Safety rules, broken on purpose](MEASURED.md#its-safety-rules-broken-on-purpose)
- **Inside:** [How it works](INSIDE.md#how-it-works) · [What we found in virtax](INSIDE.md#what-we-found-in-virtax) · [Earlier work](INSIDE.md#earlier-work) · [Build it](#build-it) · [Licences](INSIDE.md#licences)

## Try a visit yourself, in three steps

A live server comes from a computer of GitHub's into your own browser tab, while clients outside stay connected to it. Then it goes home. You need a GitHub account and nothing else.

1. **[Fork this repository](https://github.com/iftikar0016/ferry/fork).** In your fork open *Actions*, and allow workflows with the green button.
2. **Choose *try* on the left, then *Run workflow*.** After about three minutes, or up to fifteen when Cloudflare is slow ([why](#link-takes)), the page of that run shows a link, under *your link*. If it says that Cloudflare gave no link, as in 5 of our last 12 tries, **start it again**: *Run workflow* once more.
3. **Open the link and press the button.** The server comes into your tab. *Send it home* takes it back, and so does closing the tab.

The page shows how many clients are connected, how many of their writes were confirmed, and how many are lost: that has to stay 0. Type `redis-cli monitor` in the shell there, and you see each write arrive in your browser.

- **What it is:** Redis as it comes from its own image, in a machine of virtax 0.1.25. Eight clients on the same computer, but outside of virtax, each count over one connection ([`try`](try)). Redis answers each write with the new count, so a lost one shows at once.
- **The link works once,** for whoever presses the button first, because others can read the log of a public run. If somebody is faster than you, start the workflow again.
- **It ends by itself** about 20 minutes after the start, and calls the server home before that. You have 12 minutes at least. Nothing is kept.
- **The way to you** is a [Quick Tunnel](https://developers.cloudflare.com/tunnel/get-started/quick-tunnels/) of Cloudflare's, as nobody can reach GitHub's computers from outside. Cloudflare sees your address, the page and those numbers. The server itself, with its memory and its disk, goes through it encrypted, and the key is behind the `#` of the link, which your browser sends to nobody. But the key is in the run's public log too, and the page comes through Cloudflare. So you trust Cloudflare not to read the one or change the other. There is nothing in this server but the counting.
- <a id="link-takes"></a>**How long the link takes** depends on Cloudflare. It gives a tunnel its name at once, but publishes that later: on 28 December after a few seconds in the morning, after 79 to 167 seconds in the afternoon, and after more than seven minutes in the evening ([test](https://github.com/iftikar0016/ferry/actions/runs/52344480067)), and once not within fourteen. Up to 0.5.2 we waited one minute for each tunnel, and so a try could end without a link ([run](https://github.com/iftikar0016/ferry/actions/runs/52330200510)). Now three are opened before anything else, and waited for up to 14 minutes. Since then 5 of 12 tries still got no link, on 28 and 29 December ([1](https://github.com/iftikar0016/ferry/actions/runs/52352209014), [2](https://github.com/iftikar0016/ferry/actions/runs/52558573055), [3](https://github.com/iftikar0016/ferry/actions/runs/52563844285), [4](https://github.com/iftikar0016/ferry/actions/runs/52574366070), [5](https://github.com/iftikar0016/ferry/actions/runs/52581941013)). If even that is not enough, the run ends red and says so: start it again.

## Which virtax

**Ferry 0.6.1 is tested with virtax 0.1.26,** with everything we have ([the final test](MEASURED.md#final-measured)), **and in large part with 0.1.27** ([what ran](MEASURED.md#virtax-0127)). Use 0.1.27 if you can: it is the newest, and it mends faults of security. Ferry works beside virtax and relies on parts of it that nobody promised to keep, so another version may not fit: Ferry 0.5.0 does not work with virtax 0.1.24.

Ferry 0.6.0 had the same complete test with virtax 0.1.25, and 0.6.1 a small one ([run](https://github.com/iftikar0016/ferry/actions/runs/52571956691)). With virtax 0.1.24 a smaller part ran, and went as well: 25 visits, and landings that began early. [A small test](https://github.com/iftikar0016/ferry/actions/workflows/daily.yml) tries the newest virtax every day; when it is red, stay with 0.1.27.

To install exactly this version, take the installer of 0.1.27 and name the version in your `cluster.toml` as well:

```
curl -fsSLO https://storage.googleapis.com/virtax-releases/releases/0.1.27/virtax-install-linux-x86_64
curl -fsSL https://storage.googleapis.com/virtax-releases/releases/0.1.27/SHA256SUMS | sha256sum -c --ignore-missing
chmod +x virtax-install-linux-x86_64
```

```
[release]
url = "https://storage.googleapis.com/virtax-releases"
version = "0.1.27"
```

```
./virtax-install-linux-x86_64 up cluster.toml
```

On a Linux computer that you can throw away afterwards, `proof/cluster.sh 0.1.27` in this repository does all of it and makes a cluster of one server.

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
2. **It is held still only for the last changes,** 0.14 to 1.64 seconds in our tests ([measured](MEASURED.md#moving-measured)). Then it goes on at the new server, with its address, its memory and its disks as they were.
3. **The old server sends its packets after it.** The world still looks for the machine at its old place. What comes for it there goes over an encrypted line to its new place, and its answers go back the same way. New connections the machine opens itself leave by the new server.

**Without a front the old server has to stay on until its old connections end.** The same goes for the new ones that still come to the old address or its public ports. `ferry moves` says how many go on through it. Once you have pointed your names at the new cluster and none is left, `ferry moves --off shop` ends the forwarding, stops what is left there, and says that this server can be switched off. `ferry moves --end shop` does it at once, whoever still goes through.

### Without a restart, or made ready first

**Between servers with similar processors the machine moves as it is.** Before anything is copied, Ferry holds it still for a moment (0.02 to 0.04 s in our tests), reads what its processor was shown to have, and asks the new server. That one compares every feature, and gives the machine's state to a processor of its own that never runs. Then `ferry move` says one of three things:

- `shop can move as it is, to AMD EPYC 9V45: all that its processor was shown to have is there`, and the move goes on.
- It lacks something there. Ferry names it, says that nothing was copied, and that `ferry ready shop` helps, which restarts it once. The machine runs on where it is. The new server still waits, so the same `ferry move` can be said again after that.
- It lacks something that `ferry ready` would not help with either. Then it can go to another server only.

`ferry ready` stays the way for a move between Intel and AMD, or to a server with an older processor. virtax itself does not promise that a machine goes from Intel to AMD: it shows a machine what the server it starts on has. It works here because `ferry ready` shows the machine only what both have.

### There are never two of it

The new server gets the machine held still and may not let it go on before the old one says so. The old one first writes down for good that the machine is gone. If Ferry is killed or the line is cut before that, the machine goes on at its old place. After that it goes on at the new one, as soon as the new server hears it. Until it is known to run there, the old one stays paused, and what it would send reaches nobody even if somebody resumed it. If one of the two servers is lost for ever in that very moment, only you can know: `ferry moves --take-back shop` on the old one, or `ferry moves --take-over shop` on the new one, lets it go on there.

Ferry 0.6.0 had a gap here: a machine that had just come, went on to a third server at once, and whose Ferry was killed in that moment, woke up at the place it had left as well. It was muted there. Since 0.6.1 `ferry move` waits up to 30 s until the arrival is noted, and then refuses. What 0.6.1 does not cover yet is [listed](MEASURED.md#model-measured).

What it needs, and what it cannot do:

- **What counts is what the machine was shown when it was last started,** and that is all its server's processor can do. So it goes to the same model, or to one that has more, in the same maker's line. Clouds hide different things on the same model, so only the check knows.
- **What Ferry does not know, it refuses.** A leaf of the processor's description that this Ferry has no rule for has to be the same on both servers.
- **The machine's kernel keeps the guards it chose.** Linux looks once, when it starts, which faults of its processor it has to guard against, such as Meltdown. After a move to another model it goes on with the old choice, and may lack a guard that the new processor needs, until it is started anew. Ferry says so when the models differ. The same is true after `ferry ready`, and was before.
- Both servers need the same version of Ferry. 0.6.x and 0.5.x do not move machines to each other, and say so. Between 0.6.0 and 0.6.1 we have not tried it.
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
- **It is much slower in the tab** than on its server, as every machine in a tab is ([measured](MEASURED.md#visit-measured)).
- **The old server has to stay on,** and the line to it has to hold. Everything goes through it.
- **If that server loses its power during a visit,** the machine starts anew when the server is back, by itself, from its disks as they were at the last round. Whatever a program had flushed to its disk before it confirmed something is there ([measured](MEASURED.md#power-measured)). What was only in the machine's memory is gone, and connections break, as with every power cut. For this the server writes what the machine writes in the tab to its own disk before the answers go out.
- **Only in a cluster with one worker.** To take the machine home virtax has to stop it and start it again. A stopped machine belongs to no worker, and virtax starts it on any that has room. Usually that is the old one, but nothing promises it, and only the old one has the visit. `ferry visit` refuses in a larger cluster. [What we tried](MEASURED.md#workers-measured).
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

## Build it

```
cargo build --release --target x86_64-unknown-linux-musl         # ferry
tab/build.sh native out/native                                    # what a push learns with
tab/build.sh web out/web                                          # the page's processor; needs Emscripten
```

[`check.yml`](.github/workflows/check.yml) has every step.

[Back to the README](README.md)
