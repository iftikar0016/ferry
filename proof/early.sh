#!/usr/bin/env bash
# A machine that runs before all of it has arrived (`ferry land --early`), and what must never happen meanwhile: that virtax
# captures, hibernates or moves it; that it goes on wrongly when the connection is lost; that anything of it is left.
#
#   proof/early.sh [MBIT]       in a cluster of one worker, such as proof/cluster.sh makes, with its key in the environment
set -uo pipefail
here=$(cd "$(dirname "$0")" && pwd) mbit=${1:-60} place=/tmp/early bad=0
export FERRY_STEPS=1
id() { jq -r '.id'; }
of() { vx --json machine list | jq -r --arg name "$1" '[.. | objects | select(.name? == $name) | .id][0] // empty'; }
inside() { timeout "${3:-30}" vx machine exec "$1" -- sh -c "$2" 2>&1 < /dev/null; }
fine() { echo "  well: $*"; }
wrong() { echo "  WRONG: $*"; bad=$((bad + 1)); }
whole() {
  local said; said=$(inside "$1" "$(cat "$here/check.sh")" 60)
  if [ "$(awk 'NR==1{print $1}' <<<"$said")" = "$secret" ] && [ "$(awk 'NR==1{print $2}' <<<"$said")" -ge "$count" ] && [ "$(grep -o ': OK' <<<"$said" | wc -l)" = 2 ] && grep -q 'log whole' <<<"$said"
  then fine "$2 is whole: $(tr '\n' ' ' <<<"$said")"; else wrong "$2: $said"; fi
}
still_arriving() { kill -0 $landing 2> /dev/null && ! grep -q 'all of it is here' /tmp/said || { wrong "all of it was here already: too fast a line for this test"; return 1; }; }
nothing_left() {
  local left; left=$(vx --json machine list | jq -r '[.. | objects | select(.labels?.ferry? == "land") | .name] | join(" ")')
  left=$(tr ' ' '\n' <<<"$left" | grep -- '-empty$' | tr '\n' ' '); [ -z "$left" ] || { wrong "machines are left: $left"; [ -n "${told:-}" ] || { told=1; vx machine list | sed 's/^/    /'; sudo journalctl -u virtax-worker --since '-100s' --no-pager -o short-precise | sed 's/\x1b\[[0-9;]*m//g' | grep -vE 'virtax_network|granted a segment|raft' | cut -c1-420 | tail -70 | sed 's/^/    worker: /'; }; }
  mount | grep -q 'ferry on /run/ferry' && wrong "its file is still shown"
  pgrep -f __guard > /dev/null && wrong "its guard still waits"
  sudo dmesg | grep -iE 'virtax.*(warn|bug|oops)|kernel BUG|Oops|hung task' | tail -3 | grep . && wrong "the server's kernel complains"
  fine "looked for what is left"
}
# Starts a landing over the slow line and waits until the machine runs early.
start() { # NAME
  rm -f /tmp/cut /tmp/said; ferry land "$slow" --as "$1" --early --json > /tmp/done.json 2> /tmp/said < /dev/null & landing=$!
  for _ in $(seq 600); do grep -q 'runs already' /tmp/said && break; kill -0 $landing 2> /dev/null || break; sleep 0.1; done
  grep -q 'runs already' /tmp/said || { wrong "it did not run early: $(tr '\n' ' ' < /tmp/said)"; sudo pkill -INT -x ferry; sleep 5; sudo pkill -KILL -x ferry; tell; timeout 20 tail --pid=$landing -f /dev/null; return 1; }
  early=$(of "$1-empty"); grep 'runs already' /tmp/said | sed 's/^/  /'
}
# What virtax's own programs said in the last seconds.
tell() { sudo journalctl --since "-20s" --no-pager -o cat | sed 's/\x1b\[[0-9;]*m//g' | grep -vE '^[ 0-9,]*$|apparmor|sudo|pam_unix|(, 0){20}' | cut -c1-420 | tail -45 | sed 's/^/    | /'; sudo dmesg | grep -v apparmor | tail -8 | sed 's/^/    # /'; }
finish() { (sleep 300; sudo pkill -KILL -x ferry) & local late=$!; timeout 330 tail --pid=$landing -f /dev/null || { wrong "ferry does not end"; sudo cat /proc/$(pgrep -x ferry | head -1)/task/*/stack | head -40; tell; exit 1; }; wait $landing; code=$?; kill $late 2> /dev/null; }

net=$(vx --json network create --name early | id)
disk=$(vx --json disk from-image docker.io/library/alpine:3.22 --name early | id); vx disk wait "$disk"
machine=$(vx --json machine create "$disk" --name early --memory 512M --net eth0="$net" -- sh -c "MEM=96 $(cat "$here/witness.sh")" | id); vx machine wait "$machine" running
ferry ready early --grace 3; sleep 6
secret=$(inside "$machine" 'cut -d" " -f1 /dev/shm/count')
for _ in 1 2 3; do count=$(inside "$machine" 'cut -d" " -f2 /dev/shm/count'); said=$(ferry push early $place --yes --json 2> /dev/null); done
echo "pushed: $(jq -c 'del(.link)' <<<"$said")"; sudo chmod -R a+rX $place
link=$(jq -r .link <<<"$said") slow="http://127.0.0.1:7700#${link#*#}"
node "$here/slow.mjs" $place 7700 "$mbit" /tmp/cut & server=$!; trap 'kill $server 2> /dev/null' EXIT; sleep 1

echo "0. as it is today, over the same line"
ferry land "$slow" --as plain --json 2> /dev/null | tee /tmp/plain.json; whole "$(of plain)" "the one that waited for everything"

export FERRY_PROVE=1
echo "1. it runs early, and nothing can be taken of it before it is here"
if start one; then
  asked=$(date +%s%3N); for _ in $(seq 60); do said=$(inside "$early" 'cat /dev/shm/count; uname -n' 20); grep -q "$secret" <<<"$said" && break; sleep 0.25; done
  echo "  its first answer $(($(date +%s%3N) - asked)) ms after that: $(tr '\n' ' ' <<<"$said")"
  [ "$(inside "$early" 'cut -d" " -f1 /dev/shm/count')" = "$secret" ] && fine "it answers while it arrives" || { wrong "it does not answer while it arrives"; tell; }
  said=$(timeout 20 vx --json machine capture "$early" --name too-early 2>&1); point=$(id <<<"$said" 2> /dev/null)
  sleep 2; echo "  asked to capture, virtax says of the point: $(vx --json point list | jq -c --arg id "$point" '[.. | objects | select(.id? == $id)][0] | {phase, state, waiting, layers}' | cut -c1-300)"
  still_arriving
  finish; echo "  $(cat /tmp/done.json)"; grep -E 'here$|once$|still$|laid$|changed$|captured|kept|runs$' /tmp/said | sed 's/^/  /'; [ $code = 0 ] || wrong "it did not land: $(tail -4 /tmp/said | tr '\n' ' ')"
  whole "$(of one)" "the one that ran early"
  if timeout 60 vx point wait "$point" > /dev/null 2>&1; then
    # It was taken later, once ferry let it: then it must be whole.
    disk=$(vx --json disk copy "$(vx --json point get "$point" | jq -r '[.. | objects | select(.disk?) | .disk][0]')" --name from-early | id); vx disk wait "$disk" > /dev/null
    copy=$(vx --json machine create "$disk" --point "$point" --name from-early --net eth0="$net" | id); vx machine wait "$copy" running > /dev/null; sleep 3
    whole "$copy" "a machine started from the capture that was asked for too early"
  else fine "the capture asked for too early never became one"; fi
fi
nothing_left

unset FERRY_PROVE
for what in hibernate pause; do
  echo "1. asked to $what while it arrives"
  if start "$what"; then
    for _ in $(seq 60); do said=$(inside "$early" 'cat /dev/shm/count' 20); grep -q "$secret" <<<"$said" && break; sleep 0.25; done
    said=$(timeout 6 vx machine $what "$early" --wait 2>&1); did=$?; echo "  virtax says ($did): $(tr '\n' ' ' <<<"$said" | cut -c1-260)"; still_arriving
    [ $did != 0 ] && grep -q 'still arriving' <<<"$said" && fine "virtax is told that it still arrives" || wrong "virtax is not told that it still arrives"
    finish; echo "  $(cat /tmp/done.json) $(grep '^ferry' /tmp/said)"
    if [ $code = 0 ]; then whole "$(of "$what")" "the one asked to $what too early"; else
      vx --json point list | jq -c '[.. | objects | select(.id?) | {id, name, state}]' | cut -c1-300
      [ -z "$(of "$what")" ] && fine "ferry says it is not here, and it is not" || wrong "ferry says it is not here, but it is"
      grep -q 'somebody asked virtax' /tmp/said && fine "and why" || wrong "ferry does not say that somebody asked for it"; fi
  fi
  nothing_left
done

echo "2. the line is dead for 12 s and comes back"
if start two; then
  touch /tmp/cut; sleep 12; rm /tmp/cut; finish; echo "  $(cat /tmp/done.json)"
  [ $code = 0 ] && whole "$(of two)" "the one whose line was dead for a while" || wrong "it did not land: $(tail -3 /tmp/said | tr '\n' ' ')"
fi
nothing_left

echo "3. the connection is lost for good halfway"
if start three; then
  kill $server; wait $server 2> /dev/null; since=$SECONDS; finish
  [ $code != 0 ] && fine "refused after $((SECONDS - since)) s: $(grep '^ferry' /tmp/said)" || wrong "it claims to have landed"
  [ -z "$(of three)" ] || wrong "there is a machine called three"
fi
node "$here/slow.mjs" $place 7700 "$mbit" /tmp/cut & server=$!; sleep 1
nothing_left; whole "$(of one)" "its neighbour on the same worker"

echo "4. ferry is killed halfway"
if start four; then
  runs=$(pgrep -af __guard | awk '{print $NF; exit}'); [ -d "/proc/${runs:-none}" ] || wrong "no guard waits, or what it guards does not run"
  sudo pkill -KILL -x ferry; finish; sleep 5
  [ -d "/proc/${runs:-none}" ] && wrong "the machine it was bringing runs on without its memory" || fine "the machine it was bringing has ended with it"
  pgrep -f __guard > /dev/null && wrong "the guard has not ended"
  vx machine list | sed 's/^/  /'
  for left in $(vx --json machine list | jq -r '.. | objects | select(.name? == "four-empty") | .id'); do timeout 60 vx machine stop "$left" --force --wait > /dev/null 2>&1; vx machine remove "$left" > /dev/null 2>&1; done
  whole "$(of one)" "its neighbour on the same worker"
  start five && { finish; [ $code = 0 ] && whole "$(of five)" "the next landing after that" || wrong "the next does not land: $(tail -3 /tmp/said | tr '\n' ' ')"; }
fi
nothing_left

echo "5. all of it is here the moment it runs, from a folder of this computer"
for n in 1 2 3 4 5; do
  ferry land "$link" --as "at-once-$n" --early --json > /tmp/done.json 2> /tmp/said < /dev/null
  if [ $? = 0 ]; then echo "  $(cat /tmp/done.json)"; whole "$(of "at-once-$n")" "number $n"; else wrong "it did not land: $(tail -3 /tmp/said | tr '\n' ' ')"; fi
done
nothing_left
echo "$bad wrong"; [ "$bad" = 0 ]
