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

**Moving without a restart** ([`proof/move/asis.sh`](proof/move/asis.sh)), virtax 0.1.25, two of GitHub's computers with a cluster each and the open internet between them. In each machine Postgres was at full work, beside a program that uses every feature its processor was shown to have, again and again, and compares what comes out ([`uses.c`](proof/move/uses.c)). Outside were 24 connections and 8 clients that wrote. What has to happen does not come from Ferry: the test compares the two computers itself, and fails when Ferry decides otherwise. Which computers one gets is luck.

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
- **Not one run of the final code:** the tests ran while small things were still changed. The complete test comes after merging.
