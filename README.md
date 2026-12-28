# Ferry

Ferry takes a running [virtax](https://virtax.dev) machine out of its cluster, while it runs: as a link, into another cluster, or into a browser tab.

**[Try it now: a running server, inside your browser](https://iftikar0016.github.io/ferry/).** It is a small made-up web shop. It ran on a server until Ferry took a copy, and in your tab it goes on. Buy something, look around in its shell, or break it: it is yours alone.

## What it does

| | What happens | Who is connected stays connected |
|---|---|---|
| **A link** (`ferry push`) | A copy of the running machine becomes a link. Open it in a browser tab, or let it go on in any virtax cluster (`ferry land`). The machine itself runs on. | It is a copy: with a new address |
| **A move** ([`ferry move`](docs/moving.md)) | The machine itself goes to another virtax cluster over the internet. | Yes |
| **A visit** ([`ferry visit`](docs/visiting.md)) | The live server itself goes into a browser tab, runs there, and comes home. | Yes |

No program starts again. A counter counts on, a database keeps its clients, an open file stays open. A machine you push keeps running and hardly notices: its longest stop was about a tenth of a second. Nothing of virtax is changed.

**Why someone needs it.** A fault that shows in one running machine can be handed on as that very machine, in the middle of what it was doing. A machine can go to another provider without its programs starting again. And anyone can try a server that is ready and running, with nothing to install.

## The main results

All of it was run, on real clusters, most of it on GitHub's public computers. [All numbers, with their runs and everything that failed](docs/measured.md).

- **Links:** 228 running machines, 60 of them Postgres under full load, landed whole in 14 other clusters, between Intel and AMD. One more did not answer the test. In a browser, 138 of 138 commands gave the same answers as on the server.
- **Moves:** in [one whole run](https://github.com/iftikar0016/ferry/actions/runs/52050533201) the machine was held still for 0.16 s when it only talked to its clients, and for 0.41 to 0.67 s with Postgres at full work (the middle ones; the worst was 1.64 s). None of 512 connections broke, and no confirmed write was lost.
- **Visits:** 139 of 139 came home ([whole run](https://github.com/iftikar0016/ferry/actions/runs/52095327020), [80 more](https://github.com/iftikar0016/ferry/actions/runs/52097638125)). The machine was held still for about 0.05 s on the way in and 0.11 s on the way home, 0.9 s when the tab was simply closed. None of 556 connections broke, and none of 3.1 million confirmed writes was lost.
- **Programs nobody changed:** nginx, Redis and OpenSSH went through 24 visits and 12 moves with clients at work on them. None of 228 clients broke ([more](docs/measured.md#programs-measured)).
- **One hour of going back and forth:** 22 moves in one hour, and 22 visits in another. 2,178 clients came and went, none was cut off, and none of 1.35 million confirmed rows was lost ([more](docs/measured.md#hours-measured)).
- **When the server loses its power during a visit:** in 21 cuts not one row was lost that had been confirmed from the tab ([more](docs/measured.md#power-measured)).
- **Things go wrong on purpose:** we killed Ferry or the browser, or cut the line, at every step of a move and a visit. Each time exactly one machine went on.

## Which virtax

**Ferry 0.5.1 is tested with virtax 0.1.24.** Use that version if you can. Ferry works beside virtax and relies on parts of it that nobody promised to keep, so a newer virtax can break it: 0.1.24 broke Ferry 0.5.0 within hours. [A test](https://github.com/iftikar0016/ferry/actions/workflows/daily.yml) tries the newest virtax every day; when it is red, stay with 0.1.24.

To install exactly this version, take the installer of 0.1.24 and name the version in your `cluster.toml` as well:

```
curl -fsSLO https://storage.googleapis.com/virtax-releases/releases/0.1.24/virtax-install-linux-x86_64
curl -fsSL https://storage.googleapis.com/virtax-releases/releases/0.1.24/SHA256SUMS | sha256sum -c --ignore-missing
chmod +x virtax-install-linux-x86_64
```

```
[release]
url = "https://storage.googleapis.com/virtax-releases"
version = "0.1.24"
```

```
./virtax-install-linux-x86_64 up cluster.toml
```

On a Linux computer that you can throw away afterwards, `proof/cluster.sh 0.1.24` in this repository does all of it and makes a cluster of one server.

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

**4. Make the link.** Ferry asks first, because a link gives everything away ([see](#a-link-gives-everything-away)). The machine keeps running.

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

`vx machine list` now shows it, a machine like any other. Over a slow line, add `--early`: the machine runs as soon as its disks are here ([how](docs/limits.md#starting-early-in-a-cluster)).

**7. Remove Ferry again.** Your machines stay.

```
ferry uninstall
```

Two more commands: `ferry look LINK` says what a link holds, and `ferry fits LINK` whether that machine can go on here.

**Then try a move or a visit.** A move needs a second cluster: say `ferry receive` there, and here the line it prints ([how](docs/moving.md)). A visit needs only a browser: say `ferry visit shop`, and open the link it prints ([how](docs/visiting.md)).

## A link gives everything away

Whoever has the link has the machine: its memory and its disks, with every password and key in them. Ferry says so and asks before it makes one.

The files themselves are encrypted. The key is only in the link, after the `#`, and a browser sends that part to no server.

## What it cannot do

The most important limits. [All of them](docs/limits.md), and those of [a move](docs/moving.md) and [a visit](docs/visiting.md).

- For another cluster a machine has to be made ready first, which restarts it once.
- In a tab only machines with one processor run, 30 to 60 times slower than on the server. Copies there have no network to the outside.
- After a move or during a visit the old server has to stay on: the old connections go through it.
- Moves and visits take machines with one network card. A visit needs a cluster with one worker, and `ferry visit` refuses in a larger one ([why](docs/visiting.md)).
- Ferry runs as root on the worker, on Linux and x86-64 alone.

## Read more

- [How it works](docs/how-it-works.md), what we found in virtax, earlier work by others, and how to build it
- [What was measured](docs/measured.md), what failed on the way, and the safety rules we broke on purpose
- [Moving a machine](docs/moving.md) and [a visit to a browser tab](docs/visiting.md), step by step
- [What Ferry cannot do](docs/limits.md), and starting before everything has arrived

**What is new,** as far as we know: no running machine had left a virtax cluster before, and others who run systems in a browser start them there or take up what had run in one ([earlier work](docs/how-it-works.md#earlier-work)). Moving a machine with its open connections is not new: that was done on Xen in 2007.

**Made for the [virtax holiday hackathon](https://virtax.dev/hackathon/)** (21 December 2026 to 2 January 2027). Everything in this repository was made during it: the [first commit](https://github.com/iftikar0016/ferry/commit/1126cfe) is of 25 December 2026. Not ours are the processor of Bochs, which the build fetches, and the libraries that `Cargo.toml` names.

## Licences

Ferry is under the [Apache License 2.0](LICENSE). The page's `machine.wasm` and `ferry-learn` contain the processor of Bochs, © The Bochs Project, under the [GNU LGPL 2.1 or later](tab/LICENSE.bochs); `tab/build.sh` fetches its source at a fixed commit, applies [our few changes](tab/bochs.patch), and builds both again. The messages in `crates/dock/proto` describe virtax's own interfaces, as far as Ferry uses them.
