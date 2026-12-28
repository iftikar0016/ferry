#!/usr/bin/env bash
# For one hour a machine with Postgres moves back and forth between two clusters over the internet, while clients come and go.
# New ones come to the place where it is, those that are there finish through the old one, and only then does it move back.
#   hour.sh old|new [SECONDS] [asis]       on two computers (both.sh). `asis`: the machine is never made ready, and so it is only
#   tested when the new computer has all that a program could use at the old one, where it starts
set -uo pipefail; cd "$(dirname "$0")"; role=$1 most=${2:-3600} every=165 fails=0; . ./both.sh; sudo apt-get install -y -qq python3-psycopg2 > /dev/null 2>&1; it=10.99.0.$([ $role = old ] && echo 2 || echo 1)
flags() { grep -m1 -E '^vendor_id' /proc/cpuinfo; grep -m1 '^flags' /proc/cpuinfo | tr ' ' '\n' | grep -E '^(avx|amx|aes|vaes|sha_ni|gfni|vpclmul|bmi|adx|clwb|clzero|rdpid|pku|sse4a|serialize)' | sort | paste -sd' ' -; }
if [ "${3:-}" = asis ]; then
  tell flags.$role "$(flags | paste -sd' ' -)"; theirs=$(heard $it flags.$([ $role = old ] && echo new || echo old)); mine=$(cat $share/flags.$role); [ $role = old ] && from=$mine to=$theirs || { from=$theirs to=$mine; }
  # Which maker's it is stands before the features.
  [ -z "$(comm -23 <(tr ' ' '\n' <<< "$from" | sort) <(tr ' ' '\n' <<< "$to" | sort))" ] || { echo "NOT TESTED: the new computer's processor lacks something that a program may use on the old one's, and the machine is not to be made ready"; exit 0; }
fi
wrong() { fails=$((fails + 1)); echo "WRONG | $k | $*"; }; rm -f /tmp/came* /tmp/port; k=0
world python3 comers.py run 198.51.100.1 /tmp/port /tmp/came > /tmp/comers 2>&1 & comers=$!
boot() { timeout 20 vx machine exec "$(which shop)" -- cat /proc/sys/kernel/random/boot_id < /dev/null; }
if [ $role = old ]; then
  net=$(vx --json network create --name moves --range 10.64.7.0/24 | id); disk=$(vx --json disk from-image docker.io/library/postgres:17 --name shop | id); vx disk wait "$disk" > /dev/null
  machine=$(vx --json machine create "$disk" --name shop --memory 1G --net eth0="$net":10.64.7.2 -- bash -c "$(printf '%s\n' "[ -e /booted ] || [ '${3:-}' = asis ] || { touch /booted; sync; exec sleep 999; } # the first start is only there to be made ready" "$(cat ../postgres-small.sh)")" | id); vx machine wait "$machine" running > /dev/null; sleep 3
  [ "${3:-}" = asis ] || ferry ready shop --grace 3 > /dev/null 2>&1; ready "$machine"; p=$(public "$machine" 5432); world python3 db.py 198.51.100.1 "$p" wait
  vx machine exec "$machine" -- psql -q -h 127.0.0.1 -U postgres bench -c 'create table came (who uuid, n int, filler text, primary key (who, n))' < /dev/null; echo "$p" > /tmp/port; first=$(boot); tell first "$first"
else first=$(heard $it first); fi
began=$(date +%s); here=old
while :; do
  k=$((k + 1))
  if [ $here = $role ]; then
    code=$(heard $it code$k); free; t=$(date +%T); ferry move shop "$other#${code#*#}" --port 41642 > /tmp/move 2>&1; moved=$?
    # Never made ready, it may lack something at the other one that Linux does not name. That is for asis.sh to test.
    if [ $k = 1 ] && [ "${3:-}" = asis ]; then grep -q 'nothing of it was copied' /tmp/move && fits=no || fits=yes; tell fits $fits; [ $fits = yes ] || { sed 's/^/  said: /' /tmp/move; echo "NOT TESTED: this machine cannot go to the other processor as it is"; exit 0; }; fi
    [ $moved = 0 ] || wrong "ferry move: $(tail -1 /tmp/move)"; tell moved$k; heard $it open$k > /dev/null; through=$(cat /tmp/came.now); rm /tmp/port
    for _ in $(seq 900); do [ "$(cat /tmp/came.now)" = 0 ] && break; sleep .1; done; [ "$(cat /tmp/came.now)" = 0 ] || wrong "clients are still there"
    ferry moves > /tmp/moves; ferry moves --end shop > /dev/null 2>&1; keep; gone shop; echo "MOVE | $k | $t | from $cpu | $(cat /tmp/move /tmp/moves | grep -oE 'held still for [0-9.]+ s' | head -1) | $through clients finished through the old place"; tell ended$k
    go=$(heard $it next$k)
  else
    receives code$k; [ $k != 1 ] || [ "${3:-}" != asis ] || [ "$(heard $it fits)" = yes ] || { echo "NOT TESTED: this machine cannot come as it is"; exit 0; }; heard $it moved$k > /dev/null; m=$(which shop); [ "$(phase shop)" = running ] || wrong "it is $(phase shop)"; [ "$(boot)" = "$first" ] || wrong "it started anew"
    off=$(awk "BEGIN { print $(timeout 20 vx machine exec "$m" -- date +%s.%N < /dev/null) - $(date +%s.%N) }"); awk "BEGIN { exit !($off < .5 && $off > -.5) }" || wrong "its clock is $off s off"
    p=$(public "$m" 5432); for _ in $(seq 100); do world bash -c "exec 3<> /dev/tcp/198.51.100.1/$p" 2> /dev/null && break; sleep .1; done; world python3 db.py 198.51.100.1 "$p" wait; echo "$p" > /tmp/port; tell open$k; heard $it ended$k > /dev/null
    for _ in $(seq 60); do ferry moves | grep -q '^No machine' && break; sleep .5; done; ferry moves | grep -q '^No machine' || wrong "the move is not over: $(ferry moves | head -2)"; keep
    while [ $(($(date +%s) - began)) -lt $((k * every)) ]; do sleep 1; done; go=go; [ $((k % 2)) = 1 ] || [ $(($(date +%s) - began)) -lt $most ] || go=stop; tell next$k $go
  fi
  here=$([ $here = old ] && echo new || echo old); [ "$go" = go ] && [ $k -lt 60 ] || break
done
rm -f /tmp/port; touch /tmp/came.enough; wait $comers; cat /tmp/comers; cp /tmp/came $share/came; tell done $fails
if [ $role = old ]; then
  theirs=$(heard $it done); curl -fsS "http://$it:8000/came" > /tmp/came2; said=$(world python3 comers.py check 198.51.100.1 "$p" /tmp/came /tmp/came2) || wrong "clients"; whole=$(timeout 60 vx machine exec "$(which shop)" -- sh -c 'pg_amcheck -h 127.0.0.1 -U postgres -d bench --heapallindexed > /dev/null 2>&1 && echo whole; uptime -p' < /dev/null | paste -sd' ' -); [[ $whole = whole* ]] || wrong "tables"
  echo "HOUR | $k moves in $((($(date +%s) - began) / 60)) minutes | $said | tables $whole | $((fails + theirs)) wrong"; tell all; else heard $it all > /dev/null; fi
echo "HOUR done, $fails wrong"; [ $fails = 0 ]
