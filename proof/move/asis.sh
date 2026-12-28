#!/usr/bin/env bash
# ferry move of machines that were never made ready (`ferry ready`), between whatever processors two computers happen to have.
#   asis.sh old|new TIMES       on two computers (both.sh)
# In each machine Postgres is at full work, beside a program that uses all that its processor was shown to have (uses.c). Outside
# are 24 connections (talk.py) and 8 clients that write (db.py). One of two things has to happen, and nothing else:
#   it moves as it is: no connection breaks, no confirmed write is lost, and every feature still works on the other processor;
#   it is refused before anything of it was copied: it runs on where it is, nothing is left of the try on either side, and the
#   answer says what helps. When that is `ferry ready`, it has to move after that, by the same words.
# What has to happen is not taken from ferry: another maker has to be refused, and so has a processor without a feature that the
# old one has; the same processor has to be taken. Between those either is right.
set -uo pipefail; cd "$(dirname "$0")" || exit; role=$1 times=$2; . ./both.sh; fails=0; name=none
must() { "$@" > /dev/null 2>&1 || { fails=$((fails + 1)); echo "WRONG | $name | not so: $*"; }; }
# The features that a machine is shown and that programs choose their ways by, as Linux names them.
flags() { grep -m1 '^flags' /proc/cpuinfo | tr ' ' '\n' | grep -E '^(avx|sse|ssse|amx|aes|vaes|sha_ni|gfni|vpclmul|pclmul|bmi|adx|fma|f16c|movbe|abm|clwb|clzero|rdpid|pku|pcid|invpcid|erms|fsrm|serialize)' | sort | paste -sd' ' -; }
vendor() { grep -m1 vendor_id /proc/cpuinfo | awk '{print $3}'; }
inside() { timeout 30 vx machine exec "$1" -- bash -c "$2" < /dev/null 2> /dev/null; }
# All that a move makes in a cluster and may not leave there.
traces() { for of in machine disk point; do vx --json $of list | jq -c '[.. | objects | select(.labels?.ferry? // "" | startswith("move-")) | .id]'; done | tr -d '[]\n'; }
tell cpu.$role "$(vendor)|$(flags)|$cpu"; mine=$(cat "$share/cpu.$role"); [ $role = old ] && it=10.99.0.2 other_=new || { it=10.99.0.1 other_=old; }; theirs=$(heard $it cpu.$other_)
ferry processor > "/tmp/processor.$role.json"
if [ $role = old ]; then from=$mine to=$theirs; else from=$theirs to=$mine; fi
lacking=$(comm -23 <(cut -d'|' -f2 <<< "$from" | tr ' ' '\n' | sort) <(cut -d'|' -f2 <<< "$to" | tr ' ' '\n' | sort) | paste -sd' ' -)
if [ "${from%%|*}" != "${to%%|*}" ] || [ -n "$lacking" ]; then due=refused; elif [ "$from" = "$to" ]; then due=moves; else due=either; fi
echo "PAIR | ${from##*|} to ${to##*|} | not there: ${lacking:-nothing} | due: $due"
clients() { # clients SECONDS: starts them, and `done_` waits for them
  sudo ip netns exec world env PATIENCE=30 python3 talk.py ask 198.51.100.1 "$1" "${P[@]:0:2}" > /tmp/talked 2>&1 & asks=$!
  sudo ip netns exec world env PATIENCE=30 python3 db.py 198.51.100.1 "${P[2]}" "$1" 8 > /tmp/db 2>&1 & writes=$!; sleep 8; }
done_() { wait $asks; wait $writes; must [ $? = 0 ]; must grep -q '^chat *20 open, 0 broke' /tmp/talked; must grep -q '^bulk *3 open, 0 broke' /tmp/talked; must grep -q '^outward *1 open, 0 broke' /tmp/talked
  told="$(grep -oE '[0-9]+ open, [0-9]+ broke|longest wait [0-9.]+ s' /tmp/talked | paste -sd' ' -) | $(tail -1 /tmp/db)"; }
if [ $role = old ]; then
  gcc -O1 -static -o /tmp/uses uses.c || exit 1
  net=$(vx --json network create --name moves --range 10.64.7.0/24 | id); disk=$(vx --json disk from-image docker.io/library/postgres:17 --name moves | id); vx disk wait "$disk" > /dev/null
