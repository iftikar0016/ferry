#!/usr/bin/env bash
# A server goes into a tab of real Chrome and home again, over and over, while clients outside write to its Postgres.
#   LINE='rate 20mbit delay 20ms' trips.sh ...      the browser's line to the server is no better than that
#   trips.sh TIMES SECONDS [HOW]      how long it stays, and how each visit ends (tab/test/visit.mjs); `each` takes them in turn
# After every trip: no client lost its connection or waited 6 s for an answer, every write that was confirmed is there once, it never started anew, its
# clock is right, and Postgres's own checker finds its tables whole.
set -uo pipefail; cd "$(dirname "$0")"; . ./one.sh; times=$1 stays=$2 how=${3:-home}; export FERRY_STEPS=1; fails=0
must() { "$@" > /dev/null 2>&1 || { fails=$((fails + 1)); echo "WRONG | trip $n | not so: $*"; }; }
inside() { timeout 20 vx machine exec "$machine" -- sh -c "$1" < /dev/null 2>&1; }
boot() { inside 'cat /proc/sys/kernel/random/boot_id'; }
# The host's time before and after, the time the machine's kernel has counted since its start, and its time of day. Its uptime
# would say less: virtax puts right what that lacks when it lets a machine go on.
clock() { local a b; a=$(date +%s.%N); b=$(inside 'sed -n "s/^now at \([0-9]*\) nsecs.*/\1/p" /proc/timer_list | awk "{ printf \"%.6f\\n\", \$1 / 1e9 }"; date +%s.%N' | paste -sd' ' -); echo "$a $(date +%s.%N) $b"; }
postgres shop; first=$(boot); echo "here:$(grep -m1 'model name' /proc/cpuinfo | cut -d: -f2), $(uname -r), virtax $(vx cluster version 2>&1 | head -1)"; ways=(home called close reload)
# Only what goes over the page's port, in both directions; the clients' line is another one.
if [ -n "${LINE:-}" ]; then
  echo "the browser's line: $LINE"; sudo tc qdisc add dev lo root handle 1: prio bands 4; for way in sport dport; do sudo tc filter add dev lo parent 1: protocol ip u32 match ip $way 7602 0xffff flowid 1:4; done; sudo tc qdisc add dev lo parent 1:4 netem $LINE limit 100000
fi
for n in $(seq "$times"); do
  way=$how; [ "$how" != each ] || way=${ways[$(((n - 1) % 4))]}
  before=$(clock); clients $((stays + ${WRITES:-200})) > /tmp/db 2>&1 & asks=$!; sleep 2
  link=$(as_root ferry visit shop 2> /tmp/visit); must [ -n "$link" ]
  if [ $way = called ]; then (node "$root/tab/test/visit.mjs" chrome "$link" 999 called "$OUT" > /tmp/tab) & tab=$!; for _ in $(seq 600); do as_root ferry visits | grep -q 'held still' && break; sleep .1; done; sleep "$stays"; must as_root ferry visits --home shop; wait $tab; went=$?
  else node "$root/tab/test/visit.mjs" chrome "$link" "$stays" $way "$OUT" > /tmp/tab; went=$?; fi
  must [ $went = 0 ]; for _ in $(seq 300); do [ "$(phase shop)" = running ] && as_root ferry visits | grep -q '^No machine' && break; sleep .1; done; must [ "$(phase shop)" = running ]
  sleep 4; quiet; enough; wait $asks; wrote=$?; must [ $wrote = 0 ]; must waited 6; after=$(clock); must [ "$(boot)" = "$first" ]
  drift=$(awk '{ print ($7 - $3) - (($5 + $6) / 2 - ($1 + $2) / 2) }' <<< "$before $after"); wall=$(awk '{ print $4 - ($1 + $2) / 2 }' <<< "$after"); must awk "BEGIN { exit !($drift < .25 && $drift > -.25 && $wall < .25 && $wall > -.25) }"
  whole=$(inside 'pg_amcheck -h 127.0.0.1 -U postgres -d bench --heapallindexed > /dev/null 2>&1 && echo whole || echo BROKEN; grep -ciE "panic|corrupt|invalid page" /var/log/pg.log' | paste -sd' ' -); must [ "$whole" = "whole 0" ]
  record=$(sudo sh -c 'ls -t /var/lib/ferry/visits/*.json' | head -1); sudo cat "$record" > /tmp/record; waits=$(python3 waits.py /tmp/record /tmp/waits 2>&1 | tail -1); cp /tmp/waits "$OUT/waits-$n"; cp /tmp/record "$OUT/record-$n"
  measured=$(as_root ferry visits | sed -n 's/^  the last, //p')
  echo "WAITS | $n | $way | $waits"
  echo "TRIP | $n | $way | $measured | clock $drift s in all, $wall s off | $whole | $(tail -1 /tmp/db)"; echo "  tab: $(cat /tmp/tab)"
  if [ $fails != "${seen:-0}" ]; then seen=$fails; sudo journalctl -u 'ferry-visit-*' --since '-3min' --no-pager -o cat | tail -60 | sed 's/^/  said: /'; vx machine list; [ $fails -lt ${MOST:-6} ] || { echo 'enough went wrong'; break; }; fi
done
sudo journalctl -u 'ferry-visit-*' --no-pager -o cat | tail -34 | sed 's/^/  the last: /'
echo "TRIPS done, $fails wrong"; [ $fails = 0 ]
