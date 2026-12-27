# What the tests with two computers share (sourced). `wg0` joins them, 10.99.0.1 (old) and 10.99.0.2 (new), for the test itself.
# The way for ferry's own line, UDP port 41642, is in /tmp/path2.json; `keep` keeps it open while ferry has no line.
. ~/virtax/env; share=/srv/move; sudo mkdir -p $share; sudo chmod 777 $share; id() { jq -r .id; }
tell() { echo "${2:-1}" > $share/.t; mv $share/.t "$share/$1"; }
heard() { for _ in $(seq "${3:-4000}"); do curl -fsS -m 3 "http://$1:8000/$2" 2> /dev/null && return; sleep .1; done; echo "never heard $2" >&2; exit 1; }
(cd $share && exec python3 -m http.server 8000 > /dev/null 2>&1) & serves=$!; trap 'sleep 20; kill $serves' EXIT
export FERRY_STEPS=1; other=$(jq -r '.to|join(":")' /tmp/path2.json); cpu=$(grep -m1 'model name' /proc/cpuinfo | grep -oE 'EPYC [0-9A-Z]+|(XEON|Xeon).*' | tr -s ' ')
keep() { sudo ip link add keep type wireguard 2> /dev/null; sudo wg set keep listen-port 41642 private-key /etc/wireguard/key peer "$(jq -r .more.key /tmp/path.json)" allowed-ips 10.98.0.0/24 endpoint "$other" persistent-keepalive 5; sudo ip link set keep up; }
free() { sudo ip link del keep 2> /dev/null; }
phase() { vx --json machine list | jq -r "[.. | objects | select(.name? == \"$1\") | .phase][0] // \"none\""; }
which() { vx --json machine list | jq -r "[.. | objects | select(.name? == \"$1\") | .id][0]"; }
gone() { [ "$(phase "$1")" = none ] || { local m; m=$(which "$1"); vx machine stop "$m" --force --wait > /dev/null 2>&1; vx machine remove "$m" --disks all > /dev/null 2>&1; }; }
receives() { free; rm -f /tmp/code; (ferry receive --at 192.0.2.1 --from "$other" --port 41642 > /tmp/code 2> /tmp/receive) & for _ in $(seq 100); do [ -s /tmp/code ] && break; sleep .1; done; tell "$1" "$(sed "s/.*'\(.*\)'/\1/" /tmp/code)"; }
words() { sudo journalctl -u 'ferry-move-*' --since "-${1}" --no-pager -o cat | grep -vE 'Started|Starting|Consumed|Deactivated|IFLA' | tail -"$2" | sed "s/^/$role | /"; }
world() { sudo ip netns exec world "$@"; }
# A port that virtax has routed listens a moment later: nobody outside may begin before. Inside, everything is ready by then.
opens() { local n=0 began; began=$(date +%s%N); until world timeout 2 bash -c "echo > /dev/tcp/198.51.100.1/$1" 2> /dev/null; do n=$((n + 1)); [ $n -lt 600 ] || { echo "port | $1 never opened"; return 1; }; sleep .05; done; [ $n = 0 ] || echo "port | opened only after $((($(date +%s%N) - began) / 1000000)) ms and $n tries"; }
ready() { for _ in $(seq 400); do vx machine exec "$1" -- test -e /dev/shm/ready 2> /dev/null && return; sleep .5; done; echo "Postgres never came up in $1"; vx machine exec "$1" -- tail -5 /var/log/pg.log; return 1; }
public() { local i; i=$(vx --json port allocate ports tcp); vx port route "$(id <<< "$i")" --to "$1:eth0:$2" > /dev/null; jq -r .port <<< "$i"; }