fi
for n in $(seq "$times"); do
  name=shop$n
  if [ $role = old ]; then
    copy=$(vx --json disk copy "$disk" --name $name | id); vx disk wait "$copy" > /dev/null; talk=$(cat talk.py)
    machine=$(vx --json machine create "$copy" --name $name --cpus 2 --memory 2G --net eth0="$net":10.64.7.$((n + 1)) --env TALK="$talk" -- bash -c "$(printf '%s\n' '(until [ -e /uses.all ]; do sleep .2; done; exec /uses /dev/shm/uses) &' 'command -v python3 || (apt-get update; apt-get install -y python3) > /dev/null 2>&1; python3 -u -c "$TALK" serve 198.51.100.2 &' "$(cat ../postgres.sh)")" | id)
    vx machine wait "$machine" running > /dev/null; ready "$machine"
    base64 -w 60000 /tmp/uses | while read -r part; do vx machine exec "$machine" -- bash -c "echo $part | base64 -d >> /uses" < /dev/null; done; must [ "$(inside "$machine" 'chmod +x /uses; touch /uses.all; sleep 2; md5sum < /uses')" = "$(md5sum < /tmp/uses)" ]
    P=("$(public "$machine" 7000)" "$(public "$machine" 7001)" "$(public "$machine" 5432)"); world python3 db.py 198.51.100.1 "${P[2]}" wait; opens "${P[0]}"; opens "${P[1]}"
    boot=$(inside "$machine" 'cat /proc/sys/kernel/random/boot_id'); echo "shown and used: $(inside "$machine" 'cat /dev/shm/uses')"
    code=$(heard $it code$n); clients 45; free; began=$(date +%s%N)
    if ferry move $name "$other#${code#*#}" --port 41642 > /tmp/move 2>&1; then did=moves; else did=refused; fi; took=$((($(date +%s%N) - began) / 1000000)); sleep 1; ferry moves > /tmp/moves
    looked=$(words 120s 60 | grep -oE 'held still for [0-9.]+ s to look' | tail -1); [ $due = either ] || must [ $did = $due ]
    held=$(cat /tmp/move /tmp/moves | sed -nE 's/.*held still for ([0-9.]+) s\..*/\1/p' | head -1)
    if [ $did = refused ]; then
      sed 's/^/  said: /' /tmp/move; must grep -q 'nothing of it was copied' /tmp/move; must [ "$(phase $name)" = running ]; must [ -z "$(traces | tr -d '"\n ,')" ]; keep; tell refused$n; must [ "$(heard $it nothing$n)" = "none|" ]
      done_; echo "AS IT IS | $cpu to ${theirs##*|} | refused after $took ms, $looked | $told"
      must [ "$(inside "$machine" 'cat /proc/sys/kernel/random/boot_id')" = "$boot" ]; must grep -q 'wrong: nothing' <<< "$(inside "$machine" 'cat /dev/shm/uses')"
      if grep -q 'Make it ready first' /tmp/move; then
        ferry ready $name --grace 5 > /dev/null 2>&1; ready "$machine"; world python3 db.py 198.51.100.1 "${P[2]}" wait; opens "${P[0]}"; opens "${P[1]}"; clients 45; free
        if ferry move $name "$other#${code#*#}" --port 41642 > /tmp/move 2>&1; then did=moves; else must false "it moves once it is ready"; fi; sed -n 1,3p /tmp/move | cut -c1-200; sleep 1; ferry moves > /tmp/moves
        held=$(cat /tmp/move /tmp/moves | sed -nE 's/.*held still for ([0-9.]+) s\..*/\1/p' | head -1); done_; echo "MADE READY | $cpu to ${theirs##*|} | $did, held still for ${held:-?} s | $told"
      fi
    else grep 'can move as it is' /tmp/move; tell moved$n; done_; echo "AS IT IS | $cpu to ${theirs##*|} | moved, held still for ${held:-?} s, $looked | $told"; fi
    [ $did = refused ] && tell over$n none || tell over$n here; heard $it there$n > /dev/null
    ferry moves --end $name > /dev/null 2>&1; keep; tell ended$n; heard $it cleaned$n > /dev/null; gone $name
  else
    receives code$n; for _ in $(seq 4000); do curl -fsS -m 3 http://$it:8000/refused$n > /dev/null 2>&1 && { tell nothing$n "$(phase $name)|$(traces | tr -d '"\n ,')"; break; }; curl -fsS -m 3 http://$it:8000/moved$n > /dev/null 2>&1 && break; sleep .3; done
    if [ "$(heard $it over$n)" = here ]; then
      m=$(which $name); must [ "$(phase $name)" = running ]; must [ -n "$(traces | tr -d '"\n ,')" ]; ferry moves | sed -n "s/^  the handover here/THERE | $name/p"
      before=$(inside "$m" 'cat /dev/shm/uses'); inside "$m" "$(cat ../check-postgres.sh)" 2>&1 | sed 's/^/db inside: /' | tee /tmp/inside; for w in 'sums agree' 'clients at work: 8' 'tables and indexes whole' 'bad words in the log: 0'; do must grep -q "$w" /tmp/inside; done
      after=$(inside "$m" 'cat /dev/shm/uses'); echo "after the move: $after"; of() { sed -nE 's/^used ([0-9]+) times.*/\1/p' <<< "$1"; }
      must grep -q 'wrong: nothing' <<< "$after"; must [ "$(of "$after")" -gt "$(of "$before")" ]; must [ -z "$(inside "$m" 'dmesg | grep -iE "unchecked MSR|general protection|BUG:|soft lockup|trap invalid opcode|segfault"')" ]
      inside "$m" 'dmesg | tail -5'
    fi
    tell there$n; heard $it ended$n > /dev/null; sleep 2; ferry moves; sudo systemctl stop 'ferry-move-*' 2> /dev/null; for d in $(ip -br link | grep -oE '^ferryt?[0-9a-f]{8}'); do sudo ip link del "$d" 2> /dev/null; done; gone $name; keep; tell cleaned$n
  fi
done
echo "AS IT IS done, $fails wrong"; [ $fails = 0 ]
