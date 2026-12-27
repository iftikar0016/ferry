#!/usr/bin/env bash
# Visits to a browser tab from a cluster with two workers, whose way in from outside is on a third server. Clients outside write to
# the machine's Postgres all the while. As soon as the machine is away, another one takes all the room that is left on its worker.
# ALONE=1: nobody takes the room.
# With a step such as `home-held`, ferry is killed at it each time, and then nobody takes the room: virtax has forgotten the worker.
#   visits.sh TIMES [STEP...]
set -uo pipefail; cd "$(dirname "$0")"; . ./two.sh; root=$PWD/../..; fails=0 ALONE=${ALONE:-}; make_two || exit 1; sudo apt-get install -y -qq postgresql-client jq > /dev/null 2>&1
(cd /tmp/ferry && sha256sum ferry.tar.gz > SHA256SUMS); tar -C /tmp/ferry -cf - ferry.tar.gz SHA256SUMS | b on 'mkdir -p from && tar -C from -xf -'; tar -C "$root" -cf - proof install.sh | b on 'mkdir -p ferry && tar -C ferry -xf -'; b on 'sudo env FERRY_FROM=file://$HOME/from sh < ~/ferry/install.sh' 2>&1 | tail -1
times=$1; shift; steps=("$@"); ferry_() { b there "export FERRY_STEPS=1 FERRY_TRIAL=/run/ferry-trial; sudo --preserve-env=VIRTAX_API,VIRTAX_API_KEY,FERRY_STEPS,FERRY_TRIAL ferry $*"; }
machines() { b there 'vx --json machine list' 2> /dev/null; }; get() { machines | jq -r "[.. | objects | select(.name? == \"shop\")][0] | $1"; }
b there 'net=$(vx --json network create --name visits | jq -r .id); disk=$(vx --json disk from-image docker.io/library/postgres:17 --name db | jq -r .id); small=$(vx --json disk from-image docker.io/library/debian:trixie-slim --name small | jq -r .id); vx disk wait $disk > /dev/null; vx disk wait $small > /dev/null; echo "net=$net disk=$disk small=$small" > ~/ids'
way_in=198.51.100.11; answers() { PGCONNECT_TIMEOUT=3 psql -h $way_in -p "$port" -U postgres bench -Atc 'select 1' 2> /dev/null | grep -q 1; }; # In a machine in a virtual server on a virtual computer Postgres's first setup crashes now and then. Then it is made once more.
for try in 1 2 3 4 5; do
  port=$(b there '. ~/ids; cd ferry; for x in $(vx --json machine list | jq -r ".. | objects | select(.phase?) | .id"); do vx machine stop $x --force --wait > /dev/null 2>&1; vx machine remove $x --disks all > /dev/null 2>&1; done; c=$(vx --json disk copy $disk --name shop | jq -r .id); vx disk wait $c > /dev/null; m=$(vx --json machine create $c --name shop --memory 1G --on worker-b --net eth0=$net -- bash -c "$(cat proof/postgres-small.sh)" | jq -r .id); vx machine wait $m running > /dev/null; p=$(vx --json port allocate ports tcp); vx port route $(jq -r .id <<< "$p") --to $m:eth0:5432 > /dev/null; jq -r .port <<< "$p"' | tail -1)
  for _ in $(seq 40); do answers && break 2; sleep 3; done; echo "Postgres was not set up at try $try: $(b there "timeout 20 vx machine exec $(get .id) -- tail -1 /var/log/pg.log" 2>&1 | tail -1 | cut -c1-120)"
