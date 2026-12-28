#!/usr/bin/env bash
# A machine behind a front moves from one virtax cluster to another over the internet, and then its old server is ended for good,
# while everybody who came by the front goes on.
#   front.sh front|old|new load TIMES       on three computers (three.sh)
# In the machine Postgres is at full work. By the front come 20 conversations and 3 downloads (talk.py), 8 clients that write
# (db.py), clients of Postgres that come and go (comers.py), questions over UDP (udp.py), and one long question to Postgres that is
# answered only once the old server is off (long.py). Two connections do need the old
# server: one that came to it directly and says nothing, and one that the machine opened itself. As long as they are there, ferry
# may not say that this server can be switched off.
set -uo pipefail; cd "$(dirname "$0")" || exit; . ./three.sh "$1"; times=$3 fails=0; [ $me = front ] || . ~/virtax/env
must() { "$@" > /dev/null 2>&1 || { fails=$((fails + 1)); echo "WRONG | $name | not so: $*"; }; }
seconds() { awk "BEGIN { printf \"%.1f\", ($(date +%s%N) - $1) / 1e9 }"; }
D=203.0.113.1 # where clients reach the front
if [ $me = front ]; then sudo apt-get install -y -qq python3-psycopg2 > /dev/null 2>&1; fi
if [ $me = old ]; then net=$(vx --json network create --name moves --range 10.64.7.0/24 | id); disk=$(vx --json disk from-image docker.io/library/postgres:17 --name moves | id); vx disk wait "$disk" > /dev/null; fi
for n in $(seq "$times"); do
  name=shop$n
  case $me in
  old)
    copy=$(vx --json disk copy "$disk" --name $name | id); vx disk wait "$copy" > /dev/null; talk=$(cat ../move/talk.py) udp=$(cat udp.py)
    machine=$(vx --json machine create "$copy" --name $name --cpus 2 --memory 2G --net eth0="$net":10.64.7.$((n + 1)) --env TALK="$talk" --env UDP="$udp" -- bash -c "$(printf '%s\n' '[ -e /booted ] || { touch /booted; sync; exec sleep 999; } # the first start is only there to be made ready' 'command -v python3 || (apt-get update; apt-get install -y python3) > /dev/null 2>&1; python3 -u -c "$UDP" serve & python3 -u -c "$TALK" serve 198.51.100.2 &' "$(cat ../postgres.sh)")" | id)
    vx machine wait "$machine" running > /dev/null; sleep 4; ferry ready $name --grace 5 > /dev/null 2>&1; ready "$machine"
    inside "$machine" "psql -q -h 127.0.0.1 -U postgres bench -c 'create table came (who uuid, n int, filler text, primary key (who, n))'"
    direct=$(public "$machine" 7000) pg=$(public "$machine" 5432); for _ in $(seq 100); do world timeout 2 bash -c "echo > /dev/tcp/198.51.100.1/$direct" 2> /dev/null && break; sleep .1; done
    code=$(heard $F code$n); ferry behind $name "$code" --open 17000:7000 --open 17001:7001 --open 5432 --open 5353:7002/udp || must false "ferry behind"; ferry fronts
    # A visit to a tab is refused as long as it stands there, and changes nothing.
    if ferry visit $name > /tmp/visit 2>&1; then must false "a visit is refused"; fi; cat /tmp/visit; must grep -q 'stands behind a front, at .*, and such a machine cannot visit a tab yet' /tmp/visit; must grep -q '^No machine' <<< "$(ferry visits)"
    echo "DELAY | at the old server, without the front: $(world python3 delay.py 198.51.100.1 "$pg")"; tell open$n
    rm -f /tmp/direct*; world python3 direct.py 198.51.100.1 "$direct" /tmp/direct & directs=$!
    heard $F clients$n > /dev/null; sleep 10; must grep -q 'came=open opened=open' /tmp/direct; inside "$machine" "psql -At -h 127.0.0.1 -U postgres bench -c 'select distinct client_addr from pg_stat_activity where client_addr is not null'" | paste -sd' ' - | tee /tmp/seen; must grep -q '203.0.113.2' /tmp/seen
    ferry move $name "$(heard $N invites$n)" > /tmp/move 2>&1 || must false "ferry move"; cat /tmp/move | cut -c1-240; began=$(date +%s%N); sleep 2; ferry moves
    # It may not say so yet, and has to say why.
    ferry moves --off $name > /tmp/off 2>&1 & offs=$!; sleep 8; must [ -d /proc/$offs ]; must grep -q "198.51.100.2:9000 with its port" /tmp/off; must grep -q "with its port 7000" /tmp/off; must [ "$(grep -c 'can be switched off' /tmp/off)" = 0 ]; must grep -q 'came=open opened=open' /tmp/direct
    touch /tmp/direct.end; wait $directs; must grep -q 'came=whole opened=whole' /tmp/direct; ended=$(date +%s%N); for _ in $(seq 1000); do [ -d /proc/$offs ] || break; sleep .1; done; must grep -q 'can be switched off now' /tmp/off; must [ "$(grep -cE '(is|are) broken by that' /tmp/off)" = 0 ]
    sed 's/^/  off: /' /tmp/off; echo "OFF | said $(seconds "$ended") s after the last connection by the old server had ended, $(seconds "$began") s after the move"; ferry moves; ferry fronts
    # And now it is ended for good: all of virtax, all of ferry, its machines, its cards and its ways to the others.
    must [ "$(phase $name)" = stopped ]
    if [ $n = "$times" ]; then sudo systemctl kill -s KILL 'virtax*' 2> /dev/null; sudo systemctl stop 'virtax*' 2> /dev/null; sudo pkill -9 -f '[v]irtax-worker'; sudo pkill -9 -f '[v]irtax-vmm'; swept; sudo ip link del out0; sudo ip netns del world; severed line-old; severed move; echo "THE OLD SERVER IS OFF. Of virtax, ferry and its ways are left: $(pgrep -fa '^[^ ]*(virtax|/tmp/relay|ferry)' | cut -c1-90 | paste -sd';' -)"
    else gone $name; severed line-old; severed move; echo "THE OLD SERVER IS CUT OFF from the front and from the new one"; fi
    tell off$n; heard $F done$n > /dev/null; [ $n = "$times" ] || { way line-old; way move; }; heard $N done$n > /dev/null;;
  front)
    first=(); [ $n != 1 ] || first=(--at $FRONT --card out0); ferry front "${first[@]}" > /tmp/code 2> /tmp/front || { cat /tmp/front; must false "ferry front"; }; tell code$n "$(sed "s/.*'\(.*\)'.*/\1/" /tmp/code)"; heard $O open$n > /dev/null || exit 1; ferry fronts
    must world timeout 3 bash -c "echo > /dev/tcp/$D/17000"; world timeout 3 bash -c "echo > /dev/tcp/$D/7000" 2> /dev/null && must false "a port nobody named is closed"
    echo "DELAY | by the front to the old server: $(world python3 delay.py $D 5432); the way there and back: $(ping -c 20 -i .1 $O | tail -1 | cut -d/ -f5) ms"
    rm -f /tmp/came*; echo 5432 > /tmp/port; world env PATIENCE=30 python3 ../move/talk.py ask $D 190 17000 17001 > /tmp/talked 2>&1 & asks=$!; world env PATIENCE=30 python3 ../move/db.py $D 5432 190 8 > /tmp/db 2>&1 & writes=$!
    world python3 udp.py ask $D 5353 190 > /tmp/udp & udps=$!; world python3 ../move/comers.py run $D /tmp/port /tmp/came > /tmp/comers 2>&1 & comes=$!; world python3 long.py $D 5432 175 > /tmp/long 2>&1 & longs=$!; tell clients$n
    heard $O off$n > /dev/null; left=$(jobs -rp | wc -l); off=$(date +%s%N); wait $asks; must [ "$left" -ge 5 ]; wait $writes; must [ $? = 0 ]; wait $longs; must [ $? = 0 ]; cat /tmp/long; wait $udps; after=$(seconds "$off"); rm /tmp/port; touch /tmp/came.enough; wait $comes; came=$(world python3 ../move/comers.py check $D 5432 /tmp/came); must [ $? = 0 ]
    must grep -q '^chat *20 open, 0 broke' /tmp/talked; must grep -q '^bulk *3 open, 0 broke' /tmp/talked; grep -E 'open,|new conn' /tmp/talked; must awk "BEGIN { exit !($after > 10) }"
    echo "DELAY | by the front to the new server: $(world python3 delay.py $D 5432); the way there and back: $(ping -c 20 -i .1 $N | tail -1 | cut -d/ -f5) ms"
    echo "FRONT | $(jq -r .cpus.old /tmp/ways.json) to $(jq -r .cpus.new /tmp/ways.json) | went on for $after s after the old server was off | $(grep -oE '[0-9]+ open, [0-9]+ broke|longest wait [0-9.]+ s' /tmp/talked | paste -sd' ' -) | $(tail -1 /tmp/db) | $came | $(cat /tmp/udp)"; ferry fronts; tell done$n;;
  new)
    (ferry receive --at $NEW:7601 --port 7600 > /tmp/code 2> /tmp/receive) & for _ in $(seq 100); do [ -s /tmp/code ] && break; sleep .1; done; tell invites$n "$(sed "s/.*'\(.*\)'/\1/" /tmp/code)"
    heard $O off$n > /dev/null || exit 1; sleep 5; m=$(which $name); must [ "$(phase $name)" = running ]; ferry moves; ferry fronts
    inside "$m" "$(cat ../check-postgres.sh)" 2>&1 | sed 's/^/db inside: /' | tee /tmp/inside; for w in 'sums agree' 'clients at work: 8' 'tables and indexes whole' 'bad words in the log: 0'; do must grep -q "$w" /tmp/inside; done
    pg=$(public "$m" 5432); sleep 1; echo "DELAY | at the new server, without the front: $(world python3 delay.py 198.51.100.1 "$pg")"
    heard $F done$n > /dev/null; must grep -q 'the front sends its packets here' <<< "$(ferry fronts)"; [ "$(ferry moves)" = "$(ferry moves | grep '^No machine')" ] || must false "nothing of the move is left"
    ferry fronts --end $name > /tmp/ended 2>&1 || must false "it is taken from behind the front"; cat /tmp/ended; gone $name; tell done$n;;
  esac
done
[ $me = new ] || heard $N done"$times" > /dev/null; echo "FRONT done, $fails wrong"; tell fails $fails; sleep 15; [ $fails = 0 ]
