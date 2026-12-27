#!/usr/bin/env bash
# A visit in which ferry is killed, the browser is killed, or the line between them is cut, at one step after the other. Each
# time exactly one machine goes on, at home, as if nothing had been: no client outside loses its connection, no write that was
# confirmed to one is lost, and it never starts anew.
#   trials.sh PART OF [WHAT...]      every OFth trial from the PARTth on; or the ones that are named, such as "home-held kill"
# And more: somebody lets the old one go on while it is away; it is switched off in the tab; the tab stands still for a while.
set -uo pipefail; cd "$(dirname "$0")"; . ./one.sh; part=$1 of=$2; shift 2; export FERRY_STEPS=1 FERRY_TRIAL=/run/ferry-trial; fails=0
steps=(visit-came visit-copied visit-sent visit-paused visit-away visit-runs visit-stays home-stopped home-held home-filled home-last home-settled home-home home-resumed)
cut='nft add table inet cut; nft "add chain inet cut in { type filter hook input priority 0; }"; nft add rule inet cut in tcp sport 7602 drop; nft add rule inet cut in tcp dport 7602 drop'
trials=(); for s in "${steps[@]}"; do trials+=("$s kill" "$s run pkill -9 chrome" "$s run $cut"); done; trials+=("none" "resumed" "off" "stands")
[ $# = 0 ] || trials=("$@")
inside() { timeout 20 vx machine exec "$machine" -- sh -c "$1" < /dev/null 2>&1; }
postgres shop; first=$(inside 'cat /proc/sys/kernel/random/boot_id')
for ((t = part - 1; t < ${#trials[@]}; t += of)); do
  trial=${trials[t]} good=0 why=; not() { good=1 why="$why; $*"; }; sudo rm -f $FERRY_TRIAL; [[ $trial = *' '* ]] && echo "$trial" | sudo tee $FERRY_TRIAL > /dev/null
  records; clients 200 > /tmp/db 2>&1 & asks=$!; sleep 1
  link=$(as_root ferry visit shop 2> /tmp/visit); (node "$root/tab/test/visit.mjs" chrome "$link" 7 home > /tmp/tab 2>&1) & tab=$!
  case $trial in resumed) sleep 12; vx machine resume "$machine" > /dev/null 2>&1;; esac
  # Ferry comes back by itself. A visit that never began waits for somebody else, and is ended.
  for _ in $(seq 700); do as_root ferry visits > /tmp/now 2>&1; grep -q '^No machine' /tmp/now && break; grep -q 'runs on here' /tmp/now && as_root ferry visits --home shop > /dev/null 2>&1; sleep .05; done
  [[ $trial != *kill* && $trial != *run* ]] || { sleep 1; }; sleep 4; quiet; enough; pkill -9 chrome; kill $tab 2> /dev/null; wait $tab; for _ in $(seq 100); do [ "$(phase shop)" = running ] && break; sleep .1; done
  [ "$(phase shop)" = running ] || not "it is $(phase shop)"; [ ! -e $FERRY_TRIAL ] || not "the step never came"
  wait $asks || not "clients"; waited 12 || not "a client waited too long"; [ "$(inside 'cat /proc/sys/kernel/random/boot_id')" = "$first" ] || not "it started anew"
  [ "$(inside 'pg_amcheck -h 127.0.0.1 -U postgres -d bench --heapallindexed > /dev/null 2>&1 && echo whole')" = whole ] || not "tables broken"
  sudo nft delete table inet cut 2> /dev/null; grep -q '^No machine' /tmp/now || not "the visit is not over"; ls /dev/shm/ferry-visit-* > /dev/null 2>&1 && not "something is left"; ip -br link | grep -q ferryt && not "a device is left"
  [ $good = 0 ] && word=OK || { word=WRONG; fails=$((fails + 1)); }; echo "$word | $(cut -c1-40 <<< "$trial") | $(sed -n 's/^  the last, //p' /tmp/now) | $(tail -1 /tmp/db)${why:+ | $why}"
  [ $word = OK ] || { sudo journalctl -u 'ferry-visit-*' --since '-90s' --no-pager -o cat | tail -50 | sed 's/^/  said: /'; echo "  tab: $(tail -1 /tmp/tab)"; }
done
echo "TRIALS done, $fails wrong"; [ $fails = 0 ]
