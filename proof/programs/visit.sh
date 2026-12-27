#!/usr/bin/env bash
# An unchanged program goes into a tab of real Chrome and home again, with clients at work on it all the while (clients.py).
#   visit.sh PROGRAM TIMES SECONDS
set -uo pipefail; programs=$(cd "$(dirname "$0")" && pwd); cd "$programs/../visit"; . ./one.sh; . "$programs/machine.sh"; fails=0; ways=(home called close reload)
program "$1" shop; up "$1" || exit 1; echo "here:$(grep -m1 'model name' /proc/cpuinfo | cut -d: -f2), virtax $(vx version), $(version)"
boot() { timeout 20 vx machine exec "$machine" -- cat /proc/sys/kernel/random/boot_id < /dev/null; }; first=$(boot)
for n in $(seq "$2"); do
  way=${ways[$(((n - 1) % 4))]} why=; not() { why="$why; $*"; }; serves "$1"; sleep 4; link=$(as_root ferry visit shop 2> /tmp/visit); [ -n "$link" ] || not "no link"
  if [ $way = called ]; then (node "$root/tab/test/visit.mjs" chrome "$link" 999 called > /tmp/tab 2>&1) & tab=$!; for _ in $(seq 900); do as_root ferry visits | grep -q 'held still' && break; sleep .1; done; sleep "$3"; as_root ferry visits --home shop > /dev/null 2>&1; wait $tab || not "the tab"
  else node "$root/tab/test/visit.mjs" chrome "$link" "$3" $way > /tmp/tab 2>&1 || not "the tab: $(tail -1 /tmp/tab | cut -c1-200)"; fi
  for _ in $(seq 300); do [ "$(phase shop)" = running ] && as_root ferry visits | grep -q '^No machine' && break; sleep .1; done; sleep 4; touch /tmp/until; wait $asks || not "a client broke"
  [ "$(boot)" = "$first" ] || not "it started anew"; [ -z "$why" ] && word=OK || { word=WRONG; fails=$((fails + 1)); }
  echo "$word | visit | $n | $way | $(as_root ferry visits | sed -n 's/^  the last, //p' | cut -d, -f1-2) | $(cat /tmp/clients)$why"; [ $word = OK ] || sudo journalctl -u 'ferry-visit-*' --since '-2min' --no-pager -o cat | tail -30 | sed 's/^/  said: /'
done
echo "PROGRAMS done, $fails wrong"; [ $fails = 0 ]
