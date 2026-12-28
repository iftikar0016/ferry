# Draft for the README: a front, so that the old server can be switched off

Not part of the README yet. Each section says where it belongs.

## After "Moving a machine to another cluster"

### Switching the old server off

After a move the old server has to stay on, because the old connections still come to its address. If the machine stands behind a **front** from the start, that ends. A front is one more small Linux server. Clients connect to its address, and it sends their packets on to whatever server the machine is on. It needs no virtax.

On the front:

```
ferry front --at 198.51.100.7
```

It prints one line to say on the machine's server, with the ports that are to be open:

```
ferry behind shop '198.51.100.7:7700#0000165e.…' --open 5432 --open 443:8443
```

From then on clients reach the machine at `198.51.100.7:5432`. A move is the same as before (`ferry receive` on the new server, `ferry move` on the old one), and then, on the old server:

```
ferry moves --off shop
```

It says what still needs this server, waits until nothing does, and then says that it can be switched off. A connection that is just ending counts until Linux in the machine has forgotten it, so that takes a minute or a little more.

What happens:

1. **The front changes one address and nothing else.** It writes the machine's address over its own, leaves the client's address as it is, and sends the packet through an encrypted line. So the machine sees who its clients are, and the front has no connections to remember. It can be started anew and they go on.
2. **Before the machine is copied, the new server gets a line of its own to the front.** If it does not reach the front, nothing is moved.
3. **The front follows, it does not decide.** Whose the machine is, the two servers settle between them, as with every move. Once it runs at the new server, that one tells the front, and the front sends there from the next packet on. Until then the old server passes on what still comes to it. So nothing waits for the front, and Ferry can be killed or a line cut at any step.
4. **The old server is asked for only as long as it is needed.** Two kinds of connections do not come by the front: those that clients opened to the old server's own address, and those that the machine opened itself. They go on through the old server, as before. Ferry counts them, also the ones that say nothing. It asks the machine about each of them, with an empty packet, so that one that ended long ago does not count.

What it costs, and what it cannot do:

- **Clients have to use the front's address from the start.** Whoever connects to the server itself needs that server.
- **The front has to stay on.** If it is off, those who come by it wait, and after some time their connections break. It is one more server to look after.
- **Every packet takes a detour** over the front and back. A short question to Postgres takes about as much longer as a packet needs between the front and the server and back: 1.0 ms in place of 0.2 where the front was 0.8 ms away, and 17 to 50 ms where it was 20 to 46 ms away. So the front belongs near its servers or near its clients.
- **Connections that the machine opened itself end with the old server.** Most programs open them again. `ferry moves` lists them, so that you can decide.
- The front has to be reached at one UDP port (7700) by every server the machine moves to, and at the ports you name by the clients. Everything else on it stays as it was.
- IPv4, TCP and UDP. A UDP packet that is too large for one piece (more than 1,422 bytes) does not get through.
- One machine for one line of `ferry front`. Several machines can stand behind the same front, with other ports.
- A connection between the machine and a neighbour in its old cluster that began before `ferry behind`, and has said nothing since, is not known to Ferry.
- **The front follows Ferry's moves only.** If virtax itself moves the machine to another worker of its cluster, those who come by the front do not reach it there.
- A visit to a browser tab of a machine that stands behind a front has not been tried.

## In "What was measured"

**A front, and an old server that is ended for good** ([`proof/front`](proof/front)), virtax 0.1.25. Three of GitHub's computers, a front, an old and a new server, joined over the open internet. In the machine Postgres was at full work. By the front came 20 conversations, 3 large downloads, 8 clients that wrote, one long question that Postgres answers only after 3 minutes of silence (95 seconds in the third run), clients that came and went, and questions over UDP. Two connections did not come by the front: a silent one to the old server's own address, and one that the machine had opened itself. After the move the test asked `ferry moves --off`. It had to name those two and say no. Once they had ended it had to say yes. Then all of virtax and Ferry on the old server was killed and its lines were cut, while the clients went on.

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

- **Not one run of the final code:** small things were still changed between the runs, and the trials ran before the last of them. The complete test comes after merging.

## In "Earlier work"

- **An address that stays while the machine goes** is the idea of [Mobile IP](https://www.rfc-editor.org/rfc/rfc5944) of 1996: a home agent takes the packets and sends them through a tunnel to wherever the computer is. Hirofuchi and others used it in 2012 to move running machines over long distances without preparing them ([Kagemusha](https://hidemotonakada.github.io/publications/dataDir/cloudman12hirofuchi.pdf)). Ferry's front is such an agent for one machine and the ports you name.
- **virtax's own ingress nodes** do the same within one cluster: they leave the client's address as it is and send its packets to the worker the machine is on, also after a move. They know the workers of their own cluster only, so between two clusters they cannot do it.
- [Cleave](https://github.com/VuBui6667/cleave), another entry of this hackathon, hands open connections to a copy of a machine within one cluster. Its `split --edge` puts a small program on an ingress node, so that the original's worker has no part in them any more. That is the same thought for a copy, and it was public before Ferry's front.

## In "Its safety rules, broken on purpose"

Nine more rows. The last four are noticed by the test with three computers (`proof/front/plan.json` can name one of them under `broken`; the run has to fail then):

| The rule | How it was broken | Noticed by |
|---|---|---|
| [A front sends a machine's packets to the server that says last that it runs there, and never back by something older.](proof/rules/front-follows-the-newest.patch) | it believes whoever says so | program tests, new |
| [Only the server that has the machine lets another one in at the front.](proof/rules/only-who-has-it-lets-in.patch) | any server of the machine may | program tests, new |
| [Only the server that has the machine takes it from behind the front.](proof/rules/only-who-has-it-ends-it.patch) | any server of the machine may | program tests, new |
| [A port of a front leads to one machine alone.](proof/rules/a-door-is-one-machines.patch) | the last machine that asks for it gets it | program tests, new |
| [At a front a machine is heard from one place alone, once it has said where it runs, even if somebody lets a copy go on elsewhere.](proof/rules/only-one-is-heard-at-the-front.patch) | it is heard from wherever it was before | program tests, new |
| [An old server may be switched off only once the front sends to the new one.](proof/rules/off-once-the-front-sends-elsewhere.patch) | the front is not asked | three computers ([red run](https://github.com/iftikar0016/ferry/actions/runs/52302470550)) |
| [A connection that came to the old server itself counts as needing it, also when it says nothing.](proof/rules/silent-connections-count.patch) | only what says something counts | three computers ([red run](https://github.com/iftikar0016/ferry/actions/runs/52301697623)) |
| [The new server is told which connections came by the front.](proof/rules/who-came-by-the-front-is-told.patch) | it is told of none | three computers ([red run](https://github.com/iftikar0016/ferry/actions/runs/52303589605)) |
| [Nothing that the machine at its old place says goes to the front once it runs elsewhere.](proof/rules/the-old-one-is-not-heard-at-the-front.patch) | it goes there: both programs that stop it let it pass | three computers ([red run](https://github.com/iftikar0016/ferry/actions/runs/52309216157)) |
