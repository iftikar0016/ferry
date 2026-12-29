#!/usr/bin/env bash
# `flushed` (WEAK.md): a machine moves to a server that loses its power right after it has all of it, before the machine goes on there.
# Every number that the machine had safe on its disk and said before the move has to be on the new server's disk.
#   arrived.sh old|mended TIMES      `old`: with the ferry in /tmp/ferry-before on the new server, and else the one in /tmp/ferry
# The new server is a virtual one with a disk that forgets (proof/power/server.sh), the old one is this computer itself. Both are made
# the first time. Started again with the other word it goes on with the same servers.
set -uo pipefail; cd "$(dirname "$0")" || exit; . ../power/server.sh
# A machine from a processor with a clock that never changes its pace goes only where there is one, and a virtual server has to be given it.
CPU=host,+invtsc; root=$PWD/../..; want=$1 times=$2 lost=0 kept=0 idle=0
s() { echo "  $(date +%T) $*"; }
of() { jq -r "[.. | objects | select(.name? == \"$1\") | .$2][0] // \"none\""; }
here() { vx --json machine list | of "$1" "$2"; }
beyond() { there 'vx --json machine list' 2> /dev/null | of "$1" "$2"; }
ferry_() { there "sudo --preserve-env=VIRTAX_API,VIRTAX_API_KEY env FERRY_STEPS=1 FERRY_TRIAL=/run/ferry-trial ferry $*"; }
# Nothing of one move is left on the new server for the next one, also when it never came to its moment and still waits there.
clean() { on 'sudo systemctl stop "ferry-move-*"; for d in $(ip -br link | grep -oE "^ferryt?[0-9a-f]{8}"); do sudo ip link del "$d"; done; sudo rm -rf /run/ferry-trial /var/lib/ferry/moves /etc/systemd/system/ferry-move-*.service; sudo systemctl daemon-reload; sync' 2> /dev/null; }
# It counts, has each number safe on its disk, and only then says it, with the name of this start of the machine.
program='import os, time
file = os.open("/count", os.O_RDWR | os.O_CREAT); count, start = int(os.read(file, 20) or 0), open("/proc/sys/kernel/random/boot_id").read()[:8]
while True:
    count += 1; os.pwrite(file, b"%-20d" % count, 0); os.fsync(file); print("number", count, start, flush=True); time.sleep(0.02)'
