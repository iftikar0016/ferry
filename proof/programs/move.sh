#!/usr/bin/env bash
# An unchanged program moves to another cluster over the internet, with clients at work on it all the while (clients.py).
#   move.sh old|new PROGRAM TIMES       on two computers, as in proof/move/both.sh
set -uo pipefail; programs=$(cd "$(dirname "$0")" && pwd); cd "$programs/../move"; role=$1 fails=0; . ./both.sh; . "$programs/machine.sh"
for n in $(seq "$3"); do name=$2$n
  if [ "$role" = old ]; then
    why=; not() { why="$why; $*"; }; program "$2" "$name" 10.64.7.$((n + 1)); up "$2" || exit 1; ferry ready "$name" --grace 5 > /dev/null 2>&1; sleep 2; up "$2" || exit 1; [ $n != 1 ] || echo "here: $cpu, virtax $(vx version), $(version)"
    boot=$(vx machine exec "$machine" -- cat /proc/sys/kernel/random/boot_id < /dev/null); code=$(heard 10.99.0.2 code$n); serves "$2"; sleep 10
    free; ferry move "$name" "$other#${code#*#}" --port 41642 > /tmp/move 2>&1 || not "ferry move: $(tail -1 /tmp/move)"; sleep 15; touch /tmp/until; wait $asks || not "a client broke"; ferry moves > /tmp/moves; tell over$n "$boot"; there=$(heard 10.99.0.2 there$n); [[ $there = same* ]] || not "$there"
    [ -z "$why" ] && word=OK || { word=WRONG; fails=$((fails + 1)); }; echo "$word | move | $n | $cpu to ${there#same } | $(cat /tmp/move /tmp/moves | grep -oE 'held still for [0-9.]+ s' | head -1) | $(cat /tmp/clients)$why"
    [ $word = OK ] || words 120s 30; ferry moves --end "$name" > /dev/null 2>&1; keep; tell ended$n; gone "$name"; heard 10.99.0.2 cleaned$n > /dev/null
  else
    receives code$n; boot=$(heard 10.99.0.1 over$n); m=$(which "$name"); is=$(timeout 20 vx machine exec "$m" -- cat /proc/sys/kernel/random/boot_id < /dev/null); [ "$is" = "$boot" ] && tell there$n "same $cpu" || tell there$n "it is another one there: $is"
    heard 10.99.0.1 ended$n > /dev/null; sleep 2; gone "$name"; keep; tell cleaned$n
  fi
done
echo "PROGRAMS done, $fails wrong"; [ $fails = 0 ]
