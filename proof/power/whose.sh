#!/usr/bin/env bash
# Whose fault is it when a machine that is at home loses something in a power cut? The same cuts, with and without ferry.
#   whose.sh KIND [MINUTES]     cuts the power again and again for so long, and says what each cut took away
#     plain     virtax alone: ferry is not even installed          copied    the same, while virtax captures the machine, copies its
#               disk and starts the copy, as ferry asks it to      ferry     while ferry copies the machine for a visit
# Others write at the same time to a Postgres on the server itself, without virtax: it has to keep everything.
# A database that does not come back is looked at, and a new machine takes its place.
set -uo pipefail; cd "$(dirname "$0")"; . ./server.sh; root=$PWD/../..; kind=$1 until=$(($(date +%s) + ${2:-60} * 60)) n=0 lossy=0 damaged=0 rows=0 bad=0
wait_for() { local most=$1; shift; for _ in $(seq "$most"); do "$@" > /dev/null 2>&1 && return; sleep 1; done; return 1; }
answers() { PGCONNECT_TIMEOUT=3 psql -h $address -p "$port" -U postgres bench -Atc 'select 1' 2> /dev/null | grep -q 1; }
ferry_() { there "sudo --preserve-env=VIRTAX_API,VIRTAX_API_KEY,FERRY_STEPS ferry $*"; }
inside() { there "timeout 40 vx machine exec $m -- sh -c '$1'" 2>&1; }
over() { ferry_ visits | grep -q '^No machine'; }
make_server; sudo apt-get install -y -qq python3-psycopg2 postgresql-client jq > "$vm/apt" 2>&1; power_on || exit 1
tar -C "$root" -cf - proof install.sh | on 'mkdir -p ferry && tar -C ferry -xf -'; on 'sudo apt-get update -qq; sudo apt-get install -y -qq jq postgresql > /dev/null 2>&1; cd ferry && proof/cluster.sh '"${VIRTAX:-latest}"' > /tmp/cluster 2>&1; tail -2 /tmp/cluster'; there 'vx version'
if [ $kind = ferry ]; then (cd /tmp/ferry && sha256sum ferry.tar.gz > SHA256SUMS); tar -C /tmp/ferry -cf - ferry.tar.gz SHA256SUMS | on 'mkdir -p from && tar -C from -xf -'; on 'sudo env FERRY_FROM=file://$HOME/from sh < ~/ferry/install.sh' 2>&1 | tail -1
else on 'command -v ferry; ls /etc/systemd/system | grep -i ferry' && { echo "ferry is here, and must not be"; exit 1; }; fi
on 'd=$(ls -d /etc/postgresql/*/main); echo "listen_addresses = '"'*'"'" | sudo tee -a $d/postgresql.conf > /dev/null; echo "host all all 198.51.100.0/24 trust" | sudo tee -a $d/pg_hba.conf > /dev/null; sudo systemctl restart postgresql; sudo -u postgres createdb bench'
there 'net=$(vx --json network create --name visits | jq -r .id); disk=$(vx --json disk from-image docker.io/library/postgres:17 --name db | jq -r .id); vx disk wait $disk > /dev/null; p=$(vx --json port allocate ports tcp); echo "net=$net disk=$disk way=$(jq -r .id <<< "$p") port=$(jq -r .port <<< "$p")" > ~/ids'; port=$(on '. ~/ids; echo $port')
machine() {
  notes=$vm/rows.$n; : > "$notes"; : > "$notes.plain"; psql -q -h $address -U postgres bench -c 'drop table if exists kept' 2> /dev/null
  m=$(there '. ~/ids; cd ferry; c=$(vx --json disk copy $disk --name shop | jq -r .id); vx disk wait $c > /dev/null; m=$(vx --json machine create $c --name shop --memory 1G --net eth0=$net -- bash -c "$(cat proof/postgres-small.sh)" | jq -r .id); vx machine wait $m running > /dev/null; vx port route $way --to $m:eth0:5432 > /dev/null; echo $m' | tail -1)
  wait_for 300 answers && wait_for 100 there "vx machine exec $m -- test -e /dev/shm/ready" || { echo "NOT SET UP | $(there "timeout 20 vx machine logs $m" 2>&1 | tail -3 | tr '\n' ' ' | cut -c1-300)"; exit 1; }
  # What the image itself writes when it starts for the first time, and does not flush, is no part of this.
  inside sync > /dev/null; on sync
}
machine
while [ "$(date +%s)" -lt "$until" ]; do
  n=$((n + 1)); rm -f "$notes.enough" "$notes.plain.enough"; before=$(wc -l < "$notes"); line= tab= more=
  python3 rows.py write $address "$port" "$notes" 4 $n > "$vm/clients" 2>&1 & writes=$!; python3 rows.py write $address 5432 "$notes.plain" 4 $n > "$vm/clients.plain" 2>&1 & also=$!; sleep 3
  case $kind in
    copied) on "for k in \$(seq 9); do bash ferry/proof/power/copy.sh $m c$n\$k; done" > "$vm/copies" 2>&1 & more=$!;;
    ferry) ssh -q -N -i "$key" -o StrictHostKeyChecking=no -o UserKnownHostsFile=/dev/null -L 7602:127.0.0.1:7602 "me@$address" & line=$!; link=$(ferry_ visit shop 2> "$vm/visit"); (timeout 200 node "$root/tab/test/visit.mjs" chrome "$link" 999 called > "$vm/tab" 2>&1) & tab=$!
      for _ in $(seq 60); do ferry_ visits 2> /dev/null | grep -q 'is copied to it' && break; sleep .5; done;;
  esac
  sleep $((RANDOM % 18 + 2)).$((RANDOM % 10)); was=; [ $kind != ferry ] || was=$(ferry_ visits 2> /dev/null | head -1 | cut -c1-90)
  cut_power; kill $writes $also $line $tab $more 2> /dev/null; pkill -9 chrome; wait $writes $also 2> /dev/null; new=$(($(wc -l < "$notes") - before)); rows=$((rows + new)); power_on || exit 1
  # The machine is there again: whole, or without its last rows, or not at all.
  wait_for 200 answers; back=$?; there "vx --json machine list | jq -r '.. | objects | select(.name? // \"\" | test(\"^(c[0-9]+|move-)\")) | .id'" | while read -r x; do there "vx machine stop $x --force --wait; vx machine remove $x --disks all" > /dev/null 2>&1 < /dev/null; done
  plain=$(python3 rows.py check $address 5432 "$notes.plain" 2>&1 | tail -1); grep -q 'alone: 0;' <<< "$plain" || { bad=1; plain="$plain THIS DISK LOSES WHAT WAS FLUSHED: the test says nothing"; }
  if [ $back = 0 ]; then
    said=$(python3 rows.py check $address "$port" "$notes" 2>&1 | tail -1); wait_for 120 there "vx machine exec $m -- test -e /dev/shm/ready"; whole=$(inside 'pg_amcheck -h 127.0.0.1 -U postgres -d bench --heapallindexed > /tmp/am 2>&1 && echo whole || tail -3 /tmp/am' | tail -3 | tr '\n' ' ')
    lost=$(grep -oE 'alone: [0-9]+' <<< "$said" | grep -oE '[0-9]+'); word=KEPT; [ "${lost:-0}" = 0 ] || { word=LOST lossy=$((lossy + 1)); }; case $whole in whole*) ;; *) word=DAMAGED damaged=$((damaged + 1));; esac
  else said='Postgres does not answer' whole=no word=DAMAGED; damaged=$((damaged + 1)); fi
  echo "$word | $kind | $n | $new rows confirmed | $said | tables $whole | without virtax: $plain${was:+ | before: $was}"
  if [ $word = DAMAGED ]; then
    vx=$(there "vx --json machine list" | jq -c '[.. | objects | select(.name? == "shop") | {phase, why, waiting}][0]'); echo "  virtax: $vx"; inside 'tail -40 /var/log/pg.log; dmesg | tail -15; ls -la /var/lib/postgresql/data | head -40' | cut -c1-220 | sed 's/^/  inside: /'; there "timeout 20 vx machine logs $m" 2>&1 | tail -30 | cut -c1-220 | sed 's/^/  logs: /'
    on "sudo journalctl -b -u virtax-storage -u virtax-worker --no-pager -o cat | sed 's/\x1b\[[0-9;]*m//g' | grep -iE 'WARN|ERROR|torn|replay|recover|lost' | head -30" | cut -c1-300 | sed 's/^/  outside: /'
    there "vx machine stop $m --force --wait; vx machine remove $m --disks all" > /dev/null 2>&1; machine
  elif [ $kind = ferry ]; then wait_for 40 over || { ferry_ visits --home shop > /dev/null 2>&1; wait_for 60 over || echo "  the visit is not over: $(ferry_ visits | head -1 | cut -c1-160)"; }; fi
done
echo "WHOSE done | $kind | $n cuts, $rows rows confirmed | $lossy lost rows, $damaged damaged the database"; [ $n -gt 0 ] && [ $bad = 0 ]
