# Ferry: what was measured

[Back to the README](README.md) · [GUIDE](GUIDE.md): every command and its limits · [INSIDE](INSIDE.md): how it works

**On this page**

- [The strongest points](#the-strongest-points)
- [What was measured](#what-was-measured): [the final test](#final-measured) · [on virtax 0.1.27](#virtax-0127) · [the final test of 0.6.0](#final-060) · [at Google](#google-measured)
  - Links: [into another cluster](#links-measured) · [in a tab](#tab-measured)
  - Moves: [moving a machine](#moving-measured) · [without a restart](#asis-measured) · [an old server that is gone](#front-measured)
  - Visits: [to a browser tab](#visit-measured) · [power cuts](#power-measured) · [more than one worker](#workers-measured)
  - Both: [programs nobody changed](#programs-measured) · [one hour of going back and forth](#hours-measured)
  - What failed: [the clock](#clock-measured) · [found at Google](#found-at-google) · [a damaged database](#damaged-database) · [crashes in our test servers](#crashes-measured)
- [Its safety rules, broken on purpose](#its-safety-rules-broken-on-purpose)
- [Every state of a small model](#model-measured), and the weak spots it found

## The strongest points

- **From Intel to AMD, live.** A server with a busy Postgres moved from an Intel to an AMD server over the internet: held still for 0.41 s, the middle one of five moves, and no connection broke ([measured](#moving-measured)). The machine is restarted once beforehand, to make it ready. Moving a machine with its connections is no world first: that was done [in 2007](INSIDE.md#earlier-work).
- **The old server can go.** On rented servers at Google a machine with a busy Postgres moved five times between Intel and AMD behind a [front](GUIDE.md#switching-the-old-server-off). Then its old server was deleted for good, and the same 31 connections went on ([measured](#google-measured)).
- **Through a browser tab into another cluster.** A live server went into a tab and straight on to another cluster: 33 trips, 14 of them between Intel and AMD, and no connection broke ([measured](#visit-measured)).
- **22 visits in one hour, the same four clients.** They stayed connected through all of them ([measured](#hours-measured)).
- **A test for everyone:** open the [demo](https://iftikar0016.github.io/ferry/), look at its shop, and buy nothing. After #42 Lars the next "random" customers are Ada, Ada, Jun, Kaya, Ivo, Dana and Mina, for every visitor ([the next ones too](#the-customers), if you come to its shop later). The shop had drawn its random numbers in advance, and they came along in its memory.
- **What was hard:** getting a running machine out of a virtax that nobody changed, our own versions of virtax's devices in the tab, and keeping connections that virtax has forgotten ([how it works](INSIDE.md#how-it-works)).
- **We broke 37 safety rules on purpose,** and the tests notice every one ([the list](#its-safety-rules-broken-on-purpose)).
- **We found something in virtax:** it refused machines that could go on, and mended it in 0.1.27 ([what we found](INSIDE.md#what-we-found-in-virtax)).

## What was measured

Everything here was run, not estimated. The [proof](proof) and [tab/test](tab/test) folders have the programs. A number is linked to the public run on GitHub's computers that it comes from, or, where it was measured elsewhere, to the program that measured it. Among [all runs](https://github.com/iftikar0016/ferry/actions) are failed ones: the earlier ones are from development, and where a red one counts here, it says so. GitHub keeps the logs for 90 days.

<a id="final-measured"></a>**The final test of 0.6.1, on virtax 0.1.26.** Everything was run once more on exactly its code. This counts what the logs show, not how many jobs were green: many jobs got no fitting computer, tested nothing, and are red for it. Those parts were run again.

| What | How much | Broke or lost | Run |
|---|---|---|---|
| Visits, with Postgres at work: short ones, three of 10 minutes, on a slow line and on a far one | 65 | 0 of 260 connections, 0 of 2,729,879 writes | visits, [first](https://github.com/iftikar0016/ferry/actions/runs/52485142294) and [again](https://github.com/iftikar0016/ferry/actions/runs/52512333680), both red |
| Visits on a far line in which 24 MiB were read from the disk for the first time | 9 | 0 of 36 connections, 0 of 1,039,014 writes | the same |
| First visits of machines that had only just been made | 72 | 0 of 288 connections, 0 of 1,274,102 writes | the same |
| Visits in which Ferry, the browser or the line was killed or cut, or the machine switched off | 51 | 0 of 188 connections, 0 of 660,082 writes | the same |
| From the tab on to another cluster, 7 of them killed or cut | 14 | 0 of 56 connections, 0 of 353,814 writes | the same |
| Visits and moves of nginx, Redis and OpenSSH as they come | 24 and 12 | 0 of 228 clients | the same |
| One hour of visits, and one hour of moves | 22 and 22 | 0 of 1,032 and 0 of 1,116 clients that came and went, 0 of 544,161 and 0 of 907,348 rows | the same |
| Moves to another cluster, three of them compared byte for byte ([how](#moving-measured)) | 21 | 0 of 608 connections, 0 of 428,517 writes | moves, [first, red](https://github.com/iftikar0016/ferry/actions/runs/52485175586), and [again](https://github.com/iftikar0016/ferry/actions/runs/52515393026) |
| Moves without a restart, or refused and then made ready ([how](#asis-measured)) | 4 and 2 | 0 of 256 connections, 0 of 260,288 writes | the same |
| Moves in which Ferry was killed or its line cut | 48 | 0 of 192 connections, 0 of 982,414 writes | the same |
| Moves behind a [front](#front-measured), and its old server ended or cut off | 7 | 0 of 62 connections, 0 of 234 clients that came and went, 0 of 80,034 writes | [front](https://github.com/iftikar0016/ferry/actions/runs/52485157959) |
| The same, with Ferry killed or a line cut on one of the three servers | 55 | 0 of 220 connections, 0 of 534,019 writes | the same |
| Power cuts during a visit | 25 | 0 of 10,706 rows | [power, red](https://github.com/iftikar0016/ferry/actions/runs/52485149441) |
| Commands in a tab and on the server | 138 | all the same | [commands](https://github.com/iftikar0016/ferry/actions/runs/52538399019) |

- **The clock** was right in all 65 visits: at worst 0.10 s behind, where the test allows 0.25 s.
- **Also right:** [the rules broken on purpose](https://github.com/iftikar0016/ferry/actions/runs/52485169518); landings that began early, on [0.1.26](https://github.com/iftikar0016/ferry/actions/runs/52542366745) and [0.1.25](https://github.com/iftikar0016/ferry/actions/runs/52543796878); [the whole way](https://github.com/iftikar0016/ferry/actions/runs/52545215165); the demo in [four browsers](https://github.com/iftikar0016/ferry/actions/runs/52548680799).
- **The iPhone:** in that run Safari did not start there. In [the next](https://github.com/iftikar0016/ferry/actions/runs/52567227343) one of two visits lost Safari's session after a reload; we could not find out why. The same step then went well [three](https://github.com/iftikar0016/ferry/actions/runs/52577708309) [times](https://github.com/iftikar0016/ferry/actions/runs/52579212059) [over](https://github.com/iftikar0016/ferry/actions/runs/52580410492).
- **The one-click try** went well with a visitor who [sends the server home](https://github.com/iftikar0016/ferry/actions/runs/52568773274) and one who [closes the tab](https://github.com/iftikar0016/ferry/actions/runs/52561969834). With no visitor at all it was not tested with 0.6.1: Cloudflare gave no link in three tries.
- **Bad lines** went as with 0.6.0 ([run](https://github.com/iftikar0016/ferry/actions/runs/52550062979), green whatever comes out, as it only measures).

<a id="virtax-0127"></a>**Ferry 0.6.1 on virtax 0.1.27.** It came out after that test, on 30 December. This part was run on it, and all of it was right:

| What | How much | Run |
|---|---|---|
| Visits, 35 of them with something killed or cut | 132, and some from the tab on to another cluster | [visits](https://github.com/iftikar0016/ferry/actions/runs/52660163933) |
| `ferry move` between Intel and AMD | 4: refused as they were, moved after `ferry ready` | [moves](https://github.com/iftikar0016/ferry/actions/runs/52663243997) |
| Moves in which Ferry was killed or its line cut | 24 | the same |
| Install from the GUIDE, use, and remove, as a stranger does | every step | [stranger](https://github.com/iftikar0016/ferry/actions/runs/52671587516) |
| The small daily test | all of it | [daily](https://github.com/iftikar0016/ferry/actions/runs/52671587669) |

No connection broke, and of more than 3 million confirmed writes none was lost. Not tried: a cluster that was upgraded from 0.1.26 to 0.1.27, and a move between the two.

<a id="final-060"></a>**The final test of 0.6.0, on virtax 0.1.25.** Everything was run once more on exactly its code. This counts what the logs show, not how many jobs were green.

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

- **Also green:** landings that began early, on [0.1.25](https://github.com/iftikar0016/ferry/actions/runs/52347815700) and [0.1.24](https://github.com/iftikar0016/ferry/actions/runs/52352172621); [the whole way](https://github.com/iftikar0016/ferry/actions/runs/52347822286); [33 rules](https://github.com/iftikar0016/ferry/actions/runs/52347116676) and five more of a visit, each broken on purpose and noticed, and the four that need three computers ([1](https://github.com/iftikar0016/ferry/actions/runs/52360677677), [2](https://github.com/iftikar0016/ferry/actions/runs/52360687830), [3](https://github.com/iftikar0016/ferry/actions/runs/52360695285), [4](https://github.com/iftikar0016/ferry/actions/runs/52360703165), each red as it has to be); the demo in [five browsers](https://github.com/iftikar0016/ferry/actions/runs/52352156639) and on [bad lines](https://github.com/iftikar0016/ferry/actions/runs/52352162268); the [one-click try](GUIDE.md#try-a-visit-yourself-in-three-steps) with a visitor who [sends the server home](https://github.com/iftikar0016/ferry/actions/runs/52352200159), one who [closes the tab](https://github.com/iftikar0016/ferry/actions/runs/52360533006), and [none at all](https://github.com/iftikar0016/ferry/actions/runs/52352217810); and on virtax 0.1.24 another 25 visits.
- <a id="clock-measured"></a>**Why the visits are red: the machine's clock.** In two of the 65 it was 0.26 and 0.37 s behind afterwards, and the test allows 0.25 s. Its time of day was right. Ferry sets the clock forward to the moment at which the machine should go on at home, and reckons with 0.08 s for the last step. Those two servers were slow, and needed longer. To the machine that is like standing still for a moment longer.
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

To a host that takes every lost packet for a full line (CUBIC), all of it takes much longer: at 10 % loss 34 to 39 s for the shell ([run](https://github.com/iftikar0016/ferry/actions/runs/51915279988)). From 30 % loss on, the shop never opened there. In nine runs of 19 visits for each line, with 120 to 300 s of patience, the shop came in 19 of 19 at 10 % loss, after 63 to 118 s; at 30 % and 80 ms only a shell came, in 5 of 19, after 84 to 194 s; at 30 % and 600 ms, and at 50 %, nothing did ([the last of them](https://github.com/iftikar0016/ferry/actions/runs/52550062979)). The page then says so. The table above was not repeated for 0.6.1, as the page did not change.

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
- **On a far line a visit could end by itself,** when a program was read from the disk in the tab for the first time. The machine stands still while a piece of its disk is fetched, and each piece cost the way there and back. After 5 s without a word the server took the tab for lost, and took the machine home, with nothing lost. We noticed it in the first [one-click tries](GUIDE.md#try-a-visit-yourself-in-three-steps). Since 0.5.2 the pieces that follow come along, and asking for one counts as a sign of life. And the files that virtax shows every machine come while it still runs at home: before, the first command in a tab half a second away waited 19 s for them, and now 0.6 s. A machine that reads 24 MiB for the first time, 120 ms away and back, lost its visit 6 times in 6 before ([run](https://github.com/iftikar0016/ferry/actions/runs/52269117116)) and 0 times in 9 in the final test. Clients wait less there, too: 7.05 s at worst with 0.5.1, and 6 s or longer in 3 of 33 visits ([24 of them](https://github.com/iftikar0016/ferry/actions/runs/52250747247)); now 1.7 s at worst in 18.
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
- <a id="damaged-database"></a>**One damaged database, not explained:** the night before, in 23 cuts with that same faulty build, Postgres did not start again after one, with the machine at home ([run](https://github.com/iftikar0016/ferry/actions/runs/52177518660)). In the 663 cuts it did not happen again, nor in 100 more with that build on virtax 0.1.25 ([run](https://github.com/iftikar0016/ferry/actions/runs/52260022638)). But none of these 160 with Ferry was on that model of processor, a Xeon Platinum 8573C. So we do not know whose fault it was. It was on an 8573C and with ordinary memory, so it may have been the memory of the test's server (see below). We cannot show it any more.
- So the same goes for a machine before its visit and once it is home again: with 0.1.23, in three of the cuts on the way home or right after, 20 rows were lost that had been confirmed when it was home, and with 0.1.25, in two of them, 10 rows.
- **Broken on purpose:** with the server's log only in its memory, 104 to 854 confirmed rows were gone after each cut ([run](https://github.com/iftikar0016/ferry/actions/runs/52123625334), red because of other tests in it), and in the final test 110 to 813 after eleven of twelve; in the twelfth nothing had been confirmed from the tab yet.
- Until Ferry 0.5.0 the machine started from its disk as it was when it left, and everything written during the visit was lost.
- <a id="crashes-measured"></a>**New machines that crashed: it was our test servers' memory, not Ferry and not virtax.** In these virtual servers, three layers of virtualization deep, a machine that had only just been made sometimes stopped answering, mostly on its first visit: 36 of 507 on GitHub's computers at Microsoft, and none of 447 on those at Amazon. GitHub's own kernel now and then moves the memory of the programs on it, and so that of our servers. At Microsoft, whose virtualization is the layer below, programs in the servers then read what stood in a page before. So [the servers now get memory that is set aside](proof/power/server.sh) before they start and that no kernel moves.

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

<a id="model-measured"></a>
## Every state of a small model

Kill trials try one thing at a time. So we also wrote down as a small model who may let a machine go on ([`proof/model`](proof/model)): the old server, the new one, a front and a browser tab, with the steps that Ferry's code has. A program then goes through every state that this model can reach. Words between the servers get lost, come late or come twice. Each program can be killed, and in the worlds with power cuts each server can lose its power, at any moment and as often as it likes. In every state two rules have to hold: the world never hears two of a machine, and a machine never goes on without a write that was confirmed. The walk also looks for states in which the machine goes on nowhere, or in which something is left for ever.

| What can happen, with the code of Ferry 0.6.1 | States | Nothing wrong is found |
|---|---|---|
| One move, with kills and power cuts; its invitation is used twice | 4,624 | yes |
| One move, while somebody wakes the old copy at any moment | 3,658 | yes |
| One move, and one server is lost for good | 2,937 | yes |
| One or two moves behind a front | 4,027,108 | yes |
| Two moves of one machine, with kills and power cuts | 579,720 | yes |
| A visit to a tab, and from there to another cluster, with kills and power cuts | 151,891 | but for three weak spots |
| A visit and two moves, asked for at any moment, with kills | 14,563,067 | but for two weak spots |
| Five small worlds for rare pairs of events, such as a woken old copy and a power cut | 6,634 | but for four weak spots |

That is 19,339,639 states. The weak spots are the five below that are not mended. The walk, the broken rules and the shortest way to each weak spot took 52 minutes on one of GitHub's computers ([run](https://github.com/iftikar0016/ferry/actions/runs/52485166894)): `python3 proof/model/walk.py`.

- **Would it notice a fault?** We broke 30 rules in the model, one at a time, and it noticed every one (`walk.py rules`). Three of them are the weak spots that 0.6.1 mends, put back in. Two more are the holes that we had found in 0.6.0 by reading the code, before its release: a move could begin while a visit waited for its tab, and a visit looked only at the first of several moves. The model needs 17 and 32 steps to come upon them.
- **Is the model like the real Ferry?** We recorded 106 kill trials of Ferry 0.6.1 with virtax 0.1.26 ([run](https://github.com/iftikar0016/ferry/actions/runs/52524281313)): 48 moves, 51 visits and 7 goings from a tab to another cluster. Ferry's journal names nearly every step. All 106 recordings are ways that the model allows, 1,437 steps in all, each step in its place ([`fit.py`](proof/model/fit.py), [recordings](proof/model/recordings)). So that this means something, we spoiled the recordings: a step left out, doubled or moved. Of 4,150 spoiled ones 3,784 were noticed. In these trials no connection broke, and of 1,922,349 confirmed writes none was lost. Before that we had recorded the same 106 trials of 0.6.0 with virtax 0.1.25. They fit too, and that first comparison showed two moments that the model lacked. They are in it now. The 55 trials with a front were not recorded; they ended as the model allows.
- **What it found in Ferry 0.6.0.** Eight weak spots that no trial had come upon. All but the one with Ctrl-C need a power cut, a kill or somebody's command in one short moment. We saw six of them on real servers. The first three are mended in 0.6.1:

| When | What happened in 0.6.0 | With 0.6.1 |
|---|---|---|
| The server loses its power right after a machine left for its tab, before the tab's first round | The machine stayed held still, though Ferry said that it starts, 2 of 2 times ([run](https://github.com/iftikar0016/ferry/actions/runs/52464541920)). Nothing was lost, but somebody had to say `vx machine resume` | 20 power cuts at that moment, and it went on by itself after each ([16](https://github.com/iftikar0016/ferry/actions/runs/52480447918), [4](https://github.com/iftikar0016/ferry/actions/runs/52485166894)) |
| A machine that has just come moves on to a third server before Ferry has noted that it runs, and Ferry is killed | The copy it left woke up again, 1 of 1 ([same run](https://github.com/iftikar0016/ferry/actions/runs/52464541920)). It was muted, but after a power cut there the world could hear two. That power cut was not tried | `ferry move` waits up to 30 s for that note, and then refuses. Tried once: refused, and let go on when it was asked again after the note ([run](https://github.com/iftikar0016/ferry/actions/runs/52480447918)) |
| `ferry move` or `ferry visit` is killed before its service is there, or `ferry visit` is ended with Ctrl-C | The machine ran on, but could move or visit no more until a file was removed ([killed](https://github.com/iftikar0016/ferry/actions/runs/52464541920), [Ctrl-C](https://github.com/iftikar0016/ferry/actions/runs/52485063706)) | Ctrl-C at 18 moments for each command left nothing. A kill at 18 moments each left something 13 and 12 times, and `ferry moves --end` or `ferry visits --home` took it away each time ([run](https://github.com/iftikar0016/ferry/actions/runs/52485166894)) |

The other five are in 0.6.1 too. We tried them there with virtax 0.1.26, each moment held open on purpose, and saw three:

| When | What the model says happens | On real servers |
|---|---|---|
| The server loses its power in the moment in which virtax starts the machine for its way home | When the server is back, virtax starts the machine as it was before the visit, until Ferry stops it | not seen in 14 cuts: Ferry was faster each time |
| Ferry is killed between two notes, when a machine goes from its tab to another cluster | The machine runs on, but can move or visit no more until a file is removed | seen, 8 of 8 |
| Ferry is killed right after a machine switched itself off or started itself anew in the tab | It is let go on at home as if it had not | seen, 8 of 8 |
| Somebody wakes the old copy in the moment in which Ferry brings the machine home | What the old copy writes stays on the disk | seen, 16 of 16 |
| The new server loses its power right after a machine came | What was written last may be missing. virtax itself promises no more ([above](#power-measured)) | not seen in 24 cuts, with a machine that writes little |

The runs: [first](https://github.com/iftikar0016/ferry/actions/runs/52585532024), [second](https://github.com/iftikar0016/ferry/actions/runs/52595897653), [third](https://github.com/iftikar0016/ferry/actions/runs/52605530945). The first two are red. In the first, an early version of a change took every return for a disturbed one; in the second, the power cuts for the last row did not come about. Changes for the three that were seen exist and held in about 40 trials each, but they have not been through the complete test, so they are not in 0.6.1.

Two of the runs linked here for 0.6.1 are red ([one](https://github.com/iftikar0016/ferry/actions/runs/52480447918), [two](https://github.com/iftikar0016/ferry/actions/runs/52485166894)): GitHub refused some downloads, some computers had no processor of Intel's, and in the first the kill test found leftovers and was run again in the second, where it was right.

With one small change for each of the eight the model finds nothing any more.

- **The [run](https://github.com/iftikar0016/ferry/actions/runs/52464541920) with 0.6.0 is red** for two reasons. Its comparison used a model that called three steps by wrong names and lacked a moment at the end of a move; the recordings were compared again with the corrected one. And in one of the 51 visits a client waited 27.8 s, where the test allows 25: Ferry had been killed after somebody woke the old copy, and compared the whole disk on a slow computer. In none of the 106 did a connection break, and of 1,974,641 confirmed writes none was lost.
- **What this does not prove.** A model is not the program. It leaves out how the bytes are copied, how long things take, the packet programs in the kernel, disks that fail, several machines at once, and `--give-up`. It takes virtax for what its source of 0.1.25 says, and takes it that virtax carries out what a killed Ferry had asked for before Ferry, started again, asks for the next thing. For the front only the ends of older trials were compared, as nobody had kept what its servers said. And if somebody says that a server is lost for good and it is not, there can be two: only a person can know that.

[Back to the README](README.md)
