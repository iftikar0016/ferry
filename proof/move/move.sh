#!/usr/bin/env bash
# ferry move, from one virtax cluster to another over the internet, with clients outside that stay connected.
#   move.sh old|new KIND TIMES       on two computers (both.sh). KIND is `talk`: 20 conversations, 3 downloads and a connection
#   that the machine opens itself; `load`: the same beside a Postgres at full work, with 8 more clients that write; `alone`:
#   as `talk`, but nothing is sent on after the machine; `proved`: as `load`, and while the machine is held still, both servers
#   compare all of its memory and its disks, which takes long and so says nothing about how long it is held otherwise
set -uo pipefail
cd "$(dirname "$0")"; role=$1 kind=$2 times=$3; . ./both.sh; seconds=50 PATIENCE=30; [ $kind != proved ] || { kind=load seconds=150 PATIENCE=140; export FERRY_PROVE=1; }
if [ "$role" = old ]; then
  image=docker.io/library/python:3.13-alpine; [ $kind = load ] && image=docker.io/library/postgres:17
  net=$(vx --json network create --name moves --range 10.64.7.0/24 | id); disk=$(vx --json disk from-image $image --name moves | id); vx disk wait "$disk" > /dev/null
fi
for n in $(seq "$times"); do
  name=shop$n
  if [ "$role" = old ]; then
    copy=$(vx --json disk copy "$disk" --name $name | id); vx disk wait "$copy" > /dev/null; talk=$(cat talk.py)
    if [ $kind = load ]; then
      machine=$(vx --json machine create "$copy" --name $name --cpus 2 --memory 2G --net eth0="$net":10.64.7.$((n + 1)) --env TALK="$talk" -- bash -c "$(printf '%s\n' '[ -e /booted ] || { touch /booted; sync; exec sleep 999; } # the first start is only there to be made ready' 'command -v python3 || (apt-get update; apt-get install -y python3) > /dev/null 2>&1; python3 -u -c "$TALK" serve 198.51.100.2 &' "$(cat ../postgres.sh)")" | id)
    else machine=$(vx --json machine create "$copy" --name $name --memory 512M --net eth0="$net":10.64.7.$((n + 1)) -- python3 -u -c "$talk" serve 198.51.100.2 | id); fi
    vx machine wait "$machine" running > /dev/null; sleep 4; ferry ready $name --grace 5 > /dev/null 2>&1; P=("$(public "$machine" 7000)" "$(public "$machine" 7001)" "$(public "$machine" 5432)"); sleep 4
    [ $kind != load ] || for _ in $(seq 600); do vx machine exec "$machine" -- test -e /dev/shm/ready 2> /dev/null && break; sleep .5; done
    code=$(heard 10.99.0.2 code$n)
    sudo ip netns exec world env PATIENCE=$PATIENCE python3 talk.py ask 198.51.100.1 $seconds "${P[@]:0:2}" > /tmp/talked 2>&1 & asks=$!
    [ $kind != load ] || { sudo ip netns exec world env PATIENCE=$PATIENCE python3 db.py 198.51.100.1 "${P[2]}" $seconds 8 > /tmp/db 2>&1 & writes=$!; }; sleep 8
    free; ferry move $name "$other#${code#*#}" --port 41642 > /tmp/move 2>&1 || cat /tmp/move; [ $kind != alone ] || ferry moves --end $name > /dev/null 2>&1
    sleep 1; ferry moves > /tmp/moves; [ $kind = alone ] || sed -n 2,3p /tmp/moves; wait $asks; grep -E 'open,|a new conn' /tmp/talked; [ $kind != load ] || { wait $writes; tail -1 /tmp/db; }
    words 240s 60 | grep -E 'round|held|slowed|it is|its|new server' | tail -14; tell over$n; there=$(heard 10.99.0.2 there$n)
    echo "MOVES | $kind | $cpu to $there | $(ping -c 5 -i .2 10.99.0.2 | sed -n 's/.*= [0-9.]*\/\([0-9.]*\)\/.*/\1/p') ms apart | $(cat /tmp/move /tmp/moves | grep -oE 'held still for [0-9.]+ s' | head -1) | $(grep -oE '[0-9]+ broke|longest wait [0-9.]+ s' /tmp/talked | paste -sd' ' -) | $([ $kind != load ] || tail -1 /tmp/db)"
    ferry moves --end $name > /dev/null 2>&1; keep; tell ended$n; gone $name; heard 10.99.0.2 cleaned$n > /dev/null
  else
    receives code$n; heard 10.99.0.1 over$n > /dev/null; m=$(which $name); echo "guest and host: $(timeout 20 vx machine exec "$m" -- date +%s.%N | cut -c1-14) $(date +%s.%N | cut -c1-14)"
    [ $kind != load ] || vx machine exec "$m" -- bash -c "$(cat ../check-postgres.sh)" 2>&1 | sed 's/^/db inside: /'
    tell there$n "$cpu"; heard 10.99.0.1 ended$n > /dev/null; sleep 2; words 300s 12; ferry moves; gone $name; keep; tell cleaned$n
  fi
done
