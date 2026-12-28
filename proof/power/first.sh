#!/usr/bin/env bash
# Does a machine that was only just made run on? Clients write to its Postgres, and then one of these happens to it:
#   visit     it goes into a browser tab and comes home      capture   virtax alone captures it three times, without ferry
#   nothing   nothing at all                                 written   virtax's module is asked what it wrote (asks.py), no more
#   load      the computer around the virtual server is kept busy, as a browser does; `loaded`: virtax captures it meanwhile
#   copy      a copy of it starts beside it, by virtax alone     asked     virtax captures it while its module is asked what it wrote
#   reads     and what it wrote is read                      push      ferry pushes it: a capture and a copy that is read
#   first.sh HOW...      a new machine for each word
# With RAM=ordinary the server has ordinary memory, see server.sh. With TURNS=FILE two of these on one computer take turns (pairs.sh), and
# with ENOUGH=1 the first machine that breaks is the last: a server that is broken stays so.
set -uo pipefail; cd "$(dirname "$0")"; . ./server.sh; . ./watch.sh; root=$PWD/../..; fails=0; notes=$vm/rows; : > "$notes"; export FERRY_STEPS=1
s() { echo "  $(date +%T) $*"; }
ferry_() { there "sudo --preserve-env=VIRTAX_API,VIRTAX_API_KEY,FERRY_STEPS ferry $*"; }
phase() { there "vx --json machine list" 2> /dev/null | jq -r '[.. | objects | select(.name? == "shop") | .phase][0] // "none"' 2> /dev/null; }
wait_for() { local most=$1; shift; for _ in $(seq "$most"); do "$@" > /dev/null 2>&1 && return; sleep 1; done; return 1; }
answers() { PGCONNECT_TIMEOUT=3 psql -h $address -p "$port" -U postgres bench -Atc 'select 1' 2> /dev/null | grep -q 1; }
is() { [ "$(phase)" = "$1" ]; }
none_away() { ferry_ visits | grep -q '^No machine'; }
[ -z "${TURNS:-}" ] || exec 8> "$TURNS"; turn() { [ -z "${TURNS:-}" ] || flock -w 1500 8; }; turn_over() { [ -z "${TURNS:-}" ] || { flock -u 8; sleep 1; }; }
s "a server is made"; turn; make_server; sudo apt-get install -y -qq python3-psycopg2 postgresql-client jq > "$vm/apt" 2>&1 || { tail -5 "$vm/apt"; exit 1; }; power_on || exit 1; turn_over; watch_it
tar -C "$root" -cf - proof install.sh | on 'mkdir -p ferry && tar -C ferry -xf -'; on 'sudo apt-get update -qq; sudo apt-get install -y -qq jq > /dev/null 2>&1; cd ferry && proof/cluster.sh latest > /tmp/cluster 2>&1; tail -2 /tmp/cluster'
(cd /tmp/ferry && sha256sum ferry.tar.gz > SHA256SUMS); tar -C /tmp/ferry -cf - ferry.tar.gz SHA256SUMS | on 'mkdir -p from && tar -C from -xf -'; on 'sudo env FERRY_FROM=file://$HOME/from sh < ~/ferry/install.sh' 2>&1 | tail -1

