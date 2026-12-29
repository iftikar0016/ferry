# Draft: the model of whose a machine is

For the session that keeps the README and its pages. Nothing here is in them yet.

## For MEASURED.md, after "Its safety rules, broken on purpose"

<a id="model-measured"></a>
## Every state of a small model

Kill trials try one thing at a time. So we also wrote down as a small model who may let a machine go on ([`proof/model`](proof/model)): the old server, the new one, a front and a browser tab, with the steps that Ferry's code has. A program then goes through every state that this model can reach. Words between the servers get lost, come late or come twice. Each program can be killed, and in the worlds with power cuts each server can lose its power, at any moment and as often as it likes. In every state two rules have to hold: the world never hears two of a machine, and a machine never goes on without a write that was confirmed. The walk also looks for states in which the machine goes on nowhere, or in which something is left for ever.

| What can happen | States | Both rules hold |
|---|---|---|
| One move, with kills and power cuts; its invitation is used twice | 3,607 | yes |
| One move, while somebody wakes the old copy at any moment | 3,658 | yes |
| One move, and one server is lost for good | 2,937 | yes |
| One or two moves behind a front | 4,029,244 | yes |
| Two moves of one machine, with kills and power cuts | 639,578 | but for one weak spot, the second below |
| A visit to a tab, and from there to another cluster, with kills and power cuts | 152,929 | but for one weak spot, the third below |
| A visit and two moves, asked for at any moment, with kills | 14,916,152 | yes |
| Four small worlds for rare pairs of events, such as a woken old copy and a power cut | 5,874 | but for three weak spots |

That is 19,753,979 states. The walk takes ten minutes on a laptop and half an hour on GitHub's computers ([run](https://github.com/iftikar0016/ferry/actions/runs/52477885323), with the broken rules and the recordings below): `python3 proof/model/walk.py`.

- **Would it notice a fault?** We broke 27 rules in the model, one at a time, and it noticed every one (`walk.py rules`). Two of them are the holes that we had found in 0.6.0 by reading the code, before its release: a move could begin while a visit waited for its tab, and a visit looked only at the first of several moves. The model needs 17 and 32 steps to come upon them.
- **Is the model like the real Ferry?** We recorded 106 kill trials of the released Ferry 0.6.0 with virtax 0.1.25 ([run](https://github.com/iftikar0016/ferry/actions/runs/52464541920)): 48 moves, 51 visits and 7 goings from a tab to another cluster. Ferry's journal names nearly every step. All 106 recordings are ways that the model allows, 1,449 steps in all, each step in its place ([`fit.py`](proof/model/fit.py), [recordings](proof/model/recordings)). So that this means something, we spoiled the recordings: a step left out, doubled or moved. Of 4,186 spoiled ones 3,819 were noticed. The first comparison also showed two moments that the model lacked. They are in it now. The 55 trials with a front were not recorded; they ended as the model allows.
- **What it found in Ferry 0.6.0.** Eight weak spots that no trial had come upon. All but the one with Ctrl-C need a power cut, a kill or somebody's command in one short moment:

| When | What happens then | On real servers |
|---|---|---|
| The server loses its power right after a machine left for its tab, before the tab's first round | The machine stays held still, and Ferry says that it starts. Nothing is lost, but somebody has to say `vx machine resume` | seen, 2 of 2 ([run](https://github.com/iftikar0016/ferry/actions/runs/52464541920)) |
| A machine that has just come moves on to a third server before Ferry has noted that it runs, and Ferry is killed | The copy it left wakes up again. It is muted, but after a power cut there the world can hear two | the copy woke up, 1 of 1 ([same run](https://github.com/iftikar0016/ferry/actions/runs/52464541920)); the power cut was not tried |
| The server loses its power in the moment in which virtax starts the machine for its way home | When the server is back, virtax starts the machine as it was before the visit, until Ferry stops it | not seen in 4 cuts: Ferry was faster each time |
| `ferry move` or `ferry visit` is ended with Ctrl-C before its service is there | The machine runs on, but can move or visit no more until a file is removed | seen, both commands at the first try ([same run](https://github.com/iftikar0016/ferry/actions/runs/52464541920)) |
| Ferry is killed between two notes, when a machine goes from its tab to another cluster | the same | not tried |
| Ferry is killed right after a machine switched itself off in the tab | It is let go on at home as if it had not | not tried |
| Somebody wakes the old copy in the moment in which Ferry brings the machine home | What the old copy writes stays on the disk | not tried |
| The new server loses its power seconds after a machine came | What was written last may be missing. virtax itself promises no more ([above](#power-measured)) | not tried |

With one small change for each of them the model finds nothing any more. These changes are not made yet.

- **That run is red** for two reasons. Its comparison used a model that called three steps by wrong names and lacked a moment at the end of a move; the recordings were compared again with the corrected one. And in one of the 51 visits a client waited 27.8 s, where the test allows 25: Ferry had been killed after somebody woke the old copy, and compared the whole disk on a slow computer. In none of the 106 did a connection break, and of 1,974,641 confirmed writes none was lost.
- **What this does not prove.** A model is not the program. It leaves out how the bytes are copied, how long things take, the packet programs in the kernel, disks that fail, several machines at once, and `--give-up`. It takes virtax for what its source of 0.1.25 says, and takes it that virtax carries out what a killed Ferry had asked for before Ferry, started again, asks for the next thing. For the front only the ends of older trials were compared, as nobody had kept what its servers said. And if somebody says that a server is lost for good and it is not, there can be two: only a person can know that.

## For INSIDE.md, at the end of "Moving a machine"

**Who may let it go on.** The machine is the old server's until that server has written down for good that it is gone. Only then does it tell the new one, which writes down that it was told before anything runs. We checked this order with a small model that goes through every state that kills, power cuts and lost words can lead to ([`proof/model`](proof/model), [what it found](MEASURED.md#model-measured)).

## One line for the README, if there is room

Nearly 20 million states of a model of whose the machine is, each rule broken on purpose, and 106 recorded kill trials compared with it, step by step ([measured](MEASURED.md#model-measured)).
