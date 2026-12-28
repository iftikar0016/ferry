#!/usr/bin/env bash
# A machine in a tab on a far line reads a file that it has not read before: every piece of it comes over that line while the
# machine stands still. The file has to be right, the visit has to go on, and no client outside may lose anything by it.
#   cold.sh TIMES MIB
set -uo pipefail; cd "$(dirname "$0")"; . ./one.sh; times=$1 mib=$2 fails=0 ways=(home called close reload); export FERRY_STEPS=1 COMES=600
inside() { timeout 60 vx machine exec "$machine" -- sh -c "$1" < /dev/null 2>&1; }
postgres shop; echo "here:$(grep -m1 'model name' /proc/cpuinfo | cut -d: -f2), virtax $(vx version | head -1)"
sudo tc qdisc add dev lo root handle 1: prio bands 4; for way in sport dport; do sudo tc filter add dev lo parent 1: protocol ip u32 match ip $way 7602 0xffff flowid 1:4; done; sudo tc qdisc add dev lo parent 1:4 netem delay 60ms limit 100000
for n in $(seq "$times"); do
  why=; not() { why="$why; $*"; }; way=${ways[$(((n - 1) % 4))]}; [ $way != called ] || way=home
  right=$(inside "head -c ${mib}M /dev/urandom > /root/cold; sync; sha256sum /root/cold | cut -d' ' -f1; echo 3 > /proc/sys/vm/drop_caches" | tail -1)
  clients 900 > /tmp/db 2>&1 & asks=$!; sleep 2; link=$(as_root ferry visit shop 2> /tmp/visit); [ -n "$link" ] || not "no link"
  READS=/root/cold node "$root/tab/test/visit.mjs" chrome "$link" 5 $way > /tmp/tab || not "the tab: $(jq -r '.failed // empty' /tmp/tab | cut -c1-200)"
  [ "$(jq -r .read /tmp/tab)" = "$right" ] || not "the file is not what it was"
  for _ in $(seq 300); do [ "$(phase shop)" = running ] && as_root ferry visits | grep '^No machine' > /dev/null && break; sleep .1; done; sleep 4; quiet; enough; wait $asks || not "clients"
  [ -z "$why" ] && word=OK || { word=WRONG; fails=$((fails + 1)); }
  echo "$word | cold | $n | $way | $mib MiB in $(jq -r '.reading // "?"' /tmp/tab) s | came after $(jq -r .came /tmp/tab) s | $(as_root ferry visits | sed -n 's/^  the last, //p' | cut -d, -f1-2) | $(tail -1 /tmp/db)$why"
  [ $word = OK ] || sudo journalctl -u 'ferry-visit-*' --since '-6min' --no-pager -o cat | tail -30 | sed 's/^/  said: /'
done
echo "COLD done, $fails wrong of $times"; [ $fails = 0 ]
