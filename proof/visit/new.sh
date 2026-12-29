#!/usr/bin/env bash
# The first visit of a machine that was only just made, over and over: a new one with Postgres each time, clients that write to it, a
# few seconds in a tab, and home. In virtual servers three layers deep such machines were sometimes damaged (MEASURED.md, power cuts).
#   new.sh TIMES
set -uo pipefail; cd "$(dirname "$0")"; . ./one.sh; fails=0; export FERRY_STEPS=1; ways=(home called close reload); echo "here:$(grep -m1 'model name' /proc/cpuinfo | cut -d: -f2), virtax $(vx version)"
boot() { timeout 20 vx machine exec "$machine" -- cat /proc/sys/kernel/random/boot_id < /dev/null 2> /dev/null; }; crashes() { timeout 20 vx machine exec "$machine" -- sh -c 'dmesg | grep -cE "segfault|general protection|invalid opcode|BUG|Oops"; grep -c "terminated by signal" /var/log/pg.log' < /dev/null 2> /dev/null | paste -sd+ - | bc; }
for n in $(seq "$1"); do
  why=; not() { why="$why; $*"; }; way=${ways[$(((n - 1) % 4))]}; postgres shop > /tmp/made 2>&1; first=$(boot); before=$(crashes); clients 200 > /tmp/db 2>&1 & asks=$!; sleep 2
  link=$(as_root ferry visit shop 2> /tmp/visit); [ -n "$link" ] || not "no link: $(tail -1 /tmp/visit)"
  if [ $way = called ]; then (node "$root/tab/test/visit.mjs" chrome "$link" 999 called > /tmp/tab 2>&1) & tab=$!; for _ in $(seq 900); do as_root ferry visits | grep -q 'held still' && break; sleep .1; done; sleep 4; as_root ferry visits --home shop > /dev/null 2>&1; wait $tab || not "the tab"
  else node "$root/tab/test/visit.mjs" chrome "$link" 4 $way > /tmp/tab 2>&1 || not "the tab: $(tail -1 /tmp/tab | cut -c1-200)"; fi
  for _ in $(seq 300); do [ "$(phase shop)" = running ] && as_root ferry visits | grep -q '^No machine' && break; sleep .1; done; sleep 3; enough; wait $asks || not "a client"; [ "$(boot)" = "$first" ] || not "it started anew"; after=$(crashes); [ "$before $after" = "0 0" ] || not "crashes in it: $before before, $after after"
  whole=$(timeout 60 vx machine exec "$machine" -- sh -c 'pg_amcheck -h 127.0.0.1 -U postgres -d bench --heapallindexed > /dev/null 2>&1 && echo whole' < /dev/null); [ "$whole" = whole ] || not "tables"
  [ -z "$why" ] && word=OK || { word=WRONG; fails=$((fails + 1)); }; echo "NEW | $word | $n | $way | $(as_root ferry visits | sed -n 's/^  the last, //p' | cut -d, -f1-2) | $(tail -1 /tmp/db)$why"
  [ -z "$why" ] || { sudo journalctl -u 'ferry-visit-*' --since '-4min' --no-pager -o cat | grep -v 'round [0-9]* came' | tail -25 | sed 's/^/  said: /' | cut -c1-600; as_root ferry visits | sed 's/^/  visits: /' | head -5; }
  vx machine stop "$machine" --force --wait > /dev/null 2>&1; vx machine remove "$machine" --disks all > /dev/null 2>&1
done
echo "NEW done, $fails wrong of $1"; [ $fails = 0 ]
