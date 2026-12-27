# A visit to a browser tab

[Back to the README](../README.md)

`ferry visit` sends no copy. The live machine itself goes into a browser tab, while people are connected to it, runs there for a while, and comes home.

```
ferry visit shop
```

It prints a link. Whoever opens it has the machine in their browser. The button on the page sends it home, and so does closing the tab, or `ferry visits --home shop` on the server.

What happens then:

1. **It is copied into the tab while it runs,** its memory first, and then what it changed meanwhile. It is held still only for the last changes.
2. **Its server passes on what the world sends it.** The connections, the address and the public ports stay as they are. The answers come from the tab.
3. **The tab tells its server everything the machine changes,** in rounds, many times a second. The server holds each answer back until it has the whole round before it. So nobody outside ever hears of something that only the tab knows.
4. **It comes home** while it still runs in the tab, and is held still only for the last round. If the tab is closed, crashes or loses its line, the server goes on from the last whole round.

**There are never two of it.** Everything the machine says goes through its server. Once that has decided to go on by itself, it lets nothing out that still comes from the tab.

**Straight on to another cluster:** while the machine is in the tab, `ferry move shop '…'` takes it from there to the server that said `ferry receive`.

What it needs, and what it cannot do:

- **Machines with one processor and one network card.** They need not be made ready, except to go on to another cluster.
- **It is much slower in the tab** than on its server, as every machine in a tab is ([measured](measured.md#visit-measured)).
- **The old server has to stay on,** and the line to it has to hold. Everything goes through it.
- **If that server loses its power during a visit,** the machine starts anew when the server is back, by itself, from its disks as they were at the last round. Whatever a program had flushed to its disk before it confirmed something is there ([measured](measured.md#power-measured)). What was only in the machine's memory is gone, and connections break, as with every power cut. For this the server writes what the machine writes in the tab to its own disk before the answers go out.
- **Only in a cluster with one worker.** To take the machine home virtax has to stop it and start it again. A stopped machine belongs to no worker, and virtax starts it on any that has room. Usually that is the old one, but nothing promises it, and only the old one has the visit. `ferry visit` refuses in a larger cluster. [What we tried](measured.md#workers-measured).
- The server needs room for a second copy of the machine's memory and disks meanwhile.
- While a machine is away, virtax shows it as paused, and `vx machine exec` does not reach it.
- The page is served on this computer alone unless you say `--listen`. What goes over the line is encrypted with the key in the link, but the page itself is not: put it behind a web server with `https` for use over the internet, and say its address with `--at`.
- Should the machine ever not come home, `ferry visits` says why. `ferry visits --give-up shop` then lets it go on without what it did in the tab.
