#!/usr/bin/env bash
# A visit in which ferry is killed, the browser is killed, or the line between them is cut, at one step after the other. Each
# time exactly one machine goes on, at home, as if nothing had been: no client outside loses its connection, no write that was
# confirmed to one is lost, and it never starts anew.
#   trials.sh PART OF [WHAT...]      every OFth trial from the PARTth on; or the ones that are named, such as "home-held kill"
# And more: somebody lets the old one go on while it is away, also when ferry is killed right after; the browser stands still
# for three seconds; somebody without the key comes to the line; the machine is switched off, or restarts itself, in the tab,
# also when ferry is killed over that: then what it wrote is on its disk.
set -uo pipefail; cd "$(dirname "$0")"; . ./one.sh; part=$1 of=$2; shift 2; export FERRY_STEPS=1 FERRY_TRIAL=/run/ferry-trial; fails=0
steps=(visit-came visit-copied visit-sent visit-paused visit-away visit-runs visit-stays home-stopped home-held home-filled home-last home-settled home-home home-resumed)
cut='nft add table inet cut; nft "add chain inet cut in { type filter hook input priority 0; }"; nft add rule inet cut in tcp sport 7602 drop; nft add rule inet cut in tcp dport 7602 drop'
trials=(); for s in "${steps[@]}"; do trials+=("$s kill" "$s run pkill -9 chrome" "$s run $cut"); done; trials+=("none" "resumed" "resumed-killed" "stands" "strangers" "off" "anew" "off home-laid kill" "anew home-filled kill")
[ $# = 0 ] || trials=("$@")
inside() { timeout 20 vx machine exec "$machine" -- sh -c "$1" < /dev/null 2>&1; }
postgres shop; first=$(inside 'cat /proc/sys/kernel/random/boot_id')
# What virtax's worker said of its machines meanwhile.
worker() { sudo journalctl -u virtax-worker --since '-150s' --no-pager -o cat | sed 's/\x1b\[[0-9;]*m//g' | grep -vE 'virtax_worker::link|packet programs|segment' | cut -c1-420 | tail -60 | sed 's/^/  worker: /'; }
# Switched off in the tab: what was written before is on its disk, and it starts as any machine does.
switched() {
  local how=${1%% *} at=${1#* } good=0 why= link tab phase; not() { good=1 why="$why; $*"; }; sudo rm -f $FERRY_TRIAL; [ "$at" = "$1" ] || echo "$at" | sudo tee $FERRY_TRIAL > /dev/null
  link=$(as_root ferry visit shop 2> /tmp/visit); node "$root/tab/test/visit.mjs" chrome "$link" 3 "$how" > /tmp/tab 2>&1 || { [ "$at" != "$1" ] || not "the tab: $(cut -c1-300 /tmp/tab)"; }
  for _ in $(seq 300); do as_root ferry visits > /tmp/now 2>&1; grep -q '^No machine' /tmp/now && break; sleep .1; done; sleep 1; [ ! -e $FERRY_TRIAL ] || not "the step never came"
  [ "$how" = anew ] || { phase=$(phase shop); [ "$phase" = stopped ] || not "it is $phase and not stopped"; vx machine start "$machine" --wait > /dev/null 2>&1; }
  for _ in $(seq 100); do [ "$(phase shop)" = running ] && break; sleep .1; done; ready "$machine" || not "Postgres does not start"; [ "$(inside 'cat /proc/sys/kernel/random/boot_id')" != "$first" ] || not "it did not start anew"; first=$(inside 'cat /proc/sys/kernel/random/boot_id')
  rows=$((${rows:-0} + 1)); [ "$(inside "psql -h 127.0.0.1 -U postgres bench -Atc 'select count(*) from visited'")" = $rows ] || not "the row it wrote in the tab is lost"
  [ "$(inside 'pg_amcheck -h 127.0.0.1 -U postgres -d bench --heapallindexed > /dev/null 2>&1 && echo whole')" = whole ] || not "tables broken"
  [ $good = 0 ] && word=OK || { word=WRONG; fails=$((fails + 1)); }; echo "$word | $1 | $rows rows written in tabs are there${why:+ | $why}"; [ $word = OK ] || sudo journalctl -u 'ferry-visit-*' --since '-90s' --no-pager -o cat | tail -40 | sed 's/^/  said: /'
}
for ((t = part - 1; t < ${#trials[@]}; t += of)); do
  trial=${trials[t]} good=0 why=; not() { good=1 why="$why; $*"; }; case $trial in off*|anew*) switched "$trial"; continue;; esac; sudo rm -f $FERRY_TRIAL; [[ $trial = *-*' '* ]] && echo "$trial" | sudo tee $FERRY_TRIAL > /dev/null
  records; clients 200 > /tmp/db 2>&1 & asks=$!; sleep 1
  link=$(as_root ferry visit shop 2> /tmp/visit); (node "$root/tab/test/visit.mjs" chrome "$link" 7 $([ "$trial" = stands ] && echo stands || echo home) > /tmp/tab 2>&1) & tab=$!
  gone_yet() { for _ in $(seq 600); do as_root ferry visits 2> /dev/null | grep -q 'held still' && return; sleep .1; done; not "it never left"; }
  case $trial in resumed*) gone_yet; sleep 1; vx machine resume "$machine" > /dev/null 2>&1; [ $trial = resumed ] || { sleep 1.5; sudo pkill -9 -f 'ferry __visit'; };;
    # One says a wrong key, twenty say nothing, and one says that it is about to say more than there is room for.
    strangers) gone_yet; for _ in $(seq 20); do (exec 3<> /dev/tcp/127.0.0.1/7602; printf 'GET /line HTTP/1.1\r\nSec-WebSocket-Key: x\r\n\r\n' >&3; sleep 9) & done
      python3 -c "import socket,time; s=socket.create_connection(('127.0.0.1',7602)); s.sendall(b'GET /line HTTP/1.1\r\nSec-WebSocket-Key: x\r\n\r\n'); time.sleep(.3); s.sendall(bytes([2,129,0,0,0,0,1])+bytes([130,255])+b'\xff'*8+bytes(4)+b'x'*100000); time.sleep(3)" > /dev/null 2>&1 &;; esac
  # Ferry comes back by itself. A visit that never began waits for somebody else, and is ended.
  for _ in $(seq 1400); do as_root ferry visits > /tmp/now 2>&1; grep -q '^No machine' /tmp/now && break; grep -q 'runs on here' /tmp/now && as_root ferry visits --home shop > /dev/null 2>&1; sleep .05; done
  [[ $trial != *kill* && $trial != *run* ]] || { sleep 1; }; sleep 4; quiet; enough; pkill -9 chrome; kill $tab 2> /dev/null; wait $tab; for _ in $(seq 100); do [ "$(phase shop)" = running ] && break; sleep .1; done
  [ "$(phase shop)" = running ] || not "it is $(phase shop)"; [ ! -e $FERRY_TRIAL ] || not "the step never came"
  wait $asks || not "clients"; waited $([ "$trial" = resumed-killed ] && echo 25 || echo 12) || not "a client waited too long"; [ "$(inside 'cat /proc/sys/kernel/random/boot_id')" = "$first" ] || not "it started anew"
  [ "$(inside 'pg_amcheck -h 127.0.0.1 -U postgres -d bench --heapallindexed > /dev/null 2>&1 && echo whole')" = whole ] || not "tables broken"
  sudo nft delete table inet cut 2> /dev/null; grep -q '^No machine' /tmp/now || not "the visit is not over"; ls /dev/shm/ferry-visit-* > /dev/null 2>&1 && not "something is left"; ip -br link | grep -q ferryt && not "a device is left"
  [ $good = 0 ] && word=OK || { word=WRONG; fails=$((fails + 1)); }; echo "$word | $(cut -c1-40 <<< "$trial") | $(sed -n 's/^  the last, //p' /tmp/now) | $(tail -1 /tmp/db)${why:+ | $why}"
  [ $word = OK ] || { sudo journalctl -u 'ferry-visit-*' --since '-90s' --no-pager -o cat | tail -50 | sed 's/^/  said: /'; echo "  tab: $(tail -1 /tmp/tab)"; worker; }
done
sudo journalctl -u "ferry-visit-*" --no-pager -o cat | grep PROOF | sort | uniq -c; echo "TRIALS done, $fails wrong"; [ $fails = 0 ]
