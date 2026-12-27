# Moving a machine to another cluster

[Back to the README](../README.md)

A link makes a copy. `ferry move` moves the machine itself: it keeps its address, and what the world has open to it goes on. On the new server, on a worker of the other cluster:

```
ferry receive --at 203.0.113.9
```

It prints one line to say on the old server. Whoever has that line can send this server one machine:

```
ferry move shop '203.0.113.9:7600#5c0a91be.…'
```

What happens then:

1. **The machine is copied while it runs,** memory and disks, and then again and again what it changed meanwhile.
2. **It is held still only for the last changes,** 0.14 to 1.64 seconds in our tests ([measured](measured.md#moving-measured)). Then it goes on at the new server, with its address, its memory and its disks as they were.
3. **The old server sends its packets after it.** The world still looks for the machine at its old place. What comes for it there goes over an encrypted line to its new place, and its answers go back the same way. New connections the machine opens itself leave by the new server.

**The old server has to stay on until its old connections end.** The same goes for the new ones that still come to the old address or its public ports. `ferry moves` says how many go on through it. Once you have pointed your names at the new cluster and none is left, `ferry moves --end shop` ends the forwarding and stops what is left there.

**There are never two of it.** The new server gets the machine held still and may not let it go on before the old one says so. The old one first writes down for good that the machine is gone. If Ferry is killed or the line is cut before that, the machine goes on at its old place. After that it goes on at the new one, as soon as the new server hears it. Until it is known to run there, the old one stays paused, and what it would send reaches nobody even if somebody resumed it. If one of the two servers is lost for ever in that very moment, only you can know: `ferry moves --take-back shop` on the old one, or `ferry moves --take-over shop` on the new one, lets it go on there.

What it needs, and what it cannot do:

- The machine has to be made ready first (`ferry ready`), like for a link.
- Both servers run Linux 6.6 or newer with systemd. The old one reaches the new one at one UDP port, 7600 if you name no other.
- The new cluster needs the machine's address to be free, in a network that has it. Ferry makes one with the same range when there is none.
- Machines with one network card, for now. Its public ports and names in the old cluster stay there; set them anew in the other.
- A machine that writes faster than the line carries is slowed down for the last moments.
- What goes through the old server waits while that is off, and breaks if it stays off. After a restart Ferry takes the forwarding up again by itself, and virtax brings the old machine back paused, so leave it so.
- While Ferry copies it, virtax's own move of the same machine would take changes from it. Ferry notices, and the machine stays where it is.