there 'vx version'; there 'cd ferry; net=$(vx --json network create --name visits | jq -r .id); disk=$(vx --json disk from-image docker.io/library/postgres:17 --name db | jq -r .id); vx disk wait $disk > /dev/null; p=$(vx --json port allocate ports tcp); small=$(vx --json disk from-image docker.io/library/debian:trixie-slim --name small | jq -r .id); vx disk wait $small > /dev/null; echo "net=$net disk=$disk small=$small way=$(jq -r .id <<< "$p") port=$(jq -r .port <<< "$p")" > ~/ids'; port=$(on '. ~/ids; echo $port'); on 'sysctl -n kernel.random.boot_id; uptime'
last() { awk -v now="$(date +%s.%N)" 'BEGIN { m = 0 } $4 > m { m = $4 } END { printf "%.1f", now - m }' "$notes"; }; n=0
for how in "$@"; do
  turn; touch "$vm/begun"; n=$((n + 1)) notes=$vm/rows.$n; : > "$notes"; read -r took0 asked0 <<< "$(moved)"; began=$(cut -d' ' -f1 /proc/uptime)
  m=$(there '. ~/ids; cd ferry; c=$(vx --json disk copy $disk --name shop | jq -r .id); vx disk wait $c > /dev/null; m=$(vx --json machine create $c --name shop --memory 1G --net eth0=$net -- bash -c "$(cat proof/postgres-small.sh)" | jq -r .id); vx machine wait $m running > /dev/null; vx port route $way --to $m:eth0:5432 > /dev/null; echo $m' | tail -1)
  wait_for 200 answers && wait_for 100 there "vx machine exec $m -- test -e /dev/shm/ready" || { echo "NOT SET UP | $n | $how | $(there "timeout 20 vx machine logs $m" 2>&1 | tail -3 | tr '\n' ' ' | cut -c1-300)"; there "vx machine stop $m --force --wait; vx machine remove $m --disks all" > /dev/null 2>&1; turn_over; [ -z "${ENOUGH:-}" ] || break; continue; }; clocks="$(cut -d' ' -f1 /proc/uptime) $(there "vx machine exec $m -- cut -d' ' -f1 /proc/uptime" | tail -1)"
  crashed=$(there "vx machine exec $m -- sh -c 'dmesg | grep -cE \"segfault|general protection|invalid opcode|BUG|Oops\"'" | tail -1); python3 rows.py write $address "$port" "$notes" 4 1 > "$vm/clients" 2>&1 & writes=$!; sleep 6; said="$(wc -l < "$notes") rows before"
  went=; case $how in
    nothing) sleep 40;;
    capture) for k in 1 2 3; do there "vx machine capture $m --name c$n$k" > /dev/null 2>&1; sleep 8; said="$said, after capture $k the last is $(last) s old"; done;;
    written|reads) said="$said, $(on "sudo python3 ferry/proof/power/asks.py $m 20 $how" 2>&1 | tail -1)"; sleep 8;;
    push) ferry_ push shop /root/p$n --yes > "$vm/push" 2>&1 || said="$said, $(tail -1 "$vm/push")"; said="$said, pushed"; sleep 8;;
    copy) for k in 1 2; do said="$said, a copy: $(on "bash ferry/proof/power/copy.sh $m o$n$k" 2>&1 | tail -1 | cut -c1-500)"; sleep 4; done;;
    asked) on "sudo python3 ferry/proof/power/asks.py $m 25" > "$vm/asks" 2>&1 & asks=$!; sleep 2; there "vx machine capture $m --name o$n" > /dev/null 2>&1; wait $asks; said="$said, $(tail -1 "$vm/asks") around a capture"; sleep 4;;
    load|loaded) burns=; for _ in 1 2 3 4; do timeout 30 python3 -c "b = bytearray(1 << 27)
