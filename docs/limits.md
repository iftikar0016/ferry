# What Ferry cannot do, and starting early

[Back to the README](../README.md)

## What it cannot do

- **For another cluster the machine has to be made ready first**, which restarts it once. Without that it goes on only where the processor is much like its own. A browser tab takes it as it is.
- **In a tab, only machines with one processor run.** They have no network to the outside, and they are 30 to 60 times slower than on the server: four small jobs that took 0.09 to 0.26 s there took 3.4 to 10 s in the tab. A shell, a small web server and a database answer well. Building a large program does not.
- **The tab needs a browser from the last few years:** Chrome or Edge 112, Firefox 121, Safari 18.2, or newer.
- **Its rules for what it may send to the outside come along** since 0.3.7. A link made before does not have them: `land` says so and asks, or needs `--yes`.
- **A machine that lands from a link gets a new address.** Connections to the outside have to be made again. Those inside the machine go on. To keep them, [move it](moving.md#moving-a-machine-to-another-cluster).
- Ferry runs as root, on the worker the machine is on.
- Machines whose memory was made larger while they ran are refused.
- Secrets from a cluster's secret store do not come along as entries, and `land` names them. What of them is in the machine's memory does.
- Right after a landing, a command run inside may get no answer for a few seconds, while a newer virtax gives the machine its own init. Run it again.
- Pushing to a container registry is written, but not tested against a real one.

## Starting early in a cluster

`ferry land LINK --early` lets the machine run while its memory still arrives. What it touches first is fetched first.

- **While it arrives, it is called `NAME-empty`.** You can use it with `vx machine exec`. When all of it is here, it is held still for one to three seconds and becomes an ordinary machine called `NAME`, with a new address.
- **virtax cannot capture, hibernate, pause or move it before that,** so no half-arrived memory is ever saved. A capture you ask for too early waits. If you ask for one of the others, the landing is given up, and Ferry says so.
- **If the connection is lost for good, the landing is given up too.** What the machine did in the meantime is then gone. The one you pushed still runs where it was. So let it do real work only once it is called `NAME`.
- Its disks come first and whole. A machine with a large disk gains less.
