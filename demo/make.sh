#!/usr/bin/env bash
# Makes the demo: the made-up shop as a machine in this cluster, pushed while it runs, as a folder any web server can show.
#
#   demo/make.sh FOLDER      in a cluster of one worker with ferry installed, its key in the environment (proof/cluster.sh)
set -euo pipefail
here=$(cd "$(dirname "$0")" && pwd) folder=$1
as_root() { sudo --preserve-env=VIRTAX_API,VIRTAX_API_KEY,FERRY_STEPS "$@"; }
id() { jq -r .id; }
sells() { timeout 60 vx machine exec "$1" -- wget -qO- http://127.0.0.1:8080/state < /dev/null; }
net=$(vx --json network create --name demo | id)
disk=$(vx --json disk from-image docker.io/library/node:24-alpine --name shop | id); vx disk wait "$disk"
shop=$(vx --json machine create "$disk" --name shop --memory 256M --net eth0="$net" -- sh -c "$(cat "$here/shop.sh")" | id)
vx machine wait "$shop" running
as_root ferry ready shop --grace 3
for _ in $(seq 60); do said=$(sells "$shop" 2> /dev/null || true); [ "$(jq -r '.sold // 0' <<<"$said")" -ge 40 ] && break; sleep 3; done
jq -c '{badge, till, sold}' <<<"$said"
said=$(as_root ferry push shop "$folder" --yes --json --visit 8080/state --visit '8080/buy?who=You&what=rope'); jq -c 'del(.link)' <<<"$said"
sudo chown -R "$USER" "$folder"
cp "$here"/../tab/page/* "$folder"/
jq --arg open "$(jq -r .link <<<"$said" | sed 's/.*#//')" '{open: $open} + .' "$here/about.json" > "$folder/about.json"
cp "$here/../LICENSE" "$folder/LICENSE.txt"; cp "$here/../tab/LICENSE.bochs" "$folder/LICENSE.bochs.txt"; touch "$folder/.nojekyll"
du -sh "$folder"
