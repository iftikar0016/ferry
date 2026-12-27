#!/usr/bin/env bash
# For one hour a machine with Postgres goes into a browser tab and comes home again, at least 20 times, while clients come and go
# (proof/move/comers.py) and four others stay connected all the time.
#   hour.sh [SECONDS]
set -uo pipefail; cd "$(dirname "$0")"; . ./one.sh; most=${1:-3600} every=165 fails=0 n=0 ways=(home called close reload); sudo apt-get install -y -qq python3-psycopg2 > /dev/null 2>&1; wrong() { fails=$((fails + 1)); echo "WRONG | $n | $*"; }
boot() { timeout 20 vx machine exec "$machine" -- cat /proc/sys/kernel/random/boot_id < /dev/null; }
postgres shop; first=$(boot); vx machine exec "$machine" -- psql -q -h 127.0.0.1 -U postgres bench -c 'create table came (who uuid, n int, filler text, primary key (who, n))' < /dev/null; rm -f /tmp/came*; echo "$p" > /tmp/port
echo "here:$(grep -m1 'model name' /proc/cpuinfo | cut -d: -f2), virtax $(vx version)"; world python3 "$moving/comers.py" run 198.51.100.1 /tmp/port /tmp/came > /tmp/comers 2>&1 & comers=$!; clients 9999 > /tmp/db 2>&1 & asks=$!; began=$(date +%s); sleep 10
while [ $(($(date +%s) - began)) -lt "$most" ]; do
  n=$((n + 1)); way=${ways[$(((n - 1) % 4))]}; link=$(as_root ferry visit shop 2> /tmp/visit); [ -n "$link" ] || { wrong "no link: $(tail -1 /tmp/visit)"; break; }
  if [ $way = called ]; then (node "$root/tab/test/visit.mjs" chrome "$link" 999 called > /tmp/tab 2>&1) & tab=$!; for _ in $(seq 900); do as_root ferry visits | grep -q 'held still' && break; sleep .1; done; sleep 70; as_root ferry visits --home shop > /dev/null 2>&1; wait $tab || wrong "the tab"
  else node "$root/tab/test/visit.mjs" chrome "$link" 70 $way > /tmp/tab 2>&1 || wrong "the tab: $(tail -1 /tmp/tab | cut -c1-200)"; fi
  for _ in $(seq 300); do [ "$(phase shop)" = running ] && as_root ferry visits | grep -q '^No machine' && break; sleep .1; done; [ "$(boot)" = "$first" ] || wrong "it started anew"
  echo "VISIT | $n | $(date +%T) | $way | $(as_root ferry visits | sed -n 's/^  the last, //p' | cut -d, -f1-2)"; while [ $(($(date +%s) - began)) -lt $((n * every)) ]; do sleep 1; done
done
rm /tmp/port; touch /tmp/came.enough; enough; wait $comers; cat /tmp/comers; wait $asks || wrong "one of those that stayed"; said=$(world python3 "$moving/comers.py" check 198.51.100.1 "$p" /tmp/came) || wrong "one of those that came and went"
whole=$(timeout 60 vx machine exec "$machine" -- sh -c 'pg_amcheck -h 127.0.0.1 -U postgres -d bench --heapallindexed > /dev/null 2>&1 && echo whole' < /dev/null); [ "$whole" = whole ] || wrong "tables"
echo "HOUR | $n visits in $((($(date +%s) - began) / 60)) minutes | $said | those that stayed: $(tail -1 /tmp/db) | tables $whole | $fails wrong"; [ $fails = 0 ]
