#!/usr/bin/env bash
# `onward` (WEAK.md) on two servers: a machine comes to the second one, and is asked to move on before the program that brought it has
# noted that it runs. It may not go before that. Then that program is killed and started again, before the machine leaves and after.
#   onward.sh old|new      on two computers as in proof/move/both.sh. It goes on to the first server, whose old copy is removed for that
set -uo pipefail; cd "$(dirname "$0")/../move" || exit; role=$1; . ./both.sh; export FERRY_TRIAL=/run/ferry-trial; name=onward bad=0
wrong() { bad=1; echo "WRONG | onward | $*"; }
if [ "$role" = old ]; then
  net=$(vx --json network list | jq -r '[.. | objects | select(.name? == "moves") | .id][0] // empty'); [ -n "$net" ] || net=$(vx --json network create --name moves --range 10.64.7.0/24 | id)
  disk=$(vx --json disk from-image docker.io/library/python:3.13-alpine --name $name | id); vx disk wait "$disk" > /dev/null; machine=$(vx --json machine create "$disk" --name $name --memory 512M --net eth0="$net":10.64.7.99 -- python3 -u -c "$(cat ../model/counts.py)" | id); vx machine wait "$machine" running > /dev/null; sleep 4; ferry ready $name --grace 3 > /dev/null 2>&1; sleep 3
  code=$(heard 10.99.0.2 first); free; ferry move $name "$other#${code#*#}" --port 41642 > /tmp/first 2>&1 & moving=$!
  heard 10.99.0.2 there > /dev/null; step=$(heard 10.99.0.2 step); echo "ONWARD | it runs at the second server, whose record says: $step"; [ "$step" = "go, running in virtax" ] || wrong "NOT TESTED: this was not the moment"
  vx machine stop "$machine" --force --wait > /dev/null 2>&1; vx machine remove "$machine" --disks all > /dev/null 2>&1
  (ferry receive --at 10.99.0.1 > /tmp/back 2> /tmp/receive) & for _ in $(seq 100); do [ -s /tmp/back ] && break; sleep .1; done; tell back "$(sed "s/.*'\(.*\)'/\1/" /tmp/back)"
  said=$(heard 10.99.0.2 refused); echo "ONWARD | moved on too soon: $said"; [[ $said = *'only just come here'* ]] || wrong "it was not refused"
  said=$(heard 10.99.0.2 waits); echo "ONWARD | asked again, after 8 s: $said"; [ "$said" = "running, 0 moves from here" ] || wrong "it did not wait"
  said=$(heard 10.99.0.2 moved); echo "ONWARD | when it was noted: $said"; [[ $said = *mch_* ]] || wrong "it did not move on"
  sleep 2; here=$(phase $name); there=$(heard 10.99.0.2 again); echo "ONWARD | first server: $here | second server, after its first program was killed and started again: $there"
  case "$here/$there" in
    running/paused) echo "right | onward | it runs at the first server alone, and the copy on the second one stays held still";;
    running/running) wrong "the machine runs on both. The copy on the second one is muted by the rules of the second move";;
    *) wrong "the machine did not go back to the first server";;
  esac
  tail -3 /tmp/first; tell all; kill $moving 2> /dev/null; gone $name
else
  echo "new-resumed run sleep 150" | sudo tee /run/ferry-trial > /dev/null; receives first; for _ in $(seq 1200); do [ -e /run/ferry-trial ] || break; sleep .1; done; sleep 1
  one=$(sudo sh -c 'ls -t /var/lib/ferry/moves/*.json | head -1'); number=$(basename "$one" .json); tell step "$(sudo jq -r .step "$one"), $(phase $name) in virtax"; tell there; code=$(heard 10.99.0.1 back)
  kills() { sudo pkill -9 -f "ferry __move $((16#$number))"; }
  timeout 60 ferry move $name "$code" > /tmp/onward 2>&1; tell refused "$(tail -1 /tmp/onward | cut -c1-200)"
  timeout 100 ferry move $name "$code" > /tmp/onward 2>&1 & onward=$!; sleep 8; tell waits "$(phase $name), $(sudo sh -c 'cat /var/lib/ferry/moves/*.json' | jq -r 'select(.old) | .number' | wc -l) moves from here"
  kills; wait $onward; tell moved "$(tail -1 /tmp/onward | cut -c1-200)"; echo "before the second kill: $(phase $name), $(sudo jq -r .step "$one")"; kills; sleep 6
  tell again "$(phase $name)"; words 200s 40; heard 10.99.0.1 all > /dev/null; gone $name
fi
echo "ONWARD done"; [ $bad = 0 ]
