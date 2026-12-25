# Ferry

**A running [virtax](https://virtax.dev) machine becomes a link.** In another virtax cluster it goes on where it was, at full speed. In a browser tab anyone can step inside it, with nothing to install and no server that runs it.

```
$ sudo ferry push shop /srv/machines
Whoever has this link has shop: everything in its memory and on its disks, passwords and keys included.
Make the link? [y/N] y
shop holds 422 MiB; 406 MiB were new, 150 MiB sent, 8.2 s
A page needs 3.5 MiB of it to go on
/srv/machines#shop.eXA2yFlNucQM9iuc…

$ sudo ferry land http://…/#shop.eXA2yFlNucQM9iuc…        # on another worker, of this cluster or of any other
shop goes on here after 4.7 s; 140 MiB fetched
```

The same address, opened in a browser, is the machine: its memory, its disks, its programs in the middle of what they did.

Not an image of it: no program starts again. A counter counts on from where it was, a database goes on with its clients still connected, an open file is still open. The machine that was pushed runs on and notices nothing.

## What it does

| | |
|---|---|
| `ferry ready MACHINE` | Restarts a machine once, with a processor that nearly every server has, so that it can go on elsewhere |
| `ferry push MACHINE PLACE` | Makes a link of a running machine. `PLACE` is a folder any web server can serve, or a container registry |
| `ferry land LINK` | Lets the machine go on in this cluster, as an ordinary virtax machine. It is put on the network you name, or on the cluster's only one; where there is none or more than one, `land` makes one called `ferry`, which stays |
| `ferry look LINK`, `ferry fits LINK` | Says what a link holds, and whether it can go on here, before anything is fetched |
| `ferry serve FOLDER` | A small web server for a folder of machines |

**A link gives away everything.** Whoever has it has the machine's memory and disks: passwords, keys and customers included. Ferry says so and asks before it makes one. What lies in the folder or the registry is sealed (XChaCha20-Poly1305) with a key that is only in the link, behind the `#`, which a browser sends to nobody.

## Run it

On a worker of a virtax cluster, x86-64:

```
curl -fsSL https://github.com/iftikar0016/ferry/releases/latest/download/install.sh | sudo sh
export VIRTAX_API=… VIRTAX_API_KEY=…
sudo -E ferry ready shop
sudo -E ferry push shop /srv/machines
ferry serve /srv/machines --listen 0.0.0.0:7600
```

`sudo ferry uninstall` removes it. It changes nothing of virtax: no setting, no restart, no module.

To see it land elsewhere without a second cluster at hand, [`proof/cluster.sh`](proof/cluster.sh) makes one of any throwaway computer that has KVM; [our tests](.github/workflows/second-cluster.yml) do so on GitHub's.

## How it works

**Getting a running machine out of virtax whole.** virtax can capture a machine to a point and start others from it, inside one cluster. It has no way to take one out. A virtax worker keeps a few monitors waiting, each behind a socket, and hands one of them a machine when it is needed. Ferry puts a socket of its own in the place of one, for the seconds a push takes, and asks the cluster for a copy of the machine. The worker hands that copy to Ferry as it would to its own monitor: the state of the processors, the memory (read through virtax's own kernel module, by its public interface) and the disks (over vhost-user, from virtax's own storage server). No machine stops for it.

**Putting it into another.** The same the other way round. Ferry asks the second cluster for an empty machine of the same shape, is handed it, fills its memory and disks, and then has *the cluster* capture it. That makes a genuine virtax point, and virtax's own monitor starts the machine from it. What lands is a machine like any other: it can be captured, moved, hibernated and pushed on.

**Going on with another processor.** A machine is shown what its server's processor can do when it starts, and may rely on that ever after. Two servers of the same make and year, in two clouds, differ in what they hide. `ferry ready` starts a machine under virtax's own monitor with a filter that shows it x86-64-v3 and little more. Before it lands anywhere, Ferry compares what the machine was shown with what is there, then has KVM take the very state on trial. What cannot go on is refused before anything is fetched, in words, with an exit code of its own.

**The browser.** The page runs the processor of [Bochs](https://bochs.sourceforge.io), compiled to WebAssembly, with a board of our own around it: the devices virtax's monitor gives a machine (disk, network card, vsock, memory, clock, interrupt controllers), taken up in the middle of what they were doing. It gets into the machine the way virtax does, by gRPC to the init that virtax puts into every machine, so a shell needs nothing prepared inside. A web server in the machine is shown beside the shell.

**Starting before it is all there.** A machine that goes on touches little of what it holds, scattered all over it. While a push reads the machine, a throwaway copy of it runs for a few seconds in the same software processor, opens a shell and asks its web servers for a page. Every page of memory and disk it touched goes into one small file, which the browser fetches first. The rest comes when it is touched.

**Only what changed.** Memory and disks are cut into pieces of 64 KiB, named by a keyed hash. The next push under the same link finds the pieces that are there and sends the others.

## What was measured

Everything here was run, not estimated. The [proof](proof) and [tab/test](tab/test) folders have the programs.

**Into another cluster.** A server of ours at Google (Intel Cascade Lake) pushed running machines at different moments: test machines, and Postgres 17 with eight clients of pgbench at full work. They were landed in nine clusters that `proof/cluster.sh` had just made on computers of GitHub's.

| virtax there | Landed on | Test machines | Postgres under load |
|---|---|---|---|
| 0.1.19 | AMD EPYC 9V45 | 20 of 20 whole | 1 of 1 whole |
| 0.1.19 | Intel Xeon 6973P-C | 20 of 20 whole | 1 of 1 whole |
| 0.1.21 | Intel Xeon 6975P-C | 20 of 20 whole | 1 of 1 whole |
| 0.1.21 | AMD EPYC 9V74 | 20 of 20 whole | 0 of 1: it did not answer the test, see below |
| 0.1.21 | AMD EPYC 9V45, twice | 8 of 8 whole | 12 of 12 whole |
| 0.1.21 | AMD EPYC 7763, three times | 12 of 12 whole | 18 of 18 whole |

A test machine of 80 MB went on after 2 to 6 s. *Whole* means: the same secret in memory; a counter that goes on from where it was; the SHA-256 of a file in memory and of one on disk, read again from below the cache; and a log on disk without a gap. For Postgres: the four sums that every transaction of pgbench keeps equal are equal, all eight clients still work, and Postgres's own checker (`pg_amcheck --heapallindexed`) finds every table and index whole.

The one that is missing: a worker of 0.1.21 puts its own, newer init into a machine that comes from an older virtax, within the first seconds, and our question fell into that moment. The test then took the machine away without a second look, so we do not count it as whole. Since then the test asks again. It had to ten times in the five clusters after that, and each of those machines was whole.

In the last two clusters one more machine stayed for seven minutes, since there are things Linux asks of its processor only every five. Both were whole, and their kernels had nothing to complain of.

Before `ferry ready`, 80 landings on the same kinds of computers were all refused, clearly and before the machine was fetched: each of them hides something our server shows.

**The whole way**, in one cluster each of 0.1.20 and 0.1.21, by [`proof/round.sh`](proof/round.sh): installed by its installer, a machine made ready, pushed five times while it ran, landed five times, pushed on from where it had landed and landed again; then paused, hibernated and woken, captured, stopped and started like any other; and Ferry removed again, with nothing of it left.

**In a tab.** From one push, 119 everyday commands ran on the server and in the tab's machine. The tab's own code ran in Node for this, not in a browser: text tools, archives, gcc and g++, git, Python, Perl, Node, OpenSSL. So did 19 for Postgres, with a client selling in it all the while. All 138 gave the same output, letter for letter, and ended the same way. Machines from an AMD server go on in a tab as well. And they last: four machines lived an hour each in a time-lapse ([`tab/test/long.mjs`](tab/test/long.mjs)) without a word from their kernels. The tab runs about 185 million instructions a second on an Apple M6 (in Node 26, whose engine is Chrome's).

**How long until a shell is open in the tab.** The tab's own code, run in Node on the server, with the waits of three kinds of line put in:

| Machine, and all of it pressed | 40 Mbit/s, 50 ms away | 8 Mbit/s, 150 ms | 2.4 Mbit/s, 300 ms | Fetched until then |
|---|---|---|---|---|
| Alpine, 82 MB | 1.6 s | 4.0 s | 16 s | 3 to 4 MB in 1 to 3 requests |
| Node 24 on Debian, 520 MB | 3.4 s | 10 s | 30 s | 7 to 8 MB in 13 to 18 |
| Postgres 17 on Debian, 276 MB | 3.0 s | 10 s | 30 s | 8 MB in 3 |

Without learning at the push, the same three fetched 27, 36 and 44 MB in 94, 131 and 149 requests, one after another. In a Chromium beside the server the shell stood after 1 to 2 s. What is learned differs a little from push to push, and so do these numbers.

**Pushing again.** A test machine whose first push sent 88 MB in 5.6 s sent 5 to 5.5 MB in about 4 s each time after: 1 to 1.5 MB that had changed, and a new start for the page. Postgres under full load sent 595 MB in 27 s the first time, and 43 MB in 7.5 s the third. The machine runs on all the while.

## What is new here

- As far as we know, a running machine of virtax has never left its cluster before.
- A production virtual machine (KVM, a real server's processor, any OCI image) that goes on in a browser tab from where it was. Emulators in browsers start their own machines, made for them; this one was running on a server a moment ago, and nothing in it was made for a browser.
- Learning at the push, by running the machine, which of its pages a stranger will need first.

## What does not work yet

- **A machine has to be made ready first**, which restarts it once, or its processor has to be much like the one it lands on. Most servers show a machine more than others have.
- **In a tab:** one processor alone, no network to the outside, and 30 to 60 times slower than on the server: four small jobs that took 0.09 to 0.26 s there took 3.4 to 10 s in the tab. A shell, a small web server and a database answer well. A build of a large program does not.
- Ferry runs on the worker the machine is on, as root.
- In the first seconds after a landing, a command run inside may get no answer while a newer virtax gives the machine its own init. Ask again.
- Machines with their memory in more than one region (grown while they ran) are refused.
- Secrets that come from a cluster's secret store stay behind as entries, and `land` names them. What of them is in the machine's memory comes along.
- After a landing the machine has a new address in the new cluster. Connections to the outside have to be made again, as after any move between networks; those inside the machine go on.
- Container registries as a place are written, and not tested against a real one yet.
- A machine starts in another cluster only once all of it has arrived. In a tab it starts before.

## Build it

```
cargo build --release --target x86_64-unknown-linux-musl         # ferry
tab/build.sh native out/native                                    # what a push learns with
tab/build.sh web out/web                                          # the page's processor; needs Emscripten
```

[`check.yml`](.github/workflows/check.yml) has every step.

## Licences

Ferry is under the [Apache License 2.0](LICENSE). The page's `machine.wasm` and `ferry-learn` contain the processor of Bochs, © The Bochs Project, under the [GNU LGPL 2.1 or later](tab/LICENSE.bochs); `tab/build.sh` fetches its source at a fixed commit, applies [our few changes](tab/bochs.patch), and builds both again. The messages in `crates/dock/proto` describe virtax's own interfaces, as far as Ferry uses them.
