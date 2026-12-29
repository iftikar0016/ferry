#!/usr/bin/env bash
# Two weak spots that the model found (WEAK.md), on a real server with real virtax: its power goes in exactly that moment. The first
# one is mended since 0.6.1, and may not be seen any more. The ferry is the one in /tmp/ferry.
#   cut.sh WORD...      `left`: right after the machine was given to its tab, before the tab's first round
#                       `home`: right after virtax was asked to start the machine for its way home
# The server is a virtual one (proof/power/server.sh). Its machine only counts who asks it, and has each number on its disk first.
set -uo pipefail; cd "$(dirname "$0")" || exit; . ../power/server.sh; root=$PWD/../..; heard=$vm/heard; : > "$heard"; n=0 bad=0
ferry_() { there "sudo --preserve-env=VIRTAX_API,VIRTAX_API_KEY env FERRY_STEPS=1 FERRY_TRIAL=/run/ferry-trial ferry $*"; }
phase() { there "vx --json machine list" 2> /dev/null | jq -r '[.. | objects | select(.name? == "shop") | .phase + "/" + (.wanted // "")][0] // "none"' 2> /dev/null; }
s() { echo "  $(date +%T) $*"; }
make_server; sudo apt-get install -y -qq jq > /dev/null 2>&1; power_on || exit 1
tar -C "$root" -cf - proof install.sh | on 'mkdir -p ferry && tar -C ferry -xf -'; tar -C /tmp -cf - ferry | on 'tar -C /tmp -xf -'; on "sudo apt-get update -qq; sudo apt-get install -y -qq jq > /dev/null 2>&1; cd ferry && proof/cluster.sh $VIRTAX > /tmp/cluster 2>&1; tail -2 /tmp/cluster; sudo env FERRY_FROM=file:///tmp/ferry sh install.sh 2>&1 | tail -1"; there 'vx version; ferry --version'
port=$(there 'cd ferry; net=$(vx --json network create --name visits | jq -r .id); disk=$(vx --json disk from-image docker.io/library/python:3.13-alpine --name count | jq -r .id); vx disk wait $disk > /dev/null; m=$(vx --json machine create $disk --name shop --memory 512M --net eth0=$net -- python3 -u -c "$(cat proof/model/counts.py)" | jq -r .id); echo $m > ~/machine; vx machine wait $m running > /dev/null; p=$(vx --json port allocate ports tcp); vx port route $(jq -r .id <<< "$p") --to $m:eth0:7000 > /dev/null; jq -r .port <<< "$p"' | tail -1)
python3 counts.py ask $address "$port" > "$heard" 2> /dev/null & asks=$!; for _ in $(seq 300); do [ -s "$heard" ] && break; sleep 1; done; [ -s "$heard" ] || { echo "NOT SET UP | nobody answers at port $port"; there 'vx machine list'; exit 1; }; s "it counts: $(tail -1 "$heard")"; on 'sync'
ssh_line() { ssh -q -N -i "$key" -o StrictHostKeyChecking=no -o UserKnownHostsFile=/dev/null -o ExitOnForwardFailure=yes -L 7602:127.0.0.1:7602 "me@$address" & line=$!; }
# The trial says here that the moment has come, and waits for its end.
strikes() { on "echo '$1 run bash -c \"echo > /dev/tcp/198.51.100.2/9999\"; sleep 60' | sudo tee /run/ferry-trial > /dev/null"; }
listens() { timeout 200 python3 -c 'import socket; s = socket.create_server(("198.51.100.2", 9999)); s.accept()'; }
for how in "$@"; do
  n=$((n + 1)); ssh_line; [ $how != left ] || strikes visit-away; listens & moment=$!
  link=$(ferry_ visit shop 2> "$vm/visit"); (timeout 280 node "$root/tab/test/visit.mjs" chrome "$link" 999 called > "$vm/tab" 2>&1) & tab=$!
  if [ $how = home ]; then
    for _ in $(seq 1200); do ferry_ visits 2> /dev/null | grep -q 'and was held still' && break; sleep .1; done; from=$(wc -l < "$heard"); for _ in $(seq 60); do [ $(($(wc -l < "$heard") - from)) -ge 40 ] && break; sleep 1; done; s "$(($(wc -l < "$heard") - from)) numbers were heard from the tab"
    strikes home-held; ferry_ visits --home shop > /dev/null 2>&1 &
  fi
  wait $moment || { echo "NOT TESTED | $how | the moment never came: $(tail -1 "$vm/visit") $(tail -1 "$vm/tab" | cut -c1-200)"; kill $tab $line 2> /dev/null; exit 1; }
  cut_power; before=$(wc -l < "$heard"); last=$(cut -d' ' -f2 "$heard" | sort -n | tail -1); kill $tab $line 2> /dev/null; pkill -9 chrome; s "the power is cut. The last number that was heard: $last"
  power_on || { echo "NOT TESTED | $how | the server does not start"; exit 1; }; s "the server is there again"
  for t in $(seq 60); do now="$(phase) | $(ferry_ visits 2> /dev/null | head -1 | cut -c1-110)"; [ "$now" = "${was:-}" ] || s "$now"; was=$now; sleep 2; done
  tail -n +$((before + 1)) "$heard" > "$vm/after"; low=$(awk -v last="$last" '$2 <= last' "$vm/after" | wc -l)
  echo "  heard after the cut, by each start of the machine: $(awk '{ if (!($3 in a)) { a[$3] = $2; at[$3] = $1; o[++k] = $3 } b[$3] = $2; c[$3]++ } END { for (i = 1; i <= k; i++) printf "%s: %d answers, %d to %d, from %s; ", o[i], c[o[i]], a[o[i]], b[o[i]], at[o[i]] }' "$vm/after")"
  case $how in
    home) if [ ! -s "$vm/after" ]; then echo "NOT TESTED | home | nobody answered after the cut, so nothing can be said: virtax says $(phase)"; bad=1; elif [ "$low" -gt 0 ]; then echo "SHOWN | home | after the power cut $low answers came with numbers up to $last, which had been given out before"; else echo "NOT SEEN | home | no answer came with a number that had been given out before ($(wc -l < "$vm/after") answers)"; fi;;
    left) if [ -s "$vm/after" ]; then echo "NOT SEEN | left | it goes on: $(wc -l < "$vm/after") answers"; elif [[ $(phase) != paused/* ]]; then echo "NOT TESTED | left | nobody answers, for another reason: virtax says $(phase)"; bad=1; else bad=1; echo "SHOWN | left | two minutes after the start nobody answers, virtax says $(phase), Ferry says: $(ferry_ visits 2>&1 | head -1)"; fi;;
  esac
  on "sudo journalctl -b -u 'ferry-visit-*' --no-pager -o short-precise | grep -vE 'Consumed|Deactivated'" | tail -20 | cut -c1-230 | sed 's/^/    ferry: /'
  on "sudo journalctl -b -u virtax-worker --no-pager -o short-precise | sed 's/\x1b\[[0-9;]*m//g' | grep -iE 'machine|vmm' | grep -vE 'packet programs|segment' | head -14" | cut -c1-260 | sed 's/^/    virtax: /'
  if [ $how = left ]; then there 'vx machine resume $(cat ~/machine) --wait' 2>&1 | tail -1 | sed 's/^/    vx machine resume: /'; for _ in $(seq 60); do [ $(($(wc -l < "$heard") - before)) -gt 0 ] && break; sleep 1; done; s "somebody lets it go on: $(tail -1 "$heard")"; fi
  for _ in $(seq 30); do ferry_ visits 2> /dev/null | grep -q '^No machine' && break; sleep 2; done
done
kill $asks; echo "CUT done, $n cuts"; [ $n -gt 0 ] && [ $bad = 0 ]
