# Ferry

**A running [virtax](https://virtax.dev) machine becomes a link.** In another virtax cluster it goes on where it was, at full speed. In a browser tab anyone can step inside it, with nothing to install and no server that runs it.

```
$ sudo ferry push shop /srv/machines
shop holds 146 MiB; 139 MiB were new, 76 MiB sent, 6.3 s
/srv/machines#shop.ld1JFptS-…

$ sudo ferry land https://example.org/machines/#shop.ld1JFptS-…      # on a worker of another cluster
shop goes on here after 7.9 s; 76 MiB fetched
```

The same address, opened in a browser, is the machine: its memory, its disks, its programs in the middle of what they did.

Not an image of it: no program starts again. A counter counts on from where it was, a database goes on with its clients still connected, an open file is still open. The machine that was pushed runs on and notices nothing.

## What it does

| | |
|---|---|
| `ferry ready MACHINE` | Restarts a machine once, with a processor that nearly every server has, so that it can go on elsewhere |
| `ferry push MACHINE PLACE` | Makes a link of a running machine. `PLACE` is a folder any web server can serve, or a container registry |
| `ferry land LINK` | Lets the machine go on in this cluster, as an ordinary virtax machine |
| `ferry look LINK`, `ferry fits LINK` | Says what a link holds, and whether it can go on here, before anything is fetched |
| `ferry serve FOLDER` | A small web server for a folder of machines |

**A link gives away everything.** Whoever has it has the machine's memory and disks: passwords, keys and customers included. Ferry says so and asks before it makes one. What lies in the folder or the registry is sealed (XChaCha20-Poly1305) with a key that is only in the link, behind the `#`, which a browser sends to nobody.

## Run it

On a worker of a virtax cluster, x86-64:

```
curl -fsSL https://github.com/iftikar0016/ferry/releases/latest/download/install.sh | sudo sh
export VIRTAX_API=… VIRTAX_API_KEY=…
sudo -E ferry ready shop
sudo -E ferry push shop /srv/machines
ferry serve /srv/machines --listen 0.0.0.0:7600
```

`sudo ferry uninstall` removes it. It changes nothing of virtax: no setting, no restart, no module.

To see it land elsewhere without a second cluster at hand, [`proof/cluster.sh`](proof/cluster.sh) makes one of any throwaway computer that has KVM; [our tests](.github/workflows/second-cluster.yml) do so on GitHub's.

## How it works

**Getting a running machine out of virtax whole.** virtax can capture a machine to a point and start others from it, inside one cluster. It has no way to take one out. A virtax worker keeps a few monitors waiting, each behind a socket, and hands one of them a machine when it is needed. Ferry puts a socket of its own in the place of one, for the seconds a push takes, and asks the cluster for a copy of the machine. The worker hands that copy to Ferry as it would to its own monitor: the state of the processors, the memory (read through virtax's own kernel module, by its public interface) and the disks (over vhost-user, from virtax's own storage server). No machine stops for it.

**Putting it into another.** The same the other way round. Ferry asks the second cluster for an empty machine of the same shape, is handed it, fills its memory and disks, and then has *the cluster* capture it. That makes a genuine virtax point, and virtax's own monitor starts the machine from it. What lands is a machine like any other: it can be captured, moved, hibernated and pushed on.

**Going on with another processor.** A machine is shown what its server's processor can do when it starts, and may rely on that ever after. Two servers of the same make and year, in two clouds, differ in what they hide. `ferry ready` starts a machine under virtax's own monitor with a filter that shows it x86-64-v3 and little more. Before it lands anywhere, Ferry compares what the machine was shown with what is there, then has KVM take the very state on trial. What cannot go on is refused before anything is fetched, in words, with an exit code of its own.

**The browser.** The page runs the processor of [Bochs](https://bochs.sourceforge.io), compiled to WebAssembly, with a board of our own around it: the devices virtax's monitor gives a machine (disk, network card, vsock, memory, clock, interrupt controllers), taken up in the middle of what they were doing. It gets into the machine the way virtax does, by gRPC to the init that virtax puts into every machine, so a shell needs nothing prepared inside. A web server in the machine is shown beside the shell.

**Starting before it is all there.** A machine that goes on touches little of what it holds, scattered all over it. While a push reads the machine, a throwaway copy of it runs for a few seconds in the same software processor, opens a shell and asks its web servers for a page. Every page of memory and disk it touched goes into one small file, which the browser fetches first. The rest comes when it is touched.

**Only what changed.** Memory and disks are cut into pieces of 64 KiB, named by a keyed hash. The next push under the same link finds the pieces that are there and sends the others.

## What was measured

Everything here was run, not estimated. The [proof](proof) and [tab/test](tab/test) folders have the programs.

RESULTS

## What is new here

- As far as we know, a running machine of virtax has never left its cluster before.
- A production virtual machine (KVM, a real server's processor, any OCI image) that goes on in a browser tab from where it was. Emulators in browsers start their own machines, made for them; this one was running on a server a moment ago and was not prepared for a browser.
- Learning at the push, by running the machine, which of its pages a stranger will need first.

## What does not work yet

LIMITS

## Build it

```
cargo build --release --target x86_64-unknown-linux-musl         # ferry
tab/build.sh native out/native                                    # what a push learns with
tab/build.sh web out/web                                          # the page's processor; needs Emscripten
```

[`check.yml`](.github/workflows/check.yml) has every step.

## Licences

Ferry is under the [Apache License 2.0](LICENSE). The page's `machine.wasm` and `ferry-learn` contain the processor of Bochs, © The Bochs Project, under the [GNU LGPL 2.1 or later](tab/LICENSE.bochs); `tab/build.sh` fetches its source at a fixed commit, applies [our two small changes](tab/bochs.patch), and builds both again. The messages in `crates/dock/proto` describe virtax's own interfaces, as far as Ferry uses them.
