# Draft for the README: moving without a restart

Not part of the README yet. Each section says where it belongs.

## In "Moving a machine to another cluster", in place of "The machine has to be made ready first"

**Between servers with similar processors the machine moves as it is.** Before anything is copied, Ferry holds it still for a moment (0.02 to 0.04 s in our tests), reads what its processor was shown to have, and asks the new server. That one compares every feature, and gives the machine's state to a processor of its own that never runs. Then `ferry move` says one of three things:

- `shop can move as it is, to AMD EPYC 9V45: all that its processor was shown to have is there`, and the move goes on.
- It lacks something there. Ferry names it, says that nothing was copied, and that `ferry ready shop` helps, which restarts it once. The machine runs on where it is. The new server still waits, so the same `ferry move` can be said again after that.
- It lacks something that `ferry ready` would not help with either. Then it can go to another server only.

`ferry ready` stays the way for a move between Intel and AMD, or to a server with an older processor.

## In "What it needs, and what it cannot do"

- **What counts is what the machine was shown when it was last started,** and that is all its server's processor can do. So it goes to the same model, or to one that has more, in the same maker's line. Clouds hide different things on the same model, so only the check knows.
- **What Ferry does not know, it refuses.** A leaf of the processor's description that this Ferry has no rule for has to be the same on both servers.
- **The machine's kernel keeps the guards it chose.** Linux looks once, when it starts, which faults of its processor it has to guard against, such as Meltdown. After a move to another model it goes on with the old choice, and may lack a guard that the new processor needs, until it is started anew. Ferry says so when the models differ. The same is true after `ferry ready`, and was before.
- Both servers need the same version of Ferry.

## In "Its safety rules, broken on purpose"

Five more rows (with the front's there are more, see `proof/front/README-draft.md`):

| The rule | How it was broken | Noticed by |
|---|---|---|
| [Nothing of a machine is copied before the new server has said that it can go on there.](proof/rules/asked-before-copied.patch) | it is copied whatever the new server says | program tests, new |
| [Asking whether a machine could go on there begins nothing.](proof/rules/who-asks-begins-nothing.patch) | the invitation is used up by it | program tests, new |
| [What KVM itself does for a machine has to be done for it on the new server as well.](proof/rules/what-kvm-does.patch) | it is not compared | program tests, new |
| [What Ferry does not know of a processor has to be the same on the new server.](proof/rules/unknown-is-the-same.patch) | it is passed over | program tests, new |
| [A machine goes only where its vector registers are saved in the same places.](proof/rules/vector-registers-lie-the-same.patch) | that is not looked at | program tests, new |

## In "What was measured"

**Moving without a restart** ([`proof/move/asis.sh`](proof/move/asis.sh)), virtax 0.1.25. In each machine Postgres was at full work, beside a program that uses every feature its processor was shown to have, again and again, and compares what comes out ([`uses.c`](proof/move/uses.c)). Outside were 24 connections and 8 clients that wrote. What has to happen does not come from Ferry: the test compares the two computers itself. NOT FINISHED, so far:

| Servers | What happened | Held still | Connections broken | Confirmed writes lost |
|---|---|---|---|---|
| AMD EPYC 9V74 to EPYC 9V45 | moved as it is, all 38 kinds of features still right after it | 0.41 s | 0 of 32 | 0 of 26,648 |
| Intel Xeon 8370C to AMD EPYC 9V45 | refused after 1.2 s, ran on; moved after `ferry ready` | 0.03 s, then 0.32 s | 0 of 32, twice | 0 of 44,795, then 0 of 24,037 |
| AMD EPYC 9V45 to Intel Xeon 8573C | refused after 1.2 s, ran on; moved after `ferry ready` | 0.03 s, then 0.57 s | 0 of 32, twice | 0 of 54,866, then 0 of 33,062 |

- **Killed and cut on purpose,** with two steps more than before (the look at the machine, and the new server's answer): 24 of 48 trials have run, all 24 were right.
- Runs: [1](https://github.com/iftikar0016/ferry/actions/runs/52272501323), [2](https://github.com/iftikar0016/ferry/actions/runs/52275091222), [3](https://github.com/iftikar0016/ferry/actions/runs/52277165475), [4](https://github.com/iftikar0016/ferry/actions/runs/52284878043). Some pairs of computers found no path to each other, and nothing was tested on them.
