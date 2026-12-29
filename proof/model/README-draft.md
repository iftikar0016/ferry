# Draft: the model of whose a machine is

For the session that keeps the README and its pages. Nothing here is in them yet.

## For MEASURED.md, after "Its safety rules, broken on purpose"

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
- **What it found in Ferry 0.6.0.** Eight weak spots that no trial had come upon. All but the one with Ctrl-C need a power cut, a kill or somebody's command in one short moment. We tried four of them on real servers and saw three. Those three are mended in 0.6.1:

| When | What happened in 0.6.0 | With 0.6.1 |
|---|---|---|
| The server loses its power right after a machine left for its tab, before the tab's first round | The machine stayed held still, though Ferry said that it starts, 2 of 2 times ([run](https://github.com/iftikar0016/ferry/actions/runs/52464541920)). Nothing was lost, but somebody had to say `vx machine resume` | 20 power cuts at that moment, and it went on by itself after each ([16](https://github.com/iftikar0016/ferry/actions/runs/52480447918), [4](https://github.com/iftikar0016/ferry/actions/runs/52485166894)) |
| A machine that has just come moves on to a third server before Ferry has noted that it runs, and Ferry is killed | The copy it left woke up again, 1 of 1 ([same run](https://github.com/iftikar0016/ferry/actions/runs/52464541920)). It was muted, but after a power cut there the world could hear two. That power cut was not tried | `ferry move` waits up to 30 s for that note, and then refuses. Tried once: refused, and let go on when it was asked again after the note ([run](https://github.com/iftikar0016/ferry/actions/runs/52480447918)) |
| `ferry move` or `ferry visit` is killed before its service is there, or `ferry visit` is ended with Ctrl-C | The machine ran on, but could move or visit no more until a file was removed ([killed](https://github.com/iftikar0016/ferry/actions/runs/52464541920), [Ctrl-C](https://github.com/iftikar0016/ferry/actions/runs/52485063706)) | Ctrl-C at 18 moments for each command left nothing. A kill at 18 moments each left something 13 and 12 times, and `ferry moves --end` or `ferry visits --home` took it away each time ([run](https://github.com/iftikar0016/ferry/actions/runs/52485166894)) |

The other five are in 0.6.1 too:

| When | What the model says happens | On real servers |
|---|---|---|
| The server loses its power in the moment in which virtax starts the machine for its way home | When the server is back, virtax starts the machine as it was before the visit, until Ferry stops it | not seen in 14 cuts: Ferry was faster each time |
| Ferry is killed between two notes, when a machine goes from its tab to another cluster | The machine runs on, but can move or visit no more until a file is removed | not tried |
| Ferry is killed right after a machine switched itself off in the tab | It is let go on at home as if it had not | not tried |
| Somebody wakes the old copy in the moment in which Ferry brings the machine home | What the old copy writes stays on the disk | not tried |
| The new server loses its power seconds after a machine came | What was written last may be missing. virtax itself promises no more ([above](#power-measured)) | not tried |

With one small change for each of the eight the model finds nothing any more.

- **The [run](https://github.com/iftikar0016/ferry/actions/runs/52464541920) with 0.6.0 is red** for two reasons. Its comparison used a model that called three steps by wrong names and lacked a moment at the end of a move; the recordings were compared again with the corrected one. And in one of the 51 visits a client waited 27.8 s, where the test allows 25: Ferry had been killed after somebody woke the old copy, and compared the whole disk on a slow computer. In none of the 106 did a connection break, and of 1,974,641 confirmed writes none was lost.
- **What this does not prove.** A model is not the program. It leaves out how the bytes are copied, how long things take, the packet programs in the kernel, disks that fail, several machines at once, and `--give-up`. It takes virtax for what its source of 0.1.25 says, and takes it that virtax carries out what a killed Ferry had asked for before Ferry, started again, asks for the next thing. For the front only the ends of older trials were compared, as nobody had kept what its servers said. And if somebody says that a server is lost for good and it is not, there can be two: only a person can know that.

## For INSIDE.md, at the end of "Moving a machine"

**Who may let it go on.** The machine is the old server's until that server has written down for good that it is gone. Only then does it tell the new one, which writes down that it was told before anything runs. We checked this order with a small model that goes through every state that kills, power cuts and lost words can lead to ([`proof/model`](proof/model), [what it found](MEASURED.md#model-measured)).

## One line for the README, if there is room

More than 19 million states of a model of whose the machine is, 30 rules broken on purpose, and 106 recorded kill trials compared with it, step by step ([measured](MEASURED.md#model-measured)).
