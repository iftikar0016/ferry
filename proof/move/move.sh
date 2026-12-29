#!/usr/bin/env bash
# ferry move, from one virtax cluster to another over the internet, with clients outside that stay connected.
#   move.sh old|new KIND TIMES       on two computers (both.sh). KIND is `talk`: 20 conversations, 3 downloads and a connection
#   that the machine opens itself; `load`: the same beside a Postgres at full work, with 8 more clients that write; `alone`:
#   as `talk`, but nothing is sent on after the machine; `proved`: as `load`, and while the machine is held still, both servers
#   compare all of its memory and its disks, which takes long and so says nothing about how long it is held otherwise
set -uo pipefail
cd "$(dirname "$0")"; role=$1 kind=$2 times=$3; . ./both.sh; seconds=50 PATIENCE=30; fails=0
# What is not as it has to be is said, and the test fails for it.
must() { "$@" > /dev/null 2>&1 || { fails=$((fails + 1)); echo "WRONG | $kind | $name | not so: $*"; }; }
[ $kind != proved ] || { proved=1 kind=load seconds=150 PATIENCE=140; export FERRY_PROVE=1; }
if [ "$role" = old ]; then
  image=docker.io/library/python:3.13-alpine; [ $kind = load ] && image=docker.io/library/postgres:17
  net=$(vx --json network create --name moves --range 10.64.7.0/24 | id); disk=$(vx --json disk from-image $image --name moves | id); vx disk wait "$disk" > /dev/null
fi
for n in $(seq "$times"); do
  # With TURNS the two builds in /tmp/ferry-0 and /tmp/ferry-1 take turns, on both servers.
  name=shop$n; [ -z "${TURNS:-}" ] || sudo install -m 755 "/tmp/ferry-$((n % 2))" /usr/local/bin/ferry
  if [ "$role" = old ]; then
    copy=$(vx --json disk copy "$disk" --name $name | id); vx disk wait "$copy" > /dev/null; talk=$(cat talk.py)
    if [ $kind = load ]; then
      machine=$(vx --json machine create "$copy" --name $name --cpus 2 --memory 2G --net eth0="$net":10.64.7.$((n + 1)) --env TALK="$talk" -- bash -c "$(printf '%s\n' '[ -e /booted ] || { touch /booted; sync; exec sleep 999; } # the first start is only there to be made ready' 'command -v python3 || (apt-get update; apt-get install -y python3) > /dev/null 2>&1; python3 -u -c "$TALK" serve 198.51.100.2 &' "$(cat ../postgres.sh)")" | id)
    else machine=$(vx --json machine create "$copy" --name $name --memory 512M --net eth0="$net":10.64.7.$((n + 1)) -- python3 -u -c "$talk" serve 198.51.100.2 | id); fi
    vx machine wait "$machine" running > /dev/null; sleep 4; ferry ready $name --grace 5 > /dev/null 2>&1; P=("$(public "$machine" 7000)" "$(public "$machine" 7001)" "$(public "$machine" 5432)"); [ $kind != load ] || { ready "$machine"; world python3 db.py 198.51.100.1 "${P[2]}" wait; }
    opens "${P[0]}"; opens "${P[1]}"
    code=$(heard 10.99.0.2 code$n)
    sudo ip netns exec world env PATIENCE=$PATIENCE python3 talk.py ask 198.51.100.1 $seconds "${P[@]:0:2}" > /tmp/talked 2>&1 & asks=$!
    [ $kind != load ] || { sudo ip netns exec world env PATIENCE=$PATIENCE python3 db.py 198.51.100.1 "${P[2]}" $seconds 8 > /tmp/db 2>&1 & writes=$!; }; sleep 8
    free; ferry move $name "$other#${code#*#}" --port 41642 > /tmp/move 2>&1 || { cat /tmp/move; must false "ferry move"; }; [ $kind != alone ] || ferry moves --end $name > /dev/null 2>&1
    sleep 1; ferry moves > /tmp/moves; [ $kind = alone ] || sed -n 2,4p /tmp/moves; wait $asks; grep -E 'open,|a new conn' /tmp/talked; [ $kind != load ] || { wait $writes; wrote=$?; tail -1 /tmp/db; must [ "$wrote" = 0 ]; }
    # `alone` is there to show what the forwarding is for: without it every one has to break.
    if [ $kind = alone ]; then must grep -q '^chat *20 open, 20 broke' /tmp/talked; must grep -q '^bulk *3 open, 3 broke' /tmp/talked; must grep -q '^outward *1 open, 1 broke' /tmp/talked
    else must grep -q '^chat *20 open, 0 broke' /tmp/talked; must grep -q '^bulk *3 open, 0 broke' /tmp/talked; must grep -q '^outward *1 open, 0 broke' /tmp/talked; must grep -q 'old address: ok' /tmp/talked; fi
    held=$(cat /tmp/move /tmp/moves | sed -nE 's/.*held still for ([0-9.]+) s.*/\1/p' | head -1); [ $kind = alone ] || [ -n "${proved:-}" ] || must awk "BEGIN { exit !(${held:-99} < 2) }"
    words 240s 60 | grep -E 'round|held|slowed|it is|its|new server' | tail -14; tell over$n; there=$(heard 10.99.0.2 there$n)
    echo "MOVES | $kind | $cpu to $there | $(ping -c 5 -i .2 10.99.0.2 | sed -n 's/.*= [0-9.]*\/\([0-9.]*\)\/.*/\1/p') ms apart | held still for ${held:-?} s | $(grep -oE '[0-9]+ broke|longest wait [0-9.]+ s' /tmp/talked | paste -sd' ' -) | $([ $kind != load ] || tail -1 /tmp/db)"
    ferry moves --end $name > /dev/null 2>&1; keep; tell ended$n; gone $name; heard 10.99.0.2 cleaned$n > /dev/null
  else
    receives code$n; heard 10.99.0.1 over$n > /dev/null; ferry moves | sed -n "s/^  the handover here/THERE | $name/p"; m=$(which $name); echo "guest and host: $(timeout 20 vx machine exec "$m" -- date +%s.%N | cut -c1-14) $(date +%s.%N | cut -c1-14)"
    [ $kind != load ] || vx machine exec "$m" -- bash -c "$(cat ../check-postgres.sh)" 2>&1 | sed 's/^/db inside: /' | tee /tmp/inside
    [ $kind != load ] || { for w in 'sums agree' 'clients at work: 8' 'tables and indexes whole' 'bad words in the log: 0'; do must grep -q "$w" /tmp/inside; done; }
    [ -z "${proved:-}" ] || must [ "$(sudo sh -c "grep -l 'proved: the memory and 1 disk came byte for byte' /var/lib/ferry/moves/*.log" | wc -l)" = "$n" ]
    must [ "$(phase $name)" = running ]; tell there$n "$cpu"; heard 10.99.0.1 ended$n > /dev/null; sleep 2; words 300s 12; ferry moves; gone $name; keep; tell cleaned$n
  fi
done
echo "MOVES done, $fails wrong"; [ $fails = 0 ]
