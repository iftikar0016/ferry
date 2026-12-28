# Draft for the README: why new machines crashed in the virtual test servers

Not part of the README yet. Each section says what it replaces.

## In "When the server loses its power during a visit", instead of the point "Not explained"

- **New machines that crashed: it was our test servers' memory, not Ferry and not virtax.** In these virtual servers, three layers of virtualization deep, a machine that had only just been made sometimes stopped answering, mostly on its first visit: 23 of 319 on GitHub's computers at Microsoft, and none of 365 on those at Amazon. GitHub's own kernel now and then moves the memory of the programs on it, and so that of our servers. At Microsoft, whose virtualization is the layer below, programs in the servers then read what stood in a page before. So [the servers now get memory that is set aside](proof/power/server.sh) before they start and that no kernel moves.

  The author of [transplant](https://github.com/foggysteam/virtax-entry/blob/HEAD/LIMITS.md), another entry, found this first: they saw such crashes with plain virtax machines, disturbed the memory of their servers on purpose, and set it aside. We did the same, with a program that keeps checking all of its memory ([`disturbed.sh`](proof/power/disturbed.sh), [`memory.c`](proof/power/memory.c)). Two servers stood side by side on one computer and were disturbed in the same way at the same time. Each had two plain virtax machines, and no Ferry:

  | GitHub's computers | Broken with ordinary memory | Broken with memory set aside |
  |---|---|---|
  | At Microsoft: Xeon 8573C, 6973P-C, 8370C | 10 of 10, 4 of them before we disturbed anything | 0 of 10 |
  | At Amazon: Xeon 6975P-C | 0 of 3 | 0 of 3 |

  These are from [the final run](https://github.com/iftikar0016/ferry/actions/runs/52384910907) and four before it ([1](https://github.com/iftikar0016/ferry/actions/runs/52337695204), [2](https://github.com/iftikar0016/ferry/actions/runs/52340433421), [3](https://github.com/iftikar0016/ferry/actions/runs/52350300980), [4](https://github.com/iftikar0016/ferry/actions/runs/52371452513)). One of the ten is called unbroken in its log: the first version of the test overlooked that a machine could not find its `sh` any more.

  - **What was wrong:** whole pages of 4 KB held an older state of themselves, or were empty. A program that ran in the Ubuntu server and not in a machine came upon that as well ([run](https://github.com/iftikar0016/ferry/actions/runs/52340433421)).
  - **First visits under the same disturbance** ([`pairs.sh`](proof/power/pairs.sh)): at Microsoft 41 of 41 new machines went on with memory set aside, and not one with ordinary memory, on nine computers. At Amazon 11 of 11 went on with either ([the final run](https://github.com/iftikar0016/ferry/actions/runs/52384910907); [two](https://github.com/iftikar0016/ferry/actions/runs/52363342371) [before it](https://github.com/iftikar0016/ferry/actions/runs/52371452513) are red, because jobs waited for broken servers until their time was up).
  - **One crash in the act, undisturbed:** in a first visit Postgres crashed in the same second in which GitHub's kernel moved 6,645 pieces of that server's memory, more than in any other second of that visit ([run](https://github.com/iftikar0016/ferry/actions/runs/52338918084)).
  - **First visits that nobody disturbed** say little by themselves: 2 of 73 went silent with ordinary memory, and 0 of 73 with memory set aside.
  - **Not proven:** which program is at fault, Linux or Microsoft's. We only know that memory that stays in its place does not break. And the older crashes fit this, but we cannot show for each of them that it was this.

## At "One damaged database, not explained"

Add at the end: It was on a Xeon Platinum 8573C and with ordinary memory, so it may have been the memory of the test's server (see below). We cannot show it any more.

## At "In the same run 14 of 14 failed on two other clusters"

Instead of "We think that is the cause, and have not proven it.": Today we think that it was the memory of these virtual servers ([above](#power-measured)). We have not tried it again.

## At "No program crashed there" (the test at Google)

Instead of the second sentence: The [crashes in our virtual servers on GitHub's computers](#power-measured) did not show there.

## Numbers that stay as they are

What was measured in virtual servers until 0.6.0 was measured with ordinary memory. With memory set aside we have tried: three power cuts during a visit, `workers/refuses.sh` twice and the whole rehearsal `cloud/rehearse.sh` three times, all right.