if [ ! -e /tmp/arrived ]; then
  make_server; power_on || exit 1
  (cd "$root" && proof/cluster.sh "$VIRTAX" 2>&1 | tail -2; sudo env FERRY_FROM=file:///tmp/ferry sh install.sh); . ~/virtax/env; vx version
  tar -C "$root" -cf - proof install.sh | on 'mkdir -p ferry && tar -C ferry -xf -'; tar -C /tmp -cf - ferry ferry-before | on 'tar -C /tmp -xf -'
  on "sudo apt-get update -qq; sudo apt-get install -y -qq jq > /dev/null 2>&1; cd ferry && proof/cluster.sh $VIRTAX > /tmp/cluster 2>&1; tail -2 /tmp/cluster; for f in ferry-before ferry; do sudo env FERRY_FROM=file:///tmp/\$f sh install.sh 2>&1 | tail -1; sudo cp /usr/local/bin/ferry /usr/local/bin/of-\$f; done; sync"
  net=$(vx --json network create --name five --range 10.64.7.0/24 | jq -r .id); disk=$(vx --json disk from-image docker.io/library/python:3.13-alpine --name five | jq -r .id); vx disk wait "$disk" > /dev/null; echo "net=$net disk=$disk" > /tmp/arrived
fi
. ~/virtax/env; . /tmp/arrived; on "sudo cp /usr/local/bin/of-ferry$([ "$want" = mended ] || echo -before) /usr/local/bin/ferry.new && sudo mv /usr/local/bin/ferry.new /usr/local/bin/ferry; sync"; there 'vx version; ferry --version'
listens() { timeout 150 python3 -c 'import socket; s = socket.create_server(("198.51.100.2", 9999)); s.accept()'; }
NOTHING() { idle=$((idle + 1)); echo "NOT TESTED | $want | $*"; sed 's/^/  move: /' /tmp/move 2> /dev/null | tail -8 | cut -c1-240; on "sudo journalctl -u 'ferry-move-*' --no-pager -o cat | tail -12" | cut -c1-240 | sed 's/^/  there: /'; }
# Each has an address that is said here: the first that virtax 0.1.26 picks from a range is one that it refuses on the new server.
for n in $(seq "$times"); do
  name=$want$n; copy=$(vx --json disk copy "$disk" --name "$name" | jq -r .id); vx disk wait "$copy" > /dev/null
  m=$(vx --json machine create "$copy" --name "$name" --memory 512M --net eth0="$net":10.64.7.$((n + 1)) -- python3 -u -c "$program" | jq -r .id); vx machine wait "$m" running > /dev/null; sleep 4; ferry ready "$name" --grace 3 > /tmp/ready 2>&1 || tail -2 /tmp/ready; sleep 6
  # What it says is read along: nobody can ask for it any more once it is held still.
  vx machine logs "$m" --follow > /tmp/numbers 2>&1 & reads=$!
  on "echo 'new-told run bash -c \"echo > /dev/tcp/198.51.100.2/9999\"; sleep 60' | sudo tee /run/ferry-trial > /dev/null"; listens & moment=$!
  on 'sudo rm -f /tmp/code'; code=$(ferry_ "receive --at $address > /tmp/code 2> /tmp/receive & for _ in \$(seq 100); do [ -s /tmp/code ] && break; sleep .1; done; cat /tmp/code" | sed "s/.*'\(.*\)'.*/\1/"); (exec timeout 420 ferry move "$name" "$code" > /tmp/move 2>&1) & moving=$!
  wait $moment || { NOTHING "$n | the moment never came"; kill $moving $reads 2> /dev/null; ferry moves --end "$name" > /dev/null 2>&1; vx machine stop "$m" --force --wait > /dev/null 2>&1; vx machine remove "$m" --disks all > /dev/null 2>&1; clean; [ $idle -lt 2 ] || [ $((lost + kept)) -gt 0 ] || break; continue; }
  cut_power; kill $reads; last=$(tr -d '\r' < /tmp/numbers | awk '$1 == "number" && NF == 3 { n = $2; id = $3 } END { print n, id }'); s "the power is cut. The last number it said before it was held still: ${last% *}"
  power_on || { NOTHING "$n | the server does not start"; exit 1; }
  first=; for _ in $(seq 240); do one=$(beyond "$name" id); [ "$one" = none ] || first=$(there "vx machine logs $one" 2> /dev/null | tr -d '\r' | awk -v was="${last#* }" '$1 == "number" && $3 != was { print $2; exit }'); [ -z "$first" ] || break; sleep 1; done
  if [[ ! $first =~ ^[0-9]+$ || ! ${last% *} =~ ^[0-9]+$ ]]; then NOTHING "$n | nobody can say: before ${last% *}, after $first, it is $(beyond "$name" phase) there and $(here "$name" phase) here"
  elif [ "$first" -le "${last% *}" ]; then lost=$((lost + 1)); echo "SHOWN | $want | $n | after the power cut it goes on with $first, and it had said ${last% *}: $((${last% *} - first + 1)) numbers are lost"
  else kept=$((kept + 1)); echo "NOT SEEN | $want | $n | after the power cut it goes on with $first, and it had said ${last% *}"; fi
  grep -E 'held still' /tmp/move | tail -1 | sed 's/^/  move: /'; on "sudo journalctl -u 'ferry-move-*' --no-pager -o cat | grep 'disks are safe' | tail -1" | sed 's/^/  there: /'
  wait $moving; ferry moves --end "$name" > /dev/null 2>&1; one=$(beyond "$name" id); there "vx machine stop $one --force --wait; vx machine remove $one --disks all; sync" > /dev/null 2>&1; vx machine stop "$m" --force --wait > /dev/null 2>&1; vx machine remove "$m" --disks all > /dev/null 2>&1; clean
done
echo "ARRIVED done, $want: numbers were lost in $lost of $((lost + kept)) power cuts, $idle not tested"
if [ "$want" = old ]; then [ $((lost + kept)) -gt 0 ]; else [ $lost = 0 ] && [ $kept -gt 0 ]; fi
