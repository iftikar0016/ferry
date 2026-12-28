#!/usr/bin/env bash
# A move in which ferry is killed, or its line is cut, at one step after the other: exactly one machine has to go on, and no
# write that Postgres has confirmed to a client outside may be lost.
#   trials.sh old|new PART OF      on two computers as in move.sh; goes through every OFth trial from the PARTth on
# And more: the new server does not answer once the machine is given away, and somebody takes it back; the old one says nothing
# then, and somebody lets it go on at the new one; somebody resumes the old one after it has moved, which nobody may notice; and
# the old server loses the line, the packet programs and the service, as after a restart, or the line alone, and gets them again
# from its records.
set -uo pipefail
cd "$(dirname "$0")"; role=$1 part=$2 of=$3; . ./both.sh; export FERRY_TRIAL=/run/ferry-trial; fails=0
steps=(old-begun old-looks old-asked old-offered old-copied old-holds old-paused old-sent old-given old-gone old-told old-runs new-offered new-made new-placed new-came new-settled new-ready new-told new-resumed new-runs)
# From these steps on the machine is given away. A ferry killed there leaves it at the new server, and before at the old one.
after="^(old-gone|old-told|old-runs|new-told|new-resumed|new-runs) (kill|cut 8)$"
trials=(); for s in "${steps[@]}"; do trials+=("$s kill" "$s cut 8"); done; trials+=("none" "old-gone cut 45 taken-back" "none resumed" "old-gone cut 25 taken-over" "none restarted" "none line-lost")
settled() { for _ in $(seq "$1"); do ! ferry moves 2> /dev/null | grep -qvE '^  |^No machine|runs on the new|runs here' && return; sleep .5; done; }
if [ "$role" = old ]; then
  net=$(vx --json network create --name moves --range 10.64.7.0/24 | id); disk=$(vx --json disk from-image docker.io/library/postgres:17 --name db | id); vx disk wait "$disk"
fi
for ((t = part - 1; t < ${#trials[@]}; t += of)); do
  trial=${trials[t]} name=t$t; sudo rm -f /run/ferry-trial
  if [ "$role" = old ]; then
    copy=$(vx --json disk copy "$disk" --name $name | id); vx disk wait "$copy" > /dev/null
    machine=$(vx --json machine create "$copy" --name $name --memory 1G --net eth0="$net":10.64.7.$((t + 2)) -- bash -c "$(printf '%s\n' '[ -e /booted ] || { touch /booted; sync; exec sleep 999; } # the first start is only there to be made ready' "$(cat ../postgres-small.sh)")" | id); vx machine wait "$machine" running > /dev/null; sleep 3; ferry ready $name --grace 3 > /dev/null 2>&1
    ready "$machine"; p=$(public "$machine" 5432); world python3 db.py 198.51.100.1 "$p" wait
    code=$(heard 10.99.0.2 code$t); [[ $trial = old* ]] && echo "$trial" | sudo tee /run/ferry-trial > /dev/null
    sudo ip netns exec world env PATIENCE=45 python3 db.py 198.51.100.1 "$p" "${SECS:-40}" 4 > /tmp/db 2>&1 & asks=$!; sleep 4
    free; ferry move $name "$other#${code#*#}" --port 41642 > /tmp/move 2>&1 & moving=$!
    case "$trial" in *taken-back) for _ in $(seq 100); do ferry moves 2> /dev/null | grep -q 'does not answer' && break; sleep .5; done; ferry moves --take-back $name > /dev/null 2>&1;; esac; wait $moving
    case "$trial" in *resumed) sleep 5; vx machine resume "$machine" --wait > /dev/null 2>&1; sleep 5; sudo ip netns exec world timeout 5 bash -c "echo > /dev/tcp/198.51.100.1/$p" 2> /dev/null && echo "a new connection: ok";;
      *restarted|*line-lost) sleep 5; u=$(basename /etc/systemd/system/ferry-move-*.service); sudo systemctl stop "$u"; for d in $(ip -br link | grep -oE '^ferryt?[0-9a-f]{8}'); do sudo ip link del "$d"; done; [[ $trial = *line-lost ]] || sudo sh -c 'rm -rf /sys/fs/bpf/ferry*'; sleep 3; sudo systemctl start "$u"; echo "restarted: $(systemctl is-enabled "$u")";; esac; wait $asks; good=$?; settled 60; tell ended$t; there=$(heard 10.99.0.2 phase$t); here=$(phase $name)
    ferry moves > /tmp/moves 2>&1; case "$here/$there" in running/none) where="stays at the old server"; [[ $trial =~ $after || $trial = none* ]] && good=1;; paused/running) where="runs at the new server"; [[ $trial = *kill && ! $trial =~ $after || $trial = *resumed ]] && good=1;; running/running) where="both awake, on purpose"; [[ $trial = *resumed ]] || good=1;; *) where="WRONG: old $here, new $there"; good=1;; esac
    [ $good = 0 ] && word=OK || { word=WRONG; fails=$((fails + 1)); }; echo "$word | $trial | $where | $(tail -1 /tmp/db)"
    [ $word = OK ] || { sed 's/^/  said: /' /tmp/move /tmp/moves | tail -12; sudo journalctl -u 'ferry-move-*' --since '-3min' --no-pager -o cat | tail -40 | sed 's/^/  old: /'; }
    ferry moves --end $name > /dev/null 2>&1; tell done$t; heard 10.99.0.2 cleaned$t > /dev/null
    gone $name; keep
  else
    [[ $trial = new* ]] && echo "$trial" | sudo tee /run/ferry-trial > /dev/null; receives code$t
    case "$trial" in *taken-over) for _ in $(seq 600); do ferry moves | grep -q 'held still' && break; sleep .3; done; sleep 8; ferry moves --take-over $name;; esac; heard 10.99.0.1 ended$t > /dev/null; settled 60; tell phase$t "$(phase $name)"; heard 10.99.0.1 done$t > /dev/null
    gone $name
    sleep 1; left=$(ferry moves); [[ $left = No\ machine* ]] || echo "left: $left"
    sudo systemctl stop 'ferry-move-*' 2> /dev/null; for d in $(ip -br link | grep -oE '^ferryt?[0-9a-f]{8}'); do sudo ip link del "$d" 2> /dev/null; done; keep; tell cleaned$t
  fi
done
[ "$role" = new ] || { echo "MOVES done, $fails wrong"; [ $fails = 0 ]; }
