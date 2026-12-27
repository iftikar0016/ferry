#!/usr/bin/env bash
# From a tab of real Chrome straight to another cluster over the internet, while clients outside write to its Postgres.
#   elsewhere.sh old|new TIMES [trials]      on two computers as in proof/move/move.sh; the browser runs at the old one
# With `trials` ferry or the browser is killed at one step after the other. Then exactly one machine goes on, here or there.
# Every client keeps its connection, no confirmed write is lost, and its database is whole at the new cluster.
set -uo pipefail; cd "$(dirname "$0")/../move"; role=$1 times=$2 tries=${3:-}; . ./both.sh; fails=0; export FERRY_TRIAL=/run/ferry-trial; visit=$PWD/../visit root=$PWD/../..
must() { "$@" > /dev/null 2>&1 || { fails=$((fails + 1)); echo "WRONG | $name | not so: $*"; }; }
as_root() { sudo --preserve-env=VIRTAX_API,VIRTAX_API_KEY,FERRY_STEPS,FERRY_TRIAL "$@"; }
trials=("else-offered kill" "else-last kill" "else-ready kill" "else-gone kill" "else-offered run pkill -9 chrome" "else-last run pkill -9 chrome" "else-gone cut 45 taken-back"); [ -z "$tries" ] || times=${#trials[@]}
if [ "$role" = old ]; then net=$(vx --json network create --name moves --range 10.64.7.0/24 | id); disk=$(vx --json disk from-image docker.io/library/postgres:17 --name db | id); vx disk wait "$disk" > /dev/null; fi
for n in $(seq "$times"); do
  name=away$n
  if [ "$role" = old ]; then
    copy=$(vx --json disk copy "$disk" --name $name | id); vx disk wait "$copy" > /dev/null
    machine=$(vx --json machine create "$copy" --name $name --memory 1G --net eth0="$net":10.64.7.$((n + 1)) -- bash -c "$(printf '%s\n' '[ -e /booted ] || { touch /booted; sync; exec sleep 999; } # the first start is only there to be made ready' "$(cat ../postgres-small.sh)")" | id); vx machine wait "$machine" running > /dev/null; sleep 3; ferry ready $name --grace 3 > /dev/null 2>&1
    ready "$machine"; p=$(public "$machine" 5432); world python3 db.py 198.51.100.1 "$p" wait; boot=$(vx machine exec "$machine" -- cat /proc/sys/kernel/random/boot_id < /dev/null)
    code=$(heard 10.99.0.2 code$n); sudo ip netns exec world env PATIENCE=45 python3 db.py 198.51.100.1 "$p" $([ -n "$tries" ] && echo 90 || echo 60) 4 > /tmp/db 2>&1 & asks=$!; sleep 2
    link=$(as_root ferry visit $name 2> /tmp/visit); (node "$root/tab/test/visit.mjs" chrome "$link" 999 called > /tmp/tab 2>&1) & tab=$!
    for _ in $(seq 900); do as_root ferry visits | grep -q 'held still' && break; sleep .1; done; sleep 8
    if [ -n "$tries" ]; then
      trial=${trials[n - 1]}; echo "$trial" | sudo tee $FERRY_TRIAL > /dev/null; free; timeout 100 sudo --preserve-env=VIRTAX_API,VIRTAX_API_KEY,FERRY_STEPS,FERRY_TRIAL ferry move $name "$other#${code#*#}" --port 41642 > /tmp/move 2>&1 & moving=$!
      # The new server says nothing once the machine is given away, and somebody takes it back: it goes on as it was in the tab.
      [[ $trial != *taken-back ]] || { for _ in $(seq 100); do ferry moves 2> /dev/null | grep -q "does not answer" && break; sleep .5; done; ferry moves --take-back $name > /dev/null 2>&1; for _ in $(seq 200); do ferry moves | grep -q "^No machine" && break; sleep .5; done; }; wait $moving
      for _ in $(seq 300); do as_root ferry visits | grep -q '^No machine' && ! ferry moves | grep -qE 'is given|does not answer|held still for its' && break; sleep .1; done; sleep 3; pkill -9 chrome; wait $tab; wait $asks; good=$?; must [ $good = 0 ]; must [ ! -e $FERRY_TRIAL ]
      tell over$n "$boot"; there=$(heard 10.99.0.2 there$n); here=$(phase $name); case "$here/$there" in running/none) where=home; [ "$trial" != 'else-gone kill' ] || must false 'it stayed though it was given away';; paused/running) where='the new server';; *) where="old $here, new $there"; must false "$where";; esac
      echo "$([ $fails = "${seen:-0}" ] && echo OK || echo WRONG) | $trial | $where | $(tail -1 /tmp/db)"; [ $fails = "${seen:-0}" ] || { seen=$fails; sudo journalctl -u 'ferry-*' --since -120s --no-pager -o cat | grep -vE 'Consumed|Deactivated' | tail -70 | sed 's/^/  said: /'; cat /tmp/move | tail -5; ferry moves; }
      ferry moves --end $name > /dev/null 2>&1; keep; tell ended$n; gone $name; heard 10.99.0.2 cleaned$n > /dev/null; continue
    fi
    free; as_root ferry move $name "$other#${code#*#}" --port 41642 > /tmp/move 2>&1 || { cat /tmp/move; must false "ferry move"; }
    wait $tab; must [ $? = 0 ]; wait $asks; must [ $? = 0 ]; must awk 'match($0, /longest wait [0-9.]+/) { ok = substr($0, RSTART + 13, RLENGTH - 13) + 0 < 4 } END { exit !ok }' /tmp/db; sleep 1; ferry moves > /tmp/moves; sed -n 1,4p /tmp/moves
    tell over$n "$boot"; there=$(heard 10.99.0.2 there$n)
    echo "ELSEWHERE | $n | $cpu, the tab, $there | $(ping -c 5 -i .2 10.99.0.2 | sed -n 's/.*= [0-9.]*\/\([0-9.]*\)\/.*/\1/p') ms apart | in: $(sudo journalctl -u 'ferry-visit-*' -o cat --since -120s | grep -oE 'runs in the tab, and was held still for [0-9.]+ s' | tail -1 | grep -oE '[0-9.]+ s') | on: $(grep -oE 'held still for [0-9.]+ s' /tmp/moves | head -1) | $(tail -1 /tmp/db)"; echo "  tab: $(cut -c1-600 /tmp/tab)"
    [ $fails = "${seen:-0}" ] || { seen=$fails; sudo journalctl -u 'ferry-*' --since -150s --no-pager -o cat | grep -vE 'Consumed|Deactivated' | tail -60 | sed 's/^/  said: /'; }
    ferry moves --end $name > /dev/null 2>&1; keep; tell ended$n; gone $name; heard 10.99.0.2 cleaned$n > /dev/null
  else
    receives code$n; boot=$(heard 10.99.0.1 over$n); if [ -n "$tries" ]; then tell there$n "$(phase $name)"; heard 10.99.0.1 ended$n > /dev/null; sleep 2; gone $name; sudo systemctl stop 'ferry-move-*' 2> /dev/null; for d in $(ip -br link | grep -oE '^ferryt?[0-9a-f]{8}'); do sudo ip link del "$d" 2> /dev/null; done; keep; tell cleaned$n; continue; fi; m=$(which $name); must [ "$(phase $name)" = running ]; must [ "$(vx machine exec "$m" -- cat /proc/sys/kernel/random/boot_id < /dev/null)" = "$boot" ]
    must [ "$(vx machine exec "$m" -- sh -c 'pg_amcheck -h 127.0.0.1 -U postgres -d bench --heapallindexed > /dev/null 2>&1 && echo whole' < /dev/null)" = whole ]; echo "guest and host: $(vx machine exec "$m" -- date +%s.%N < /dev/null | cut -c1-14) $(date +%s.%N | cut -c1-14)"
    tell there$n "$cpu"; heard 10.99.0.1 ended$n > /dev/null; sleep 2; words 200s 14; gone $name; keep; tell cleaned$n
  fi
done
echo "ELSEWHERE done, $fails wrong"; [ $fails = 0 ]
