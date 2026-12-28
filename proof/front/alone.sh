#!/usr/bin/env bash
# The services of a front and of a server with a machine behind it, as they are, but without virtax: the "machine" is a program in a
# network of its own. While clients talk to it by the front, both services are killed, lose their lines and are started anew.
#   alone.sh      as root; `ferry` is the program that is tested. It takes about a minute
set -eu; cd "$(dirname "$0")/../move"; x() { local n=$1; shift; ip netns exec $n "$@"; }
for n in C W F O N G P; do ip netns del $n 2> /dev/null || true; done; for n in C W F O G; do ip netns add $n; ip -n $n link set lo up; done
wire() { ip link add wan netns $1 type veth peer name $1 netns W; ip -n $1 addr add 10.$2.0.2/24 dev wan; ip -n W addr add 10.$2.0.1/24 dev $1; ip -n W link set $1 up; ip -n $1 link set wan up; ip -n $1 route add default via 10.$2.0.1; x W tc qdisc add dev $1 root netem delay 5ms limit 20000 2> /dev/null || true; }
wire C 1; wire F 2; wire O 3; x W sysctl -qw net.ipv4.ip_forward=1
# The machine's port has the name that virtax would give it: the hash of `mch_a/eth0`.
hash=2166136261; for c in $(printf 'mch_a/eth0' | od -An -tu1 -v); do hash=$((((hash ^ c) * 16777619) & 0xffffffff)); done; tap=vx$(printf '%08x' $hash)
ip link add eth0 netns G address 02:00:0a:40:00:03 mtu 1450 type veth peer name $tap netns O; ip -n O link set $tap address 02:00:0a:40:00:01 mtu 1450 up; ip -n G link set eth0 up; ip -n G addr add 10.64.0.3/32 dev eth0; ip -n G route add 10.64.0.1 dev eth0; ip -n G route add default via 10.64.0.1; ip -n G neigh add 10.64.0.1 lladdr 02:00:0a:40:00:01 dev eth0 nud permanent
# A server each, with files, packet programs and services of its own.
for h in F O; do ip netns exec $h unshare -m sh -c "mount -t bpf bpf /sys/fs/bpf; mkdir -p /tmp/$h/units; mount --bind /tmp/$h/units /etc/systemd/system; exec sleep 600" & eval "pid$h=$!"; done; sleep 1
on() { local p; [ $1 = F ] && p=$pidF || p=$pidO; shift; FERRY_FRONTS=/tmp/fronts.$p nsenter -t $p -n -m "$@"; }
serves() { on $1 setsid sh -c "export FERRY_FRONTS=$2; while :; do $3; [ \$? = 0 ] && break; sleep .05; done" >> /tmp/$1.log 2>&1 & }
# Its services are started by this test and not by systemd.
mkdir -p /tmp/not-systemd; printf '#!/bin/sh\nexit 0\n' > /tmp/not-systemd/systemctl; chmod +x /tmp/not-systemd/systemctl; export PATH=/tmp/not-systemd:$PATH
FERRY_FRONTS=/tmp/fronts.$pidF; mkdir -p /tmp/fronts.$pidF /tmp/fronts.$pidO; (sleep .5; for _ in $(seq 100); do [ -e /tmp/fronts.$pidF/front.json ] && break; sleep .1; done; serves F /tmp/fronts.$pidF "ferry __front $(python3 -c "import json; print(json.load(open('/tmp/fronts.$pidF/front.json'))['number'])")"; wait) &
on F ferry front --at 10.2.0.2 --card wan > /tmp/code; python3 - "$(sed "s/.*'\(.*\)'.*/\1/" /tmp/code)" /tmp/fronts.$pidO <<'P'
import base64, json, sys
at, rest = sys.argv[1].split('#'); number, new, old = rest.split('.'); dec = lambda t: list(base64.urlsafe_b64decode(t + '=' * (-len(t) % 4))); seat = int(number, 16)
json.dump(dict(id=0xb1, number=seat, seat=seat, own=dec(old), front=dec(new), at=at, name='shop', machine='mch_a', card='eth0', address='10.64.0.3', doors=[dict(protocol=6, outer=5000, inner=7000), dict(protocol=6, outer=5001, inner=7001)], turn=1, told=False, by=None, gone=False), open(sys.argv[2] + '/000000b1.behind', 'w'))
P
serves O /tmp/fronts.$pidO "ferry __behind 177"; sleep 2
# What `ferry behind` says to the front; the rest of that command needs virtax.
seat=$(python3 -c "import json; print(json.load(open('/tmp/fronts.$pidO/000000b1.behind'))['seat'])"); x O python3 - "$seat" <<'P'
import json, socket, struct, sys
seat = int(sys.argv[1]); s = socket.create_connection((f'169.254.{101 + seat // 64}.{seat % 64 * 4 + 1}', 7701), 20); door = lambda a, b: dict(protocol=6, outer=a, inner=b)
b = json.dumps(dict(Opens=dict(version=1, name='shop', machine='10.64.0.3', doors=[door(5000, 7000), door(5001, 7001)]))).encode(); s.sendall(struct.pack('<BBBBQII', 1, 0, 0, 0, 0, len(b), len(b)) + b); print('the front says', s.recv(999)[20:].decode())
P
x G python3 talk.py serve nobody & machine=$!; sleep 1; x C env PATIENCE=20 python3 talk.py ask 10.2.0.2 40 5000 5001 > /tmp/said & asks=$!; sleep 4; on O ferry fronts; on F ferry fronts
lines() { local d; for d in $(ip -n $1 -br link | grep -oE '^ferry[a-z]?[0-9a-f]{8}'); do ip -n $1 link del $d; done; }
echo "killed on the server"; pkill -9 -f '^ferry __behind'; sleep 3; echo "killed on the front"; pkill -9 -f '^ferry __front'; sleep 3
echo "the server's line is gone"; lines O; sleep 5; echo "the front's lines and programs are gone"; on F sh -c 'rm -rf /sys/fs/bpf/ferry*'; lines F; sleep 6
wait $asks || true; cat /tmp/said; on O ferry fronts --end shop > /tmp/ended 2>&1 || true; cat /tmp/ended; sleep 4; on F ferry fronts; peers=$(x F wg show all peers 2> /dev/null | wc -l); echo "$peers lines are left at the front"; sed 's/^/front: /' /tmp/F.log; sed 's/^/server: /' /tmp/O.log; kill -9 $machine; pkill -9 -f 'ferry __' || true; kill $pidF $pidO
[ "$peers" = 0 ] && grep -q 'behind the front no more' /tmp/ended && grep -q '^chat *20 open, 0 broke' /tmp/said && grep -q '^bulk *3 open, 0 broke' /tmp/said
