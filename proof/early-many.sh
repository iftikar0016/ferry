#!/usr/bin/env bash
# Many machines that run before all of them has arrived: pushed at different moments while they work, landed with
# `ferry land --early` over a slow line, and each checked afterwards by proof/land-all.sh.
#
#   proof/early-many.sh WITNESSES POSTGRES MBIT
set -euo pipefail
here=$(cd "$(dirname "$0")" && pwd) witnesses=$1 databases=$2 mbit=$3 place=/tmp/many
id() { jq -r '.id'; }
inside() { timeout 60 vx machine exec "$1" -- sh -c "$2" < /dev/null; }
base="http://127.0.0.1:7700"; : > /tmp/links
net=$(vx --json network create --name many | id)
if [ "$witnesses" -gt 0 ]; then
  disk=$(vx --json disk from-image docker.io/library/alpine:3.22 --name witness | id); vx disk wait "$disk"
  machine=$(vx --json machine create "$disk" --name witness --memory 512M --net eth0="$net" -- sh -c "MEM=48 $(cat "$here/witness.sh")" | id); vx machine wait "$machine" running
  ferry ready witness --grace 3; sleep 4; secret=$(inside "$machine" 'cut -d" " -f1 /dev/shm/count')
  for n in $(seq "$witnesses"); do
    count=$(inside "$machine" 'cut -d" " -f2 /dev/shm/count'); link=$(ferry push witness $place --yes --json 2> /dev/null | jq -r .link)
    sudo cp $place/witness.bill $place/witness-$n.bill; echo "$base#witness-$n.${link##*.} $count $secret" >> /tmp/links; sleep 0.$((RANDOM % 9))
  done
  vx machine stop "$machine" --force > /dev/null
fi
if [ "$databases" -gt 0 ]; then
  disk=$(vx --json disk from-image docker.io/library/postgres:17 --name bench | id); vx disk wait "$disk"
  machine=$(vx --json machine create "$disk" --name bench --cpus 2 --memory 1G --net eth0="$net" -- bash -c "$(cat "$here/postgres.sh")" | id); vx machine wait "$machine" running
  works() { for _ in $(seq 120); do inside "$machine" 'grep -q tps /dev/shm/bench.log' > /dev/null 2>&1 && return; sleep 2; done; echo "Postgres does not work"; exit 1; }
  works; ferry ready bench --grace 30; sleep 5; inside "$machine" ': > /dev/shm/bench.log' || true; works
  for n in $(seq "$databases"); do
    link=$(ferry push bench $place --yes --json 2> /dev/null | jq -r .link)
    sudo cp $place/bench.bill $place/bench-$n.bill; echo "$base#bench-$n.${link##*.} postgres" >> /tmp/links; sleep 3
  done
  vx machine stop "$machine" --force > /dev/null
fi
sudo chmod -R a+rX $place; du -sh $place; wc -l < /tmp/links
node "$here/slow.mjs" $place 7700 "$mbit" /tmp/cut & trap 'kill %1' EXIT; sleep 1
EARLY=1 STAYS=${STAYS:-420} PATIENCE=${PATIENCE:-3000} "$here/land-all.sh" /tmp/links
