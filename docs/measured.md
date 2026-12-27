# What was measured

[Back to the README](../README.md)

## What was measured

Everything here was run, not estimated. The [proof](../proof) and [tab/test](../tab/test) folders have the programs. A number is linked to the public run on GitHub's computers that it comes from, or, where it was measured elsewhere, to the program that measured it. Among [all runs](https://github.com/iftikar0016/ferry/actions) are failed ones: the earlier ones are from development, and where a red one counts here, it says so. GitHub keeps the logs for 90 days.

**Into another cluster.** A server of ours at Google (Intel Cascade Lake) pushed running machines at different moments: test machines, and Postgres 17 with eight clients of pgbench at full work. They were landed in 14 clusters that `proof/cluster.sh` had just made on computers of GitHub's.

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

For the film of this project it was done once more, and recorded. The demo's machine was landed by its web address on an Intel Xeon Platinum 8573C (140 MiB, 6.7 s) and pushed on from there while it ran ([run](https://github.com/iftikar0016/ferry/actions/runs/51949422111)). That push went on in a browser, with a shell open after 3.8 of 151 MiB, and in five of five other clusters: on AMD EPYC 7763 and 9V74, and on Intel Xeon 6975P-C ([run](https://github.com/iftikar0016/ferry/actions/runs/51950913844)).

