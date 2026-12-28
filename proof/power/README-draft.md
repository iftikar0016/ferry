# Draft for the README: why new machines crashed in the virtual test servers

Not part of the README yet. Each section says what it replaces. Numbers in {braces} are still being measured.

## In "When the server loses its power during a visit", instead of the point "Not explained"

- **New machines that crashed: it was the test's servers, not Ferry and not virtax.** In our virtual servers, three layers of virtualization deep, a machine that had only just been made sometimes stopped answering on its first visit. The cause is the memory these servers had. GitHub's own kernel moves the memory of the programs on it now and then. On GitHub's computers at Microsoft, whose own virtualization is one layer below, some processors then go on using the old place: a program reads what stood there before. [Now the servers get memory that is set aside](proof/power/server.sh) before they start, and that no kernel moves.

  The entry [transplant](https://github.com/foggysteam/virtax-entry/blob/HEAD/LIMITS.md) found this first: its author saw the same crashes with plain virtax machines, disturbed the memory of their servers on purpose, and set it aside. We did the same with a program that keeps checking its memory ([`proof/power/disturbed.sh`](proof/power/disturbed.sh)). Two servers stood side by side on one computer, each with two plain virtax machines and no Ferry, and both were disturbed in the same way:

  | GitHub's computers | Servers with ordinary memory that broke | With memory set aside |
  |---|---|---|
  | At Microsoft (Xeon 8573C, 6973P-C{, 8370C}) | {5 of 5}, {3} of them before we disturbed anything | {0 of 5} |
  | At Amazon (Xeon 6975P-C) | {0 of 1} | {0 of 1} |

  - **What was wrong:** whole pages of 4 KB held an older state of themselves. A program straight in the Ubuntu server, not in a machine, came upon that as well ([run](https://github.com/iftikar0016/ferry/actions/runs/52340433421)).
  - **One crash in the act:** in a first visit Postgres crashed in the same second in which GitHub's kernel moved 6,645 pieces of that server's memory, more than in any other second of that visit ([run](https://github.com/iftikar0016/ferry/actions/runs/52338918084)).
  - **The first visits again,** on the same computers with both kinds of memory: {2 of 33} new machines went silent with ordinary memory, and {0 of 33} with memory set aside.
  - **It fits what we had seen before:** of all new machines in these tests, 20 of 293 went silent at Microsoft and 0 of 352 at Amazon.
  - **Not proven:** which program is at fault, Linux or Microsoft's. We only know that memory that stays in place does not break. And of the older crashes we can say that they fit, not that each was this.

## At "One damaged database, not explained"

Add at the end: It was on a Xeon Platinum 8573C with ordinary memory, so it can be the same fault as that of the new machines (below). We cannot show it any more.

## At "In the same run 14 of 14 failed on two other clusters"

Instead of "We think that is the cause, and have not proven it.": Today we think that it was the memory of these virtual servers ([above](#power-measured)), and have not tried it again.

## At "No program crashed there" (the test at Google)

Instead of "So what is not explained in virtual servers on GitHub's computers did not show on these.": The [crashes in the virtual servers on GitHub's computers](#power-measured) did not show there.
