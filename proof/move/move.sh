#!/usr/bin/env bash
# ferry move, from one virtax cluster to another over the internet, with clients that stay connected.
#   move.sh old|new           on two computers joined by the line `wg0`, 10.99.0.1 (old) and 10.99.0.2 (new), over which the
#                             test itself talks. The way for ferry's own line, UDP port 41642, is in /tmp/path2.json
#   TIMES=3 moves so many machines one after the other. MOVE_ENV sets what the service is told, such as FERRY_STEPS=1
set -uo pipefail
cd "$(dirname "$0")"; . ~/virtax/env; role=$1; share=/srv/move; sudo mkdir -p $share; sudo chmod 777 $share; id() { jq -r .id; }
tell() { echo "${2:-1}" > $share/.t; mv $share/.t "$share/$1"; }; heard() { for _ in $(seq "${3:-3000}"); do curl -fsS -m 3 "http://$1:8000/$2" 2> /dev/null && return; sleep .1; done; echo "never heard $2" >&2; exit 1; }
(cd $share && exec python3 -m http.server 8000 > /dev/null 2>&1) & serves=$!; trap 'sleep 20; kill $serves' EXIT
export FERRY_STEPS=1; other=$(jq -r '.to|join(":")' /tmp/path2.json); peek() { sudo journalctl -u 'ferry-move-*' --no-pager -o cat | grep -vE 'Started|Consumed|Deactivated' | tail -"${1:-40}" | sed "s/^/$role | /"; }
free() { sudo ip link del keep 2> /dev/null; }
if [ "$role" = old ]; then
  net=$(vx --json network create --name moves --range 10.64.7.0/24 | id); disk=$(vx --json disk from-image docker.io/library/python:3.13-alpine --name moves | id); vx disk wait "$disk"
  for n in $(seq "${TIMES:-1}"); do
    a=10.64.7.$((n + 1)); copy=$(vx --json disk copy "$disk" --name "shop$n" | id); vx disk wait "$copy"
    machine=$(vx --json machine create "$copy" --name "shop$n" --memory 512M --net eth0="$net":$a -- python3 -u -c "$(cat talk.py)" serve 198.51.100.2 | id); vx machine wait "$machine" running
    ferry ready "shop$n" --grace 3; sleep 3
    P=(); for p in 7000 7001; do i=$(vx --json port allocate ports tcp); P+=("$(jq -r .port <<< "$i")"); vx port route "$(id <<< "$i")" --to "$machine:eth0:$p" > /dev/null; done
    code=$(heard 10.99.0.2 "code$n"); sudo ip netns exec world env PATIENCE=30 python3 talk.py ask 198.51.100.1 ${SECS:-45} "${P[@]}" > /tmp/talked 2>&1 & asks=$!; sleep 6
    free; ferry move "shop$n" "$other#${code#*#}" --port 41642; echo "move ended with $?"
    wait $asks; grep -vE '^  File|^    |Traceback|Exception|ConnectionError' /tmp/talked; ferry moves; vx machine list; tell "over$n"; heard 10.99.0.2 "seen$n" > /dev/null
    ferry moves --end "shop$n"; ferry moves; vx machine list; ip -br link | grep ferry; peek 60
  done
else
  for n in $(seq "${TIMES:-1}"); do
    free; (ferry receive --at 192.0.2.1 --from "$other" --port 41642 > /tmp/code 2> /tmp/receive; echo "receive ended with $?" >> /tmp/receive) & for _ in $(seq 100); do [ -s /tmp/code ] && break; sleep .1; done
    tell "code$n" "$(sed "s/.*'\(.*\)'/\1/" /tmp/code)"; heard 10.99.0.1 "over$n" > /dev/null; cat /tmp/receive; vx machine list; ferry moves
    machine=$(vx --json machine list | jq -r ".. | objects | select(.name? == \"shop$n\") | .id"); timeout 20 vx machine exec "$machine" -- sh -c 'date; cat /tmp/out; ip -br addr'; date; tell "seen$n"; sleep 6; ferry moves; peek 60
  done
  heard 10.99.0.1 done > /dev/null
fi
tell done