done; answers || { echo "Postgres does not answer at $way_in:$port"; b there "timeout 60 vx machine exec $(get .id) -- sh -c 'tail -4 /var/log/pg.log; cat /proc/uptime /proc/loadavg; ls /dev/shm'"; b on "timeout 5 bash -c 'exec 3<> /dev/tcp/$way_in/$port' && echo 'open from its worker'; free -m; uptime"; c on 'free -m; uptime; sudo journalctl -u virtax-ingress --no-pager -o cat | tail -15 | cut -c1-300; ip -br addr; cat ~/virtax/cluster.toml | tail -8'; uptime; exit 1; }
first=$(b there "vx machine exec $(get .id) -- cat /proc/sys/kernel/random/boot_id"); ways=(home called close reload); b there 'vx version'
ssh -q -N -i "$key" -o StrictHostKeyChecking=no -o UserKnownHostsFile=/dev/null -L 7602:127.0.0.1:7602 me@198.51.100.4 & line=$!
for n in $(seq "$times"); do
  step=; [ ${#steps[@]} = 0 ] || { step=${steps[$(((n - 1) % ${#steps[@]}))]}; b on "echo $step kill | sudo tee /run/ferry-trial > /dev/null"; }
  way=${ways[$(((n - 1) % 4))]} why=; not() { why="$why; $*"; }; rm -f /tmp/until; UNTIL=/tmp/until WAITS=/tmp/waits PATIENCE=100 python3 "$root/proof/move/db.py" $way_in "$port" 200 4 > /tmp/db 2>&1 & asks=$!; sleep 2
  link=$(ferry_ visit shop 2> /tmp/visit); [ -n "$link" ] || not "no link: $(tail -2 /tmp/visit)"
  if [ $way = called ]; then (node "$root/tab/test/visit.mjs" chrome "$link" 999 called > /tmp/tab 2>&1) & else (node "$root/tab/test/visit.mjs" chrome "$link" 12 $way > /tmp/tab 2>&1) & fi; tab=$!
  for _ in $(seq 600); do ferry_ visits | grep -q 'and was held still' && break; sleep .1; done
  [ -n "$step$ALONE" ] || b there '. ~/ids; for i in 1 2 3 4 5 6; do c=$(vx --json disk copy $small --name full$i | jq -r .id); vx disk wait $c > /dev/null; m=$(vx --json machine create $c --name full$i --memory 3G --on worker-b --net eth0=$net -- sleep 9999 2> /dev/null | jq -r ".id // empty"); [ -n "$m" ] || break; vx machine pause $m --wait > /dev/null 2>&1; done; echo $((i - 1)) > ~/full'
  [ $way != called ] || { sleep 4; ferry_ visits --home shop > /dev/null 2>&1; }; wait $tab || [ -n "$step" ] || not "the tab: $(tail -1 /tmp/tab | cut -c1-200)"
  for _ in $(seq 400); do [ "$(get .phase)" = running ] && ferry_ visits | grep -q '^No machine' && break; sleep .2; done; on=$(get .on); [ "$on" = worker-b ] || not "it is on $on"; full=$(b on 'cat full 2> /dev/null; rm -f full')
  sleep 4; touch /tmp/until; wait $asks || not "a client"; [ "$(b there "vx machine exec $(get .id) -- cat /proc/sys/kernel/random/boot_id")" = "$first" ] || not "it started anew"
  [ -z "$step" ] || ! b on "test -e /run/ferry-trial" || not "the step never came"
  [ -z "$why" ] && word=OK || { word=WRONG; fails=$((fails + 1)); }; echo "$word | $n | $way${step:+, ferry killed at $step} | on $on, where ${full:-0} others had taken the room | $(ferry_ visits | sed -n 's/^  the last, //p' | cut -d, -f1-2) | $(tail -1 /tmp/db)$why"
  held=$(b on "sudo sh -c 'cat \$(ls -t /var/lib/ferry/visits/*.json | head -1)'" | jq -r '[.measured.times[]? | select(.[0] == "held") | .[1]][0] // 0'); sort -k2 -rn /tmp/waits 2> /dev/null | head -4 | awk -v h="$held" '{ printf "  waited %.1f s until %.1f s after it was held\n", $2, $1 - h }'
  [ $word = OK ] || b on "sudo journalctl -u 'ferry-visit-*' --since -3min --no-pager -o cat | tail -40; sudo journalctl -u virtax-worker --since -3min --no-pager -o cat | sed 's/\x1b\[[0-9;]*m//g' | grep -E 'WARN|ERROR' | tail -12" | cut -c1-300 | sed 's/^/  said: /'
  b there 'for x in $(vx --json machine list | jq -r ".. | objects | select(.name? // \"\" | startswith(\"full\")) | .id"); do vx machine stop $x --force --wait > /dev/null 2>&1; vx machine remove $x --disks all > /dev/null 2>&1; done'
done
kill $line; echo "WORKERS done, $fails wrong of $times"; [ $fails = 0 ]
