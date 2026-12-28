#!/usr/bin/env bash
# A machine behind a front moves, and at one step after the other ferry is killed on the front, the old or the new server, or one
# of the lines between them is cut. Exactly one machine has to go on, no connection by the front may break, and no write that
# Postgres has confirmed may be lost. Where the machine has moved, ferry has to say in the end that the old server can be switched
# off, and never before that is true: from that moment on the old one is cut off from everything, and all has to go on.
#   trials.sh front|old|new PART OF      on three computers (three.sh); goes through every OFth trial from the PARTth on
# And more: the front is started anew and has to lay everything again; the front is off when the move is to begin, and nothing may
# move; the front hears nothing for long once the machine is given away; the old server is started anew after the move, or the new one
# loses its lines; somebody lets the old machine go on beside the new one, which nobody may notice; somebody takes the machine back while the new server says nothing.
set -uo pipefail; cd "$(dirname "$0")" || exit; . ./three.sh "$1"; part=$2 of=$3 fails=0; [ $me = front ] || . ~/virtax/env
export FERRY_TRIAL=/run/ferry-trial; D=203.0.113.1
before="old-led new-key new-reaches old-offered old-copied old-holds old-paused old-sent new-placed new-came new-settled new-ready old-given"
after="old-gone old-told old-runs new-told new-resumed new-runs new-here front-here front-written front-sends"
trials=(); for s in $before $after; do trials+=("$s kill" "$s cut 8"); done
trials+=("none" "none front-anew" "none front-off" "none front-deaf" "none old-anew" "none new-lines" "none resumed" "old-gone cut 45 taken-back" "front-asked kill")
swept_() { swept; sudo rm -f /run/ferry-trial; }
anew() { local u; for u in $(cd /etc/systemd/system && ls -d ferry-*.service 2> /dev/null); do sudo systemctl stop "$u"; done; for d in $(ip -br link | grep -oE '^ferry[a-z]?[0-9a-f]{8}'); do sudo ip link del "$d" 2> /dev/null; done; [ "${2:-}" = lines ] || sudo sh -c 'rm -rf /sys/fs/bpf/ferry*'; sleep "${1:-2}"; for u in $(cd /etc/systemd/system && ls -d ferry-*.service 2> /dev/null); do sudo systemctl start "$u"; done; }
if [ $me = old ]; then net=$(vx --json network create --name moves --range 10.64.7.0/24 | id); disk=$(vx --json disk from-image docker.io/library/postgres:17 --name db | id); vx disk wait "$disk" > /dev/null; fi
for ((t = part - 1; t < ${#trials[@]}; t += of)); do
  trial=${trials[t]} name=t$t; step=${trial%% *}; [ "$step" = none ] || [ "${step%%-*}" != $me ] || sed 's/ taken-back//' <<< "$trial" | sudo tee /run/ferry-trial > /dev/null
  stays=no; { [[ " $before " = *" $step "* && $trial = *kill ]] || [[ $trial = *front-off || $trial = *taken-back ]]; } && stays=yes; [[ " $before " = *" $step "* && $trial = *cut* ]] && stays=either
  case $me in
  old)
    copy=$(vx --json disk copy "$disk" --name $name | id); vx disk wait "$copy" > /dev/null
    machine=$(vx --json machine create "$copy" --name $name --memory 1G --net eth0="$net":10.64.7.$((t + 2)) -- bash -c "$(printf '%s\n' '[ -e /booted ] || { touch /booted; sync; exec sleep 999; } # the first start is only there to be made ready' "$(cat ../postgres-small.sh)")" | id); vx machine wait "$machine" running > /dev/null; sleep 3; ferry ready $name --grace 3 > /dev/null 2>&1; ready "$machine"
    ferry behind $name "$(heard $F code$t)" --open 5432 > /tmp/behind 2>&1 || { cat /tmp/behind; echo "WRONG | $trial | not behind the front"; }; tell open$t; heard $F clients$t > /dev/null; sleep 4
    ferry move $name "$(heard $N invites$t)" > /tmp/move 2>&1 & moving=$!
    case $trial in *taken-back) for _ in $(seq 100); do grep -q 'does not answer' <<< "$(ferry moves 2> /dev/null)" && break; sleep .5; done; ferry moves --take-back $name > /dev/null 2>&1;; esac; wait $moving; good=0
    case $trial in *old-anew) sleep 1; anew;; *resumed) sleep 2; vx machine resume "$machine" --wait > /dev/null 2>&1; tell resumed$t "$(ip -4 -o addr show | awk '/ferrys/ { print $4 }' | cut -d/ -f1)"; sleep 22;; esac; tell moved$t; heard $N settled$t > /dev/null; here=$(phase $name) there=$(heard $N phase$t); off=
    case "$here/$there" in running/none) where="stays at the old server"; [ $stays = no ] && good=1;; paused/running|running/running) where="runs at the new server"; [ $stays = yes ] && good=1; [[ $trial = *resumed ]] && awake=running || awake=paused; [ $here = $awake ] || good=1
        # From when on may it be switched off? Never before the front sends to the new one, whatever ferry says.
        ferry moves --off $name > /tmp/off 2>&1 & offs=$!; [[ $trial != *front-deaf ]] || { sleep 12; if [ ! -d /proc/$offs ] || grep -q 'can be switched off' /tmp/off; then good=1; echo "it said so while the front was deaf"; fi; grep -q 'the front' /tmp/off || { good=1; echo "it does not say what is missing"; }; tell deaf$t; }
        for _ in $(seq 900); do [ -d /proc/$offs ] || break; sleep .1; done; grep -q 'can be switched off now' /tmp/off || { good=1; sed 's/^/  off: /' /tmp/off; }; [ "$(phase $name)" = stopped ] || good=1; severed line-old; severed move; off=", then without the old one";;
      *) where="WRONG: old $here, new $there"; good=1;; esac
    [ ! -e /run/ferry-trial ] || { good=1; echo "the trial never happened"; }
    tell off$t; said=$(heard $F said$t); [ "${said%%|*}" = 0 ] || good=1; [ $good = 0 ] && word=OK || { word=WRONG; fails=$((fails + 1)); }; echo "$word | $trial | $where$off | ${said#*|}"
    [ $word = OK ] || { sed 's/^/  move: /' /tmp/move | tail -8; sudo journalctl -u 'ferry-*' --since '-4min' --no-pager -o cat | grep -vE 'Started|Starting|Deactivated|Consumed' | tail -30 | sed 's/^/  old: /'; }; tell word$t $word
    gone $name; swept_; heard $N clean$t > /dev/null; severed line-old; severed move; way line-old; way move; tell clean$t;;
  front)
    [ $t = $((part - 1)) ] || heard $O clean$((t - of)) > /dev/null; ferry front --at $FRONT --card out0 2> /tmp/front | sed "s/.*'\(.*\)'.*/\1/" > /tmp/code; tell code$t "$(cat /tmp/code)"; heard $O open$t > /dev/null
    rm -f /tmp/enough; world env PATIENCE=60 UNTIL=/tmp/enough python3 ../move/db.py $D 5432 400 4 > /tmp/db 2>&1 & writes=$!; tell clients$t
    case $trial in
      *front-anew) heard $O moved$t > /dev/null; anew 3;; *front-off) sudo systemctl stop ferry-front; sleep 1; severed line-old; severed line-new; heard $O moved$t > /dev/null; way line-old; way line-new; sudo systemctl start ferry-front;;
      *front-deaf) heard $N came$t > /dev/null; sudo nft add table inet deaf; sudo nft 'add chain inet deaf in { type filter hook input priority 0; }'; sudo nft add rule inet deaf in tcp dport 7701 drop; heard $O deaf$t > /dev/null; sudo nft delete table inet deaf;; esac
    # What the woken old machine says must not even arrive here. It does have something to say: the answer to a long question.
    case $trial in *resumed) world python3 long.py $D 5432 22 > /tmp/long 2>&1 & longs=$!; from=$(heard $O resumed$t); date +%T.%N; sudo timeout 20 tcpdump -X -s 160 -lni "$(ip -br link | grep -oE '^ferryf[0-9a-f]{8}')" "src $from and udp port 6083 and udp[28:2] = 0x0800" > /tmp/old 2> /tmp/old.err; heardold=; wait $longs; long=$?; cat /tmp/long; [ $long = 0 ] && grep -q 'listening on' /tmp/old.err && [ ! -s /tmp/old ] || { heardold=1; echo "the old machine is heard here: $(grep -c '^[0-9:.]* IP' /tmp/old) packets"; head -24 /tmp/old; cat /tmp/old.err; };; *) heardold=;; esac
    heard $O off$t > /dev/null; sleep 12; touch /tmp/enough; wait $writes; well=$?; [ -z "$heardold" ] || well=1; tell said$t "$well|$(tail -1 /tmp/db)"
    [ "$(heard $O word$t)" = OK ] || sudo journalctl -u 'ferry-*' --since '-4min' --no-pager -o cat | grep -vE 'Started|Starting|Deactivated|Consumed' | tail -20 | sed 's/^/  front: /'; swept_;;
  new)
    [ $t = $((part - 1)) ] || heard $O clean$((t - of)) > /dev/null; rm -f /tmp/code; (ferry receive --at $NEW:7601 --port 7600 > /tmp/code 2> /tmp/receive) & for _ in $(seq 100); do [ -s /tmp/code ] && break; sleep .1; done; tell invites$t "$(sed "s/.*'\(.*\)'/\1/" /tmp/code)"
    case $trial in *front-deaf) for _ in $(seq 6000); do [ "$(phase $name)" = none ] || break; sleep .1; done; tell came$t yes;; esac
    heard $O moved$t > /dev/null; case $trial in *new-lines) sleep 1; anew 2 lines;; esac
    for _ in $(seq 120); do ! grep -qvE '^  |^No machine|runs here|nothing at its old' <<< "$(ferry moves 2> /dev/null)" && break; sleep .5; done; tell phase$t "$(phase $name)"; tell settled$t
    [ "$(heard $O word$t)" = OK ] || sudo journalctl -u 'ferry-*' --since '-4min' --no-pager -o cat | grep -vE 'Started|Starting|Deactivated|Consumed' | tail -30 | sed 's/^/  new: /'
    gone $name; swept_; tell clean$t;;
  esac
done
if [ $me = old ]; then echo "FRONT TRIALS done, $fails wrong"; tell all $fails; else heard $O all > /dev/null; fi; sleep 10; [ $fails = 0 ]