**The same memory, seen from inside.** The shop of the demo picks its customers at random, but Node draws random numbers in advance. In two visits to the public demo's machine, in a time-lapse, all 566 orders that were compared were the same ([`tab/test/in-node.mjs`](../tab/test/in-node.mjs) opens a machine so, on any computer). So were those of the film's machine and of its copies in a tab and in five other clusters ([run](https://github.com/iftikar0016/ferry/actions/runs/51950913844)), after they had parted: 133 of 133. Whoever opens the demo's shop finds #42 Lars at the top, and then come #43 Ada, #44 Ada, #45 Jun, #46 Kaya, #47 Ivo, #48 Dana and #49 Mina, unless they buy something themselves.

**Starting early in a cluster** ([`proof/early-many.sh`](../proof/early-many.sh)), over a line of 150 Mbit/s. All landed whole, on AMD EPYC and Intel Xeon:

| | Whole | Ran after | All here and an ordinary machine after | Held still for |
|---|---|---|---|---|
| Test machines ([one](https://github.com/iftikar0016/ferry/actions/runs/51832372132), [two](https://github.com/iftikar0016/ferry/actions/runs/51834280249)) | 40 of 40 | 2.6 to 3 s | 8.3 to 9.5 s | 0.2 to 1.5 s |
| Postgres with eight clients at full work ([one](https://github.com/iftikar0016/ferry/actions/runs/51832372132), [two](https://github.com/iftikar0016/ferry/actions/runs/51834280249)) | 10 of 10 | 14 s | 23 to 28 s | 1.8 to 2.9 s |

Over 60 Mbit/s ([`proof/early.sh`](../proof/early.sh)), a machine with 167 MB to fetch ran after 4.7 s and answered its first command 6 s later. Landed the ordinary way it ran after 25 s ([run](https://github.com/iftikar0016/ferry/actions/runs/51832445102)). The same script tries what must never go wrong (last [run](https://github.com/iftikar0016/ferry/actions/runs/51970374488)). A capture asked for too early waited, and a machine started from it was whole. A hibernation and a pause asked for too early were refused. A line that was dead for 12 s only made it take longer. When the line was lost for good, and when ferry was killed halfway, nothing wrong was saved, and the other machines on that worker ran on. Moving to another worker at that moment is refused in the same way, by the same check, but was not tried: that needs a cluster of two workers.

**The whole way**, in one cluster each of 0.1.20 and 0.1.21, by [`proof/round.sh`](../proof/round.sh) ([run](https://github.com/iftikar0016/ferry/actions/runs/51908458289)): installed by its installer, a machine made ready, pushed five times while it ran, landed five times, pushed on from where it had landed and landed again; then paused, hibernated and woken, captured, stopped and started like any other; and Ferry removed again, with nothing of it left.

**In a tab.** From one push, 119 everyday commands ran on the server and in the same machine open in real Chrome 159 ([`commands.yml`](../.github/workflows/commands.yml)): text tools, archives, gcc and g++, git, Python, Perl, Node, OpenSSL. So did 19 for Postgres, with a client selling in it all the while. All 138 gave the same output, letter for letter, and ended the same way. That was run nine times, on machines from Intel and from AMD servers ([1](https://github.com/iftikar0016/ferry/actions/runs/51817652771), [2](https://github.com/iftikar0016/ferry/actions/runs/51820410455), [3](https://github.com/iftikar0016/ferry/actions/runs/51823285909), [4](https://github.com/iftikar0016/ferry/actions/runs/51834280239), [5](https://github.com/iftikar0016/ferry/actions/runs/51900892813), [6](https://github.com/iftikar0016/ferry/actions/runs/51907492232), [7](https://github.com/iftikar0016/ferry/actions/runs/51908458163), [8](https://github.com/iftikar0016/ferry/actions/runs/51917917084), [9](https://github.com/iftikar0016/ferry/actions/runs/51920657001); the first, second and eighth are red for what else they tried: the long stay in its first form, and a time-lapse that did not know a new part of the page). And they last: seven times a Node and a Postgres machine each stayed open in real Chrome for 12 minutes, went on counting and selling, and their kernels had nothing to complain of (in runs 3 to 9). Longer times are tested faster than the clock: twelve machines lived an hour each in a time-lapse ([`tab/test/long.mjs`](../tab/test/long.mjs), the tab's code run in Node) without a word from their kernels, two in each of six runs ([1](https://github.com/iftikar0016/ferry/actions/runs/51834280239), [2](https://github.com/iftikar0016/ferry/actions/runs/51900892813), [3](https://github.com/iftikar0016/ferry/actions/runs/51907492232), [4](https://github.com/iftikar0016/ferry/actions/runs/51908458163), [5](https://github.com/iftikar0016/ferry/actions/runs/51920657001), [6](https://github.com/iftikar0016/ferry/actions/runs/51970353898)). The tab runs about 185 million instructions a second on an Apple M6 (in Node 26, whose engine is Chrome's, by [`tab/test/in-node.mjs`](../tab/test/in-node.mjs)).

**The public demo** ([`browsers.yml`](../.github/workflows/browsers.yml)), at its real address on GitHub Pages, each time in a browser that had nothing of it ([all five](https://github.com/iftikar0016/ferry/actions/runs/51908458270), and [20 more in Firefox](https://github.com/iftikar0016/ferry/actions/runs/51908458141)):

| | Visits that went well | Shell open after | Its shop open after |
|---|---|---|---|
| Chrome | 10 of 10 | 0.6 to 0.7 s, the first 1.7 s | 1.2 to 1.3 s, the first 2.7 s |
| Chrome as on a phone | 10 of 10 | 0.8 to 1 s | 1.4 to 1.7 s |
| Firefox | 30 of 30 | 1.1 to 3.7 s, one 6.1 s | 2 to 2.9 s in the 10 where it was timed |
| Safari | 10 of 10 | 1.1 to 1.8 s, the first 3.2 s | 1.9 to 2.7 s, the first 4.1 s |
| Safari on an iPhone, in Apple's simulator | 10 of 10 | 1.9 to 4.1 s, the first 39 s | 2.7 to 9.1 s, the first 45 s |

Those browsers ran on GitHub's computers, close to the host. The first iPhone visit was slow because the simulator had only just started: the page had come after 0.2 s and stood still for 28. From a home line far away that gave 4 to 10 Mbit/s that hour, 10 of 10 visits in Chromium went well ([`tab/test/browser.mjs`](../tab/test/browser.mjs), no public run): the shell was open after 1.7 to 6.6 s and the shop after 3.4 to 7.9 s. When the host's cache is empty, the first visit takes longer: up to 25 s until the shop. A visit fetches about 10 MB of 152.

**On a bad line.** The page keeps what has come of every file, fetches over up to three connections at once, and says what it waits for. If nothing comes for half a minute it offers to try again. This was tried over a line that the Linux kernel makes bad ([`tab/test/line.sh`](../tab/test/line.sh), [`lossy.yml`](../.github/workflows/lossy.yml)), to a host that speaks HTTP/2 and paces itself by BBR, each visit with up to 300 s to open the shop, or 120 s where connections die. Before: [loss](https://github.com/iftikar0016/ferry/actions/runs/51915623686), [every 8 s](https://github.com/iftikar0016/ferry/actions/runs/51917166172), [every 3 s](https://github.com/iftikar0016/ferry/actions/runs/51915877426). Now: [loss](https://github.com/iftikar0016/ferry/actions/runs/51920851932), [every 8 s](https://github.com/iftikar0016/ferry/actions/runs/51922090936), [every 3 s](https://github.com/iftikar0016/ferry/actions/runs/51922090719).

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

On hosts that lose, break off or delay answers ([`tab/test/host.mjs`](../tab/test/host.mjs)) it was opened in all five browsers as well ([run](https://github.com/iftikar0016/ferry/actions/runs/51915663877)).

**The demo got practice that your own link does not.** Before it was published, real Chrome visited it five times ([`demo/soon.mjs`](../demo/soon.mjs)), and every piece that those visits had to wait for lies ready in files of its own, for the page to fetch first. A link that `ferry push` makes has only what its own trial copy touched. So expect your own to open somewhat more slowly than the times above, above all on a bad line; the table further down shows links without that practice.

Known and not explained: in one of more than a hundred visits in the iPhone simulator, on a computer that was overloaded, the shop's own program died inside the machine. We could not make it happen again. Loading the page anew starts the machine as it was taken.

**How long until a shell is open in the tab.** The tab's own code, run in Node on the server, with the waits of three kinds of line put in ([`tab/test/in-node.mjs`](../tab/test/in-node.mjs) with `DELAY` and `RATE`, no public run):

| Machine, and all of it pressed | 40 Mbit/s, 50 ms away | 8 Mbit/s, 150 ms | 2.4 Mbit/s, 300 ms | Fetched until then |
|---|---|---|---|---|
| Alpine, 82 MB | 1.6 s | 4.0 s | 16 s | 3 to 4 MB in 1 to 3 requests |
| Node 24 on Debian, 520 MB | 3.4 s | 10 s | 30 s | 7 to 8 MB in 13 to 18 |
| Postgres 17 on Debian, 276 MB | 3.0 s | 10 s | 30 s | 8 MB in 3 |

Without learning at the push, the same three fetched 27, 36 and 44 MB in 94, 131 and 149 requests, one after another. In a Chromium beside the server the shell stood after 1 to 2 s. What is learned differs a little from push to push, and so do these numbers.

**What the pushed machine notices** ([`proof/pause.sh`](../proof/pause.sh)). The demo's shop was asked for its state all the while, one question right after the other, some 3,000 a second. In 18 pushes on three computers its longest wait was 104 ms, and 35 to 71 ms in the other 17. Left alone, the same shop once took 19 to 61 ms. One of the 18 pushes took 42 s and not 6 to 9 ([run](https://github.com/iftikar0016/ferry/actions/runs/51957714014)).

**The slow push, found and fixed** in 0.3.7. A copy that is tried out is told that its old connections are gone, and then gets a new one from Ferry. When it read the first only after the second, it dropped the new connection as well, without a word, and the push waited for it until its limit of 40 s. It takes a machine that is copied at a bad moment: 1 of 224 more pushes was slow, one of the 160 while the shop was being asked ([run](https://github.com/iftikar0016/ferry/actions/runs/51966768560)). A browser tab could hang the same way at its shell. Now the new connection waits until the machine has read that the old ones are gone. With that, none of another 224 pushes was slow ([run](https://github.com/iftikar0016/ferry/actions/runs/51970023401)). The machine of the slow push, tried 720 times each way on four of GitHub's computers, hung once before and never after ([run](https://github.com/iftikar0016/ferry/actions/runs/51971331907)); in a tab with its clock 22 to 40 times too fast, as on a very slow computer, 19 of 30 times before and never in 30 after ([`tab/test/in-node.mjs`](../tab/test/in-node.mjs) with `PACE`, no public run). The machine of the public demo opened 30 of 30 times that way with the old page, too.

<a id="moving-measured"></a>**Moving a machine** ([`proof/move`](../proof/move)). All of this is from [one run](https://github.com/iftikar0016/ferry/actions/runs/52050533201) of the released code, by the workflow [`move.yml`](../.github/workflows/move.yml), which fails for every connection, write or byte that is not as it has to be. Each part had two of GitHub's computers with a virtax cluster of their own and nothing shared, joined over the open internet by a path they found through GitHub's network. Where two found none, two others tried. That happened once in this run. Clients outside the old cluster held 24 connections: 20 conversations, three large downloads and one that the machine had opened itself. Every answer carries a hash of all before it, so a lost or doubled byte would show.

| The machine | Servers | Moves | Held still, the middle one | The worst | Longest wait of any client | Connections broken |
|---|---|---|---|---|---|---|
| Only talks to its clients | AMD to AMD, 1 ms apart | 8 | 0.16 s | 0.20 s | 0.23 s | 0 of 192 |
| Postgres at full work as well, 8 more clients write | Intel to AMD, 39 ms apart | 5 | 0.41 s | 0.43 s | 0.51 s | 0 of 160 |
| The same | AMD to AMD, 38 ms apart | 5 | 0.67 s | 1.64 s | 1.60 s | 0 of 160 |

- **With virtax 0.1.23.** The run's log does not name the version. It asked for the latest one, which had been 0.1.23 for 36 minutes when the run began, with none newer since. The test says it from now on.
- **The slow one:** in the move that took 1.64 s all changes were across after 0.44 s. The rest went by in the handover, and that run did not record which part of it was slow. Since then every step is timed. In [32 moves](https://github.com/iftikar0016/ferry/actions/runs/52068194714) of that Postgres the steps on the new server took about 0.1 s together, but for three of them: the two times it writes down for good whose the machine is took up to 0.30 s, and virtax's last step up to 0.27 s. Its disk was still busy with the machine that had just come. Now the new server finishes writing while the machine still runs at its old place. In [32 more moves](https://github.com/iftikar0016/ferry/actions/runs/52070285287) none of the three took more than 0.02 s, and the longest hold was 0.55 s in place of 0.64. The middle one stayed at 0.38 s. That the 1.64 s had this very cause is likely, but not shown.
- **No confirmed write was lost:** those 8 clients noted each row only once Postgres had confirmed it. After those 10 moves all 243,110 were there, each once. Inside, Postgres's own checker found every table and index whole each time.
- **From AMD to Intel** eleven moves went well in [an earlier run](https://github.com/iftikar0016/ferry/actions/runs/52014404537), three of them compared byte for byte. GitHub decides which computers one gets, and this run got none in that order.
- **Without the forwarding every connection breaks:** when it was ended right after the move, 48 of 48 did.
- **Byte for byte:** in three more moves of that Postgres both servers compared the whole memory and the whole disk while the machine was held still, the old disk read by virtax's own capture. They were the same. The comparison held those moves still for 19 s, and no connection broke either.
- **Killed and cut on purpose** ([`proof/move/trials.sh`](../proof/move/trials.sh)): Ferry was killed, and in another move its line cut for 8 seconds, at each of 19 steps, on both sides, with Postgres in the machine and four clients writing. Each time exactly one machine went on: at the old place before it was given away, at the new one after. Six more moves: one without any trouble, one taken back at the old server and one taken over at the new one while the other said nothing, and one each with an old server that lost everything of Ferry's as in a restart, that lost the line alone, and on which somebody resumed the old machine after it had moved. All 44 were right, no connection broke, and of 886,145 confirmed writes none was lost. The clients waited at most 0.6 s when Ferry was killed, and 15 s when the line was cut.

**What failed on the way there.** [An earlier run](https://github.com/iftikar0016/ferry/actions/runs/52022725800) had 5 wrong results in 88 trials:

- Four were a fault of Ferry's: after the old server was restarted, or lost the line, the old connections stayed dead. The queue that holds packets back while a machine is held still begins closed, and after a restart nobody opened it. It now begins open.
- One began too early: its clients got "connection refused" before the move had started, though the test had seen Postgres ready inside the machine. We could not find out why. The same beginning, repeated [445 times](https://github.com/iftikar0016/ferry/actions/runs/52054704866), was never refused, and 200 of 200 [newly routed ports](https://github.com/iftikar0016/ferry/actions/runs/52053289949) answered at once. The test now begins only when Postgres has answered a query from outside, and says so when it had to wait. In the run above it never had to.
- Before that run a review of the code, not a test, had found that an invitation used a second time could have removed a machine that had already moved. It cannot any more, and a program test stands guard.

<a id="visit-measured"></a>**A visit to a browser tab** ([`proof/visit`](../proof/visit)). Real Chrome on GitHub's computers, each with a virtax 0.1.23 cluster of its own. Inside the machine Postgres 17 is at work for a client of its own, and four clients outside write to it as fast as they can, each over one connection. The test fails when a connection breaks, a confirmed write is missing, the machine has started anew, a clock in it is off by a quarter of a second, or Postgres's own checker finds a table broken. The numbers are from [one whole run](https://github.com/iftikar0016/ferry/actions/runs/52095327020) of the final code and [80 more visits](https://github.com/iftikar0016/ferry/actions/runs/52097638125) with the same build: 139 home to the old cluster, 116 of them on AMD and 23 on Intel.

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
- **Killed and cut on purpose** ([`proof/visit/trials.sh`](../proof/visit/trials.sh)): Ferry was killed, Chrome was killed, and the line between them was cut, at each of 14 steps. Nine more: one without trouble; somebody lets the old machine go on, also with Ferry killed right after; Chrome stands still for three seconds; strangers come to the line without the key; and the machine switches itself off or starts anew in the tab, each also with Ferry killed over it. Another 14 on the way to another cluster. All 65 were right: each time exactly one machine went on, no connection broke, and none of 1,217,130 confirmed writes was lost. The longest wait was 29 s, where the new cluster said nothing and somebody took the machine back.
- **Five rules broken on purpose** ([`proof/visit/broken`](../proof/visit/broken)), and each was noticed: packets are not passed on; one changed page in twenty is left out; answers go out before the changes are safe; answers go out while virtax has forgotten the connections; the machine's time stands still.
- **Machines that were never made ready** go on in a tab as they are: 12 of 12 made on Intel and AMD opened in Chrome ([run](https://github.com/iftikar0016/ferry/actions/runs/52063283768)), and all 138 commands said the same as on the server ([run](https://github.com/iftikar0016/ferry/actions/runs/52069213264)).

**What failed on the way there:**

- **1 in 10 visits cost somebody a connection.** In [the first whole run](https://github.com/iftikar0016/ferry/actions/runs/52075472978), 5 of 53 visits and one trial broke 8 connections, all when the tab still ran while its server got ready for it. For about 0.2 s virtax has forgotten the connections then, and an answer leaves under an address that nobody outside knows. Whoever gets it says that there is no such connection, and the machine drops it. Now the answers wait for that moment. With that moment stretched to one second, 4 of 4 connections broke without the change and 0 of 8 with it ([run](https://github.com/iftikar0016/ferry/actions/runs/52078565137)). Since then none has broken in 366 visits.
- **On a slow line the machine never got into the tab.** Every small change went in a message of its own, and waited for the line and back. Now many go together, and only what differs. On fast lines the hold on the way in went from about 0.09 to 0.05 s with that.
- **The clock was off by half a second once:** the time the machine was held still was counted from when virtax was asked to hold it, and virtax had taken half a second for that.
- **The test for the clock did not notice a clock that stood still.** Linux goes on from the time in its memory, and hides what the processor has not counted. The test now reads the processor's own count.
- A review of the code found faults that no test had shown. Ferry could forget, for one, that a machine had switched itself off in the tab, when it was killed in that moment. They are fixed, and there are trials for that now.
- **On a far line a visit sometimes did not begin** ([run](https://github.com/iftikar0016/ferry/actions/runs/52107691108), [another](https://github.com/iftikar0016/ferry/actions/runs/52116155705)). The machine ran on at home, and nobody noticed. The copy took over three minutes there, and more than 2 GB were written meanwhile. While Ferry laid those, for about ten seconds, it did not read on in the disk's log. virtax removes a part of that log as soon as everything in it has been written over. Now Ferry holds each part open until it is read. `ferry move` could give up the same way since 0.4.0, and say "try again". Our first explanation was another one: a write that had only just come, taken for one that was missing before it. That fault was real too, and is gone, but it was not the cause here.
- One kill trial took longer than the test waited. virtax lets about 6 s pass before it starts a machine whose monitor was killed.

**Not tested:** other browsers than Chrome, a real home line, more than one visit at a time on one server.

<a id="programs-measured"></a>**Programs nobody changed** ([`proof/programs`](../proof/programs)). nginx 1.29.8 and Redis 8.12.2 from their own images and OpenSSH 10.0 as Debian ships it, each with the settings it comes with. Clients were at work on them from outside before, during and after, and everything was checked: every page and hash, every number in its order, every line of a session.

| Program | What its clients did | Visits | Moves to another cluster | Clients that broke |
|---|---|---|---|---|
| nginx | 4 connections ask for pages without a pause, 2 slow downloads of 64 MiB, a new connection five times a second | 8 | 4 | 0 of 72 |
| Redis | 4 connections count, 2 subscribers hear every number that is published, one waits in a queue, a new connection five times a second | 8 | 4 | 0 of 96 |
| OpenSSH | 2 sessions in which a program counts aloud, 2 that send back what they are told, an upload of 48 MiB with `scp` | 8 | 4 | 0 of 60 |

On a visit the machine was held still for 0.03 to 0.05 s on the way in and for 0.08 to 0.14 s on the way home, up to 0.72 s when the tab was closed. In a move it was 0.21 to 0.34 s. A client that wanted to connect in just that moment waited one second, as its first packet has to be sent again. The runs: [visits, and moves of nginx and Redis](https://github.com/iftikar0016/ferry/actions/runs/52110306683) (red because of the test of an hour of moves, which began wrongly), and [moves of OpenSSH](https://github.com/iftikar0016/ferry/actions/runs/52116524270).

<a id="hours-measured"></a>**One hour of going back and forth.** Postgres was in the machine, and about seven clients at a time came from outside. Each stayed for 3 to 45 seconds, wrote one row after the other over its one connection, and went.

| | Times in one hour | Clients that came and went | Broke | Rows confirmed to them | Lost | Longest wait |
|---|---|---|---|---|---|---|
| [`ferry move`](../proof/move/hour.sh) between two clusters over the internet ([run](https://github.com/iftikar0016/ferry/actions/runs/52116524270)) | 22 | 1,147 | 0 | 890,470 | 0 | 0.75 s |
| [`ferry visit`](../proof/visit/hour.sh), 70 to 93 s in the tab each time ([run](https://github.com/iftikar0016/ferry/actions/runs/52110306683)) | 22 | 1,031 | 0 | 463,007 | 0 | 9.2 s |

- Four more clients stayed connected through all 22 visits, and 1,118,164 of their rows were confirmed and there. Their longest wait was 9.1 s. In earlier runs such waits in a tab came from Postgres making a new file for its log ([see](#visit-measured)); here it was not looked into.
- The machine that moved had been running for one hour without a restart at the end, and Postgres's own checker found every table whole both times.
- **A move back needs the old forwarding to end first.** The paused rest of the machine holds its address at the old place. So new clients went to where the machine was, those that were there finished through the old server, and then `ferry moves --end` made room. A client that never goes would have kept the machine from moving back.

<a id="power-measured"></a>**When the server loses its power during a visit** ([`proof/power`](../proof/power)). A virtual server with a virtax cluster in it stood in for a real one. A cut ends it and its disk in the same moment, and whatever was not flushed is gone. Four clients outside wrote to the machine's Postgres and noted each row that was confirmed. The cut came at a random moment. Then the server was started again, nobody helped, and every noted row had to be there.

| When the power went | Cuts | Rows confirmed from the tab | Of these lost | Postgres answers again, after the server |
|---|---|---|---|---|
| While the machine was in the tab | 13 | 7,985 | 0 | 32 to 50 s |
| 0.2 to 0.3 s after it left | 4 | 38 | 0 | 38 to 51 s |
| On its way home | 2 | 546 | 0 | 15 to 27 s |
| Right after it was home | 2 | 884 | 0 | 32 to 34 s |

- All 21 are from [one run](https://github.com/iftikar0016/ferry/actions/runs/52125895844). It is red because of another test in it, of clusters with two workers.
- **That is more than virtax keeps by itself.** Without a visit 12 cuts took 0 to 167 of the last confirmed rows, in 8 of them at least one. virtax [documents](https://docs.virtax.dev/internals/storage) this: it takes a flush for done once its storage server has the write, and a power loss can take what is not on the disk yet. A second Postgres on the same server and the same disk, but without virtax, lost none of 50,099 rows in these cuts. So the test's disk keeps what was flushed.
- So the same goes for a machine before its visit and once it is home again: in one of the cuts on the way home 3 rows were lost that had been confirmed after it was home.
- **Broken on purpose:** with the server's log only in its memory, 104 to 854 confirmed rows were gone after each cut ([run](https://github.com/iftikar0016/ferry/actions/runs/52123625334)).
- Until Ferry 0.5.0 the machine started from its disk as it was when it left, and everything written during the visit was lost.
- **Not tested:** a real server with a real power cut, and a disk that says something is flushed when it is not. Only Intel's processors could be used here: three layers of virtualization were too slow on AMD's.

<a id="workers-measured"></a>**Clusters with more than one worker: tried, and refused.** On the way home virtax stops the machine and starts it into Ferry's hands. A stopped machine has no worker. With its own worker full, virtax started it on the other one ([run](https://github.com/iftikar0016/ferry/actions/runs/52112848351)), where nothing of the visit is.

- **A way around it, which we did not keep.** When a machine's monitor ends while virtax wants the machine to run, virtax starts it again on the same worker. So Ferry ended the monitor itself. With clients at work, 22 of 22 visits then came home to their worker on three test clusters, and in 5 of them others had taken its room meanwhile ([run](https://github.com/iftikar0016/ferry/actions/runs/52130423515)).
- **In the same run 14 of 14 failed on two other clusters:** the machine did not answer, and had to start anew. Both had the same model of processor, on which programs in the machine crashed before any visit as well. We think that is the cause, and have not proven it. In [the run before](https://github.com/iftikar0016/ferry/actions/runs/52126530777), with nine more machines starting on the same worker, most visits cost a client its connection.
- **Why `ferry visit` refuses:** virtax documents nothing of this, so a new version may change it. And if Ferry itself is killed in the half second in which it holds the empty machine, virtax forgets the worker all the same. The refusal has [a test](../proof/workers/refuses.sh).

**Pushing again.** A test machine whose first push sent 88 MB in 5.6 s sent 5 to 5.5 MB in about 4 s each time after: 1 to 1.5 MB that had changed, and a new start for the page. Postgres under full load sent 595 MB in 27 s the first time, and 43 MB in 7.5 s the third ([`proof/postgres.sh`](../proof/postgres.sh) on our server, no public run). The machine runs on all the while.

## Its safety rules, broken on purpose

A test that never fails proves little. So we broke 23 rules that keep a machine or its secrets safe, one at a time, and looked whether a test notices ([`proof/rules.sh`](../proof/rules.sh), [`rules.yml`](../.github/workflows/rules.yml)). Of the first 19 that the programs' own tests can see, only 6 were noticed, and 13 were not ([red run](https://github.com/iftikar0016/ferry/actions/runs/51981559327)). Those 13 have a test now. The cluster test, [`proof/early.sh`](../proof/early.sh), overlooked three of the five that it was meant to see: each time a second safeguard had caught the machine, so nothing was harmed and nothing was said. It looks closer now. Every one of the 23 breaks is noticed ([run](https://github.com/iftikar0016/ferry/actions/runs/51995227316)). The rule about what a machine may send was not only untested but missing: until 0.3.6 a machine that was allowed to reach nothing outside could reach everything once it had landed. That is mended in 0.3.7.

| The rule | How it was broken | Noticed by |
|---|---|---|
| [Nothing is captured, hibernated, paused or moved before all of it has arrived.](../proof/rules/held-until-whole.patch) | the refusal is gone | both, new |
| [A machine that is not filled yet has no state to give.](../proof/rules/no-state-before-filled.patch) | it gives an empty one | program tests, new |
| [A page of memory that has not arrived is waited for, never given out.](../proof/rules/missing-is-not-zeros.patch) | it is answered at once with what lies there | both, new |
| [When the rest never comes, whoever waits gets an error and not zeros.](../proof/rules/lost-is-an-error.patch) | they are told all is well | program tests, new |
| [Memory counts as whole only when no page is missing.](../proof/rules/whole-means-whole.patch) | it always does | program tests, new |
| [What a machine changes while the rest of it arrives is kept.](../proof/rules/changes-are-kept.patch) | it is forgotten | cluster test |
| [When virtax was asked to stop or hibernate a machine that still arrives, the landing is given up.](../proof/rules/asked-meanwhile.patch) | it goes on | cluster test |
| [When Ferry is killed, the machine whose memory it was bringing ends with it.](../proof/rules/killed-ends-it.patch) | it is left running | cluster test |
| [A machine that is not Ferry's goes to virtax's own monitor.](../proof/rules/others-pass.patch) | Ferry takes any machine | program tests, new |
| [A machine is refused where the processor lacks something it was shown.](../proof/rules/feature-missing.patch) | what is missing is not said | program tests |
| [Between Intel and AMD only a machine made ready may go.](../proof/rules/other-maker.patch) | any may | program tests |
| [A register the server does not know is left out only when it says nothing.](../proof/rules/register-that-says-something.patch) | it is left out whatever it holds | program tests, new |
| [From a saved state nothing is left out but those registers.](../proof/rules/only-empty-registers.patch) | registers are left out by number alone | program tests |
| [A piece is laid only when it is the very one the bill names.](../proof/rules/piece-is-the-one-named.patch) | any piece of the same key is | program tests |
| [A piece never unpresses to more than it may hold.](../proof/rules/nothing-longer.patch) | it may be any size | program tests, new |
| [A file that is shorter than the bill says is refused.](../proof/rules/short-pack.patch) | it is taken as it is | program tests |
| [A link leads to the push before until the new one is there whole.](../proof/rules/bill-in-one-step.patch) | the bill is written over in place | program tests, new |
| [A push of which one file was not kept makes no link.](../proof/rules/no-bill-for-half.patch) | it goes on as if all were kept | program tests, new |
| [Nothing is read or written beyond the end of a disk.](../proof/rules/within-the-disk.patch) | the end is not looked at | program tests, new |
| [`ferry serve` gives out nothing that lies outside its folder.](../proof/rules/within-the-folder.patch) | links lead out of it | program tests |
| [What a machine may send to the outside is the same after a landing.](../proof/rules/may-send-as-before.patch) | it may send everything | program tests, new |
| [Without somebody to say yes, or `--yes`, no link is made.](../proof/rules/asks-first.patch) | it is made all the same | program tests, new |
| [The keys of the links are readable by root alone.](../proof/rules/keys-for-root-alone.patch) | everybody can read them | program tests, new |
