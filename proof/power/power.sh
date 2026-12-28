#!/usr/bin/env bash
# A server loses its power while its machine is away in a browser tab: Postgres in it, clients outside that note each row that
# was confirmed to them. Then the server is started again, and every one of those rows has to be there.
#   power.sh HOW...      one power cut for each word:
#     away      at a random moment of the visit, once rows were confirmed that were written in the tab     left   right after it left
#     home      on its way home                                                       came   right after it is home
#     alone     without any visit: that is what virtax by itself keeps. At the same time others write to a Postgres that runs on the
#               server itself, without virtax. It has to keep everything, or else this test's own disk is not one.
set -uo pipefail; cd "$(dirname "$0")"; . ./server.sh; root=$PWD/../..; fails=0; notes=$vm/rows; : > "$notes"; export FERRY_STEPS=1
s() { echo "  $(date +%T) $*"; }
ferry_() { there "sudo --preserve-env=VIRTAX_API,VIRTAX_API_KEY,FERRY_STEPS ferry $*"; }
phase() { there "vx --json machine list" 2> /dev/null | jq -r '[.. | objects | select(.name? == "shop") | .phase][0] // "none"' 2> /dev/null; }
wait_for() { local most=$1; shift; for _ in $(seq "$most"); do "$@" > /dev/null 2>&1 && return; sleep 1; done; return 1; }
answers() { PGCONNECT_TIMEOUT=3 psql -h $address -p "$port" -U postgres bench -Atc 'select 1' 2> /dev/null | grep -q 1; }
is() { [ "$(phase)" = "$1" ]; }
none_away() { ferry_ visits | grep -q '^No machine'; }
s "a server is made"; make_server; sudo apt-get install -y -qq python3-psycopg2 postgresql-client jq > "$vm/apt" 2>&1 || { tail -5 "$vm/apt"; exit 1; }; power_on || exit 1
tar -C "$root" -cf - proof install.sh | on 'mkdir -p ferry && tar -C ferry -xf -'; on 'sudo apt-get update -qq; sudo apt-get install -y -qq jq > /dev/null 2>&1; cd ferry && proof/cluster.sh latest > /tmp/cluster 2>&1; tail -2 /tmp/cluster'
(cd /tmp/ferry && sha256sum ferry.tar.gz > SHA256SUMS); tar -C /tmp/ferry -cf - ferry.tar.gz SHA256SUMS | on 'mkdir -p from && tar -C from -xf -'; on 'sudo env FERRY_FROM=file://$HOME/from sh < ~/ferry/install.sh' 2>&1 | tail -1
there 'vx version'; port=$(there 'cd ferry; net=$(vx --json network create --name visits | jq -r .id); disk=$(vx --json disk from-image docker.io/library/postgres:17 --name db | jq -r .id); vx disk wait $disk > /dev/null; m=$(vx --json machine create $disk --name shop --memory 1G --net eth0=$net -- bash -c "$(cat proof/postgres-small.sh)" | jq -r .id); vx machine wait $m running > /dev/null; p=$(vx --json port allocate ports tcp); vx port route $(jq -r .id <<< "$p") --to $m:eth0:5432 > /dev/null; jq -r .port <<< "$p"' | tail -1)
wait_for ${FIRST:-300} answers || { echo "Postgres does not answer at port $port"; there 'vx machine list; m=$(vx --json machine list | jq -r "[.. | objects | select(.phase?) | .id][0]"); vx machine exec $m -- sh -c "tail -5 /var/log/pg.log; ls /dev/shm; cat /proc/uptime"; vx --json port list'; on "ip -br addr; timeout 5 bash -c 'exec 3<> /dev/tcp/$address/$port' && echo 'open from the server itself'; sudo timeout 8 tcpdump -ni any port $port -c 20 & sleep 1; wait" & sleep 3; answers; ip -br addr; ip route; sudo iptables -S FORWARD | head; wait; exit 1; }; s "Postgres answers at port $port"
# What was only just installed is on the disk before anything is tried, in the machine as well: Postgres's image writes who may
# connect into a file and does not flush it. A power cut soon after takes that away, with ferry or without.
there 'vx machine exec $(vx --json machine list | jq -r "[.. | objects | select(.name? == \"shop\") | .id][0]") -- sync'; on 'echo -e "kernel.sysrq=1\nkernel.printk=8 4 1 7" | sudo tee /etc/sysctl.d/99-says.conf > /dev/null; sync'
echo "  crashes in the machine before anything is tried: $(there 'vx machine exec $(vx --json machine list | jq -r "[.. | objects | select(.name? == \"shop\") | .id][0]") -- sh -c "dmesg | grep -cE \"segfault|general protection|invalid opcode|BUG|Oops\""' | tail -1)"
plain=; if [[ " $* " = *" alone "* ]]; then
  on 'sudo apt-get install -y -qq postgresql > /dev/null 2>&1; d=$(ls -d /etc/postgresql/*/main); echo "listen_addresses = '"'*'"'" | sudo tee -a $d/postgresql.conf > /dev/null; echo "host all all 198.51.100.0/24 trust" | sudo tee -a $d/pg_hba.conf > /dev/null; sudo systemctl restart postgresql; sudo -u postgres createdb bench; sync'
  plain=5432; [ "$(psql -h $address -p $plain -U postgres bench -Atc 'show fsync' 2>&1)" = on ] || { echo "the plain Postgres is not there"; exit 1; }; : > "$notes.plain"
fi
n=0; for how in "$@"; do
  n=$((n + 1)); good=0 why=; not() { good=1 why="$why; $*"; }; rm -f "$notes.enough"; before=$(wc -l < "$notes")
  python3 rows.py write $address "$port" "$notes" 4 $n > "$vm/clients" 2>&1 & writes=$!; also=; [ $how != alone ] || { python3 rows.py write $address $plain "$notes.plain" 4 $n > "$vm/clients.plain" 2>&1 & also=$!; }; sleep 3; left=
  if [ $how = alone ]; then sleep $((RANDOM % 15 + 3)); else
    ssh -q -N -i "$key" -o StrictHostKeyChecking=no -o UserKnownHostsFile=/dev/null -o ExitOnForwardFailure=yes -L 7602:127.0.0.1:7602 "me@$address" & line=$!
    link=$(ferry_ visit shop 2> "$vm/visit"); [ -n "$link" ] || not "no link: $(tail -2 "$vm/visit")"
    (timeout 200 node "$root/tab/test/visit.mjs" chrome "$link" 999 called > "$vm/tab" 2>&1) & tab=$!
    for _ in $(seq 1200); do ferry_ visits 2> /dev/null | grep -q 'and was held still' && { left=$(date +%s.%N); break; }; sleep .1; done
    # Without a visit this is a power cut like any other, and no row of it is one from the tab.
    [ -n "$left" ] || { not "IT NEVER LEFT: this cut says nothing of visits"; tail -5 "$vm/tab" | cut -c1-300; }
    since() { [ -n "$left" ] || { echo 0; return; }; awk -v from="$left" -v n=$n '$1 == n && $4 > from' "$notes" | wc -l; }
    [ -z "$left" ] || case $how in away) for _ in $(seq 60); do [ "$(since)" -ge 50 ] && break; sleep 1; done; sleep $((RANDOM % 18)).$((RANDOM % 10));; home) sleep 6; ferry_ visits --home shop > /dev/null 2>&1; sleep .$((RANDOM % 9 + 1));;
      came) sleep 6; ferry_ visits --home shop > /dev/null 2>&1; for _ in $(seq 100); do ferry_ visits | grep -qE 'runs here again|^No machine' && break; done;; esac
  fi
  [ $how = left ] || steps=$(on "sudo journalctl -u 'ferry-visit-*' --no-pager -o cat --since -90s | grep -E 'round [0-9]+ came|safe|has all' | tail -5"); was=$(ferry_ visits 2> /dev/null | head -1 | cut -c1-90); at=$(date +%s.%N); cut_power; kill $writes $also 2> /dev/null; kill ${line:-} ${tab:-} 2> /dev/null; pkill -9 chrome; wait $writes $also; rows=$(($(wc -l < "$notes") - before))
  inside=$([ -n "$left" ] && awk -v from="$left" -v n=$n '$1 == n && $4 > from' "$notes" | wc -l || echo 0)
  power_on || { echo "WRONG | $how | the server does not start"; exit 1; }; up=$(date +%s)
  wait_for 240 is running || not "the machine is $(phase)"; wait_for 180 answers || not "Postgres does not answer"; took=$(($(date +%s) - up)); wait_for 60 none_away || { not "the visit is not over"; [ -n "$left" ] || ferry_ visits --home shop > /dev/null 2>&1; }
  # When it was home: ferry's own note of it, or when it wrote down for good that it is, right before the machine ran on.
  home=; case $how in home|came) home=$(on "sudo sh -c 'f=\$(ls -t /var/lib/ferry/visits/*.json | head -1); cat \$f; stat -c %.3Y \$f'" | jq -rs '. as [$v, $at] | if ($v.step | ascii_downcase) == "home" or ($v.step | ascii_downcase) == "over" then ([$v.measured.times[]? | select(.[0] == "home") | .[1]][0] // $at) else empty end'); esac
  said=$(python3 rows.py check $address "$port" "$notes" "$left" "$home"); [ $? != 1 ] || not "rows are lost"
  # Its own setup makes some tables anew after each start. Only then is it looked through.
  wait_for 120 there 'vx machine exec $(vx --json machine list | jq -r "[.. | objects | select(.name? == \"shop\") | .id][0]") -- test -e /dev/shm/ready' || not "it is not ready"
  [ $how != alone ] || { said="$said. Without virtax: $(python3 rows.py check $address $plain "$notes.plain")" || not "this disk loses what was flushed: the test says nothing"; }
  whole=$(there 'm=$(vx --json machine list | jq -r "[.. | objects | select(.name? == \"shop\") | .id][0]"); vx machine exec $m -- sh -c "pg_amcheck -h 127.0.0.1 -U postgres -d bench --heapallindexed > /dev/null 2>&1 && echo whole; grep -ciE \"panic|corrupt|invalid page\" /var/log/pg.log"' | paste -sd' ' -); [ "$whole" = "whole 0" ] || not "tables: $whole"
  [ $how != away ] || [ "$inside" -gt 0 ] || not "nothing was written in the tab"
  [ "$(there 'ls -d /var/lib/ferry/visits/*/ 2> /dev/null | wc -l')" = 0 ] || not "something is left"
  [ $good = 0 ] && word=OK || { word=WRONG; fails=$((fails + 1)); }
  echo "$word | $n | $how | $(awk "BEGIN { printf \"%.1f\", $at - ${left:-$at} }") s after it left | $said | answers again $took s after the server | before: $was | tables $whole${why:+ | $why}"
  # A database that is not as it was says why itself.
  [ "$whole" = "whole 0" ] || { there 'm=$(vx --json machine list | jq -r "[.. | objects | select(.name? == \"shop\") | .id][0]"); timeout 40 vx machine exec $m -- sh -c "tail -40 /var/log/pg.log; dmesg | tail -20; ls -la /var/lib/postgresql/data | head -30"; timeout 20 vx machine logs $m | tail -30' 2>&1 | cut -c1-220 | sed 's/^/  inside: /'
    on "sudo journalctl -b -u virtax-storage -u virtax-worker --no-pager -o cat | sed 's/\x1b\[[0-9;]*m//g' | grep -iE 'WARN|ERROR|torn|replay|recover' | head -30" | cut -c1-300 | sed 's/^/  outside: /'; }
  [ $how != away ] || [ "$inside" -gt 0 ] || tail -25 "$vm/tab" | cut -c1-300 | sed "s/^/  the tab: /"
  [ -z "${steps:-}" ] || sed 's/^/  before the cut: /' <<< "$steps"; steps=; sed 's/^/  clients: /' "$vm/clients" | sort | uniq -c | head -3
  on "sudo journalctl -b -u 'ferry-visit-*' --no-pager -o cat | grep -vE 'Consumed|Deactivated'" | tail -${LINES_SAID:-6} | sed 's/^/  said: /' | cut -c1-260
done
echo "POWER done, $fails wrong of $n"; [ $fails = 0 ]
