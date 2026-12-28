#!/usr/bin/env bash
# A machine behind a front moves back and forth between two clusters, and those who came by the front stay on the very same
# connections all the time: 20 conversations and 3 downloads (talk.py), and 8 clients that write (db.py), while others come and go
# (comers.py). After each move ferry has to say that the server it left can be switched off, and then that one is cut off from the
# front and from the other for a while, before it gets the machine again.
#   again.sh front|old|new SECONDS       on three computers (three.sh)
set -uo pipefail; cd "$(dirname "$0")" || exit; . ./three.sh "$1"; most=$2 fails=0 k=0 name=shop; [ $me = front ] || . ~/virtax/env
wrong() { fails=$((fails + 1)); echo "WRONG | $k | $*"; }; D=203.0.113.1; every=90; [ $me = old ] && it=$N || it=$O
boot() { inside "$(which shop)" 'cat /proc/sys/kernel/random/boot_id'; }
if [ $me = front ]; then
  sudo apt-get install -y -qq python3-psycopg2 > /dev/null 2>&1; ferry front --at $FRONT --card out0 2> /dev/null | sed "s/.*'\(.*\)'.*/\1/" > /tmp/code; tell code "$(cat /tmp/code)"; heard $O open > /dev/null; echo 5432 > /tmp/port; rm -f /tmp/enough /tmp/came*
  world env PATIENCE=40 python3 ../move/talk.py ask $D $((most + 60)) 17000 17001 > /tmp/talked 2>&1 & asks=$!; world env PATIENCE=40 UNTIL=/tmp/enough python3 ../move/db.py $D 5432 $((most + 900)) 8 > /tmp/db 2>&1 & writes=$!; world python3 ../move/comers.py run $D /tmp/port /tmp/came > /tmp/comers 2>&1 & comes=$!
  tell clients; moves=$(heard $O all 100000); rm /tmp/port; touch /tmp/came.enough /tmp/enough; wait $asks; wait $writes || wrong "writes"; wait $comes; came=$(world python3 ../move/comers.py check $D 5432 /tmp/came) || wrong "comers"
  grep -q '^chat *20 open, 0 broke' /tmp/talked && grep -q '^bulk *3 open, 0 broke' /tmp/talked || wrong "conversations"; echo "AGAIN | $moves | $(grep -oE '[0-9]+ open, [0-9]+ broke, [0-9]+ answers|longest wait [0-9.]+ s' /tmp/talked | head -4 | paste -sd' ' -) | $(tail -1 /tmp/db) | $came"; ferry fronts; tell done
else
  if [ $me = old ]; then
    net=$(vx --json network create --name moves --range 10.64.7.0/24 | id); disk=$(vx --json disk from-image docker.io/library/postgres:17 --name shop | id); vx disk wait "$disk" > /dev/null
    machine=$(vx --json machine create "$disk" --name shop --cpus 2 --memory 2G --net eth0="$net":10.64.7.2 --env TALK="$(cat ../move/talk.py)" -- bash -c "$(printf '%s\n' '[ -e /booted ] || { touch /booted; sync; exec sleep 999; } # the first start is only there to be made ready' 'command -v python3 || (apt-get update; apt-get install -y python3) > /dev/null 2>&1; python3 -u -c "$TALK" serve nobody &' "$(cat ../postgres-small.sh)")" | id)
    vx machine wait "$machine" running > /dev/null; sleep 4; ferry ready shop --grace 5 > /dev/null 2>&1; ready "$machine"; inside "$machine" "psql -q -h 127.0.0.1 -U postgres bench -c 'create table came (who uuid, n int, filler text, primary key (who, n))'"
    ferry behind shop "$(heard $F code)" --open 17000:7000 --open 17001:7001 --open 5432 2>&1 | tail -1; first=$(boot); tell first "$first"; tell open; heard $F clients > /dev/null; sleep 5
  else first=$(heard $it first); fi
  began=$(date +%s); here=old at=$NEW
  while :; do
    k=$((k + 1))
    if [ $here = $me ]; then
      t=$(date +%T); ferry move shop "$(heard $it invites$k)" > /tmp/move 2>&1 || wrong "ferry move: $(tail -3 /tmp/move)"; s=$(date +%s%N); timeout 120 ferry moves --off shop > /tmp/off 2>&1; grep -q 'can be switched off now' /tmp/off || wrong "off: $(tail -2 /tmp/off)"; ! grep -q 'broken by that' /tmp/off || wrong "it broke something"
      off=$(awk "BEGIN { printf \"%.1f\", ($(date +%s%N) - $s) / 1e9 }"); severed line-$me; severed move; gone shop; echo "MOVE | $k | $t | $(grep -oE 'held still for [0-9.]+ s\.' /tmp/move | head -1) | could be switched off $off s later, and was cut off"; tell off$k; go=$(heard $it next$k); way line-$me; way move; tell back$k
    else
      if [ $me = new ]; then to=$NEW; else to=$BACK; fi; (ferry receive --at $to:7601 --port 7600 > /tmp/code 2> /tmp/receive) & for _ in $(seq 100); do [ -s /tmp/code ] && break; sleep .1; done; tell invites$k "$(sed "s/.*'\(.*\)'/\1/" /tmp/code)"; rm -f /tmp/code; heard $it off$k > /dev/null
      [ "$(phase shop)" = running ] || wrong "it is $(phase shop)"; [ "$(boot)" = "$first" ] || wrong "it started anew"; while [ $(($(date +%s) - began)) -lt $((k * every)) ]; do sleep 1; done
      go=go; [ $((k % 2)) = 1 ] || [ $(($(date +%s) - began)) -lt "$most" ] || go=stop; tell next$k $go; heard $it back$k > /dev/null; ferry moves | grep -q '^No machine' || wrong "the move is not over: $(ferry moves | head -2)"
    fi
    here=$([ $here = old ] && echo new || echo old); [ "$go" = go ] && [ $k -lt 80 ] || break
  done
  if [ $me = old ]; then tell all "$k moves in $((($(date +%s) - began) / 60)) minutes"; heard $F done > /dev/null; whole=$(inside "$(which shop)" 'PGUSER=postgres; pg_amcheck -h 127.0.0.1 -U postgres -d bench --heapallindexed > /dev/null 2>&1 && echo whole'); [ "$whole" = whole ] || wrong "tables"; echo "tables $whole"; else heard $F done > /dev/null; fi
fi
echo "AGAIN done, $fails wrong"; tell fails $fails; sleep 15; [ $fails = 0 ]