while True: b = b[1:] + b[:1]" & burns="$burns $!"; done; (timeout 30 ssh -q -i "$key" -o StrictHostKeyChecking=no -o UserKnownHostsFile=/dev/null "me@$address" "head -c 1500M /dev/zero" > /dev/null) & burns="$burns $!"
      [ $how != loaded ] || { sleep 3; there "vx machine capture $m --name o$n" > /dev/null 2>&1; }; wait $burns; said="$said, this computer was busy for 30 s"; sleep 6;;
    visit) ssh -q -N -i "$key" -o StrictHostKeyChecking=no -o UserKnownHostsFile=/dev/null -o ExitOnForwardFailure=yes -L 7602:127.0.0.1:7602 "me@$address" & line=$!; link=$(ferry_ visit shop 2> "$vm/visit"); (timeout 200 node "$root/tab/test/visit.mjs" chrome "$link" 999 called > "$vm/tab" 2>&1) & tab=$!
      for _ in $(seq 1200); do ferry_ visits 2> /dev/null | grep -q 'and was held still' && { went=1; break; }; sleep .1; [ $((RANDOM % 40)) != 0 ] || said="$said, $(last)"; done; said="$said, the last is $(last) s old when it is in the tab"; sleep 20; said="$said and $(last) s old 20 s later"
      ferry_ visits --home shop > /dev/null 2>&1; wait $tab; wait_for 60 none_away; kill $line; sleep 8;;
  esac
  # A machine that never went into the tab says nothing of what a visit does to it.
  old=$(last); word=OK; [ $how != visit ] || [ -n "$went" ] || { word='NOT A VISIT'; fails=1; }; awk "BEGIN { exit !($old > 6) }" && word=SILENT
  read -r took1 asked1 <<< "$(moved)"; said="${RAM:+$RAM memory, }taken away $((${took1:-0} - ${took0:-0})) times and asked for $((${asked1:-0} - ${asked0:-0})), $said"
  echo "$word | $n | $how | $said | at the end the last of $(wc -l < "$notes") rows is $old s old | $crashed crashes in the machine before"
  [ $word != SILENT ] || { echo "  clocks: $clocks (this computer's, the machine's)"; moved_when "$began" | tail -60 | paste -sd';' | cut -c1-1500 | sed 's/^/  taken away at: /'; sort "$vm/clients" | uniq -c | head -5 | sed 's/^/  clients: /'
    there "timeout 25 vx machine exec $m -- sh -c 'uptime; free -m | head -2; df -h / | tail -1; dmesg | tail -25; echo ---; tail -25 /var/log/pg.log; echo ---; for p in /proc/[0-9]*; do echo \"\$(cut -d\" \" -f2,3 \$p/stat) \$(cat \$p/wchan) \$(tr \"\\0\" \" \" < \$p/cmdline | cut -c1-70)\"; done | grep -vE \"\\) S .*(kthread|worker_thread|rescuer)\" | head -40; echo ---; cat /proc/net/tcp | wc -l; cat /proc/diskstats | grep -v \" 0 0 0 0 0 0 0 0\"; sleep 2; cat /proc/diskstats | grep -v \" 0 0 0 0 0 0 0 0\"'" 2>&1 | cut -c1-240 | sed 's/^/  inside: /'
    on "sudo journalctl -u virtax-storage -u virtax-worker --since -1min --no-pager -o cat | sed 's/\x1b\[[0-9;]*m//g' | grep -vE 'granted a segment' | tail -25; df -h / | tail -1; free -m | head -2; cat /proc/pressure/io" | cut -c1-260 | sed 's/^/  outside: /'
    psql -h $address -p "$port" -U postgres bench -Atc 'select pid, state, wait_event_type, wait_event, left(query, 40) from pg_stat_activity' 2>&1 | head -14 | sed 's/^/  postgres: /'
    there "timeout 20 vx machine logs $m" 2>&1 | tail -12 | cut -c1-240 | sed 's/^/  logs: /'; for _ in 1 2; do on 'sudo sh -c "cd /sys/kernel/debug/kvm; for f in exits halt_exits irq_injections hypercalls nested_run; do echo -n \"\$f \$(cat \$f 2> /dev/null) \"; done; echo"'; sleep 2; done | sed 's/^/  kvm: /'; on 'ps -eLo pcpu,comm,wchan:30 --sort=-pcpu | grep -iE "vmm|vcpu" | head -5; sudo dmesg | tail -6' | cut -c1-200 | sed 's/^/  server: /'
    [ $how != visit ] || { tail -3 "$vm/tab" | cut -c1-2500 | sed 's/^/  the tab: /'; on "sudo journalctl -u 'ferry-visit-*' --no-pager -o cat | grep -v 'round [0-9]* came' | tail -30" | cut -c1-200 | sed 's/^/  said: /'; }; }
  touch "$notes.enough"; kill $writes 2> /dev/null; there "vx machine stop $m --force --wait; vx machine remove $m --disks all" > /dev/null 2>&1; turn_over; [ $word = OK ] || [ -z "${ENOUGH:-}" ] || break
done
echo "who took memory away:"; who_moved 12; echo "by which way:"; by_which_way 90 | cut -c1-90
echo "FIRST done"; [ $fails = 0 ]
