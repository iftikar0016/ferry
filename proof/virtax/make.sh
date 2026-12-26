#!/usr/bin/env bash
# Makes a small machine that counts, makes it ready to travel and pushes it to /srv/found, in the cluster of this computer.
set -euo pipefail
here=$(cd "$(dirname "$0")/.." && pwd); id() { jq -r .id; }
net=$(vx --json network create --name found | id); disk=$(vx --json disk from-image docker.io/library/alpine:3.22 --name found | id); vx disk wait "$disk"
machine=$(vx --json machine create "$disk" --name found --memory 512M --net eth0="$net" -- sh -c "$(cat "$here/witness.sh")" | id); vx machine wait "$machine" running
as_root() { sudo --preserve-env=VIRTAX_API,VIRTAX_API_KEY "$@"; }
as_root ferry ready found --grace 3; sleep 4
# Landed once, it runs in virtax's own monitor, which saves every register that this server's kernel lists.
as_root ferry land "$(as_root ferry push found /srv/first --yes --json 2> /dev/null | jq -r .link)" --as again 2> /dev/null; sleep 4
as_root ferry push again /srv/found --yes --json 2> /dev/null | jq -r .link > /tmp/link; sudo cp /tmp/link /srv/found/link; awk '/vendor_id/{print $3; exit}' /proc/cpuinfo | sudo tee /srv/found/maker > /dev/null; sudo chmod -R a+rX /srv/found
echo "made on $(grep -m1 'model name' /proc/cpuinfo | cut -d: -f2), Linux $(uname -r), virtax $(vx cluster version | head -1)"
