#!/usr/bin/env bash
# Machines that were never made ready, as their server's processor made them, pushed into $OUT with their keys and with what
# the server's kernel says of the processor.
#   unready.sh node|postgres...
set -euo pipefail; cd "$(dirname "$0")/../.."; root() { sudo --preserve-env=VIRTAX_API,VIRTAX_API_KEY "$@"; }
grep -m1 'model name' /proc/cpuinfo | cut -d: -f2 > "$OUT/cpu"; grep -m1 flags /proc/cpuinfo > "$OUT/flags"; uname -r > "$OUT/kernel"
net=$(vx --json network create --name lab | jq -r .id)
works() { for _ in $(seq 90); do vx machine exec "$1" -- sh -c "$2" > /dev/null 2>&1 < /dev/null && return; sleep 2; done; echo "the machine's program does not work"; exit 1; }
for name; do
  case $name in node) image=docker.io/library/node:24 program=tab/test/node-server.sh asks='cat /srv/app/count';;
    *) image=docker.io/library/postgres:17 program=proof/postgres-small.sh asks='grep -q tps /dev/shm/bench.log';; esac
  disk=$(vx --json disk from-image $image --name "$name" | jq -r .id); vx disk wait "$disk"
  id=$(vx --json machine create "$disk" --name "$name" --memory 1G --net eth0="$net" -- sh -c "$(cat $program)" | jq -r .id); vx machine wait "$id" running
  works "$id" "$asks"; sleep 5; vx machine exec "$id" -- sh -c 'uname -r; grep -m1 flags /proc/cpuinfo; cat /sys/devices/system/clocksource/clocksource0/current_clocksource' < /dev/null > "$OUT/$name.inside"
  link=$(root ferry push "$name" "$OUT/machines" --yes --json | jq -r .link); echo "${link#*#}" > "$OUT/$name.key"
done
du -sh "$OUT"
