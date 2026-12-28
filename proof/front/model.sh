#!/usr/bin/env bash
# A model of a front, without virtax: a "machine" on server O has clients that come by the front F. It leaves for server N, and
# then O is gone for good, with its line, its packet programs and its address.
#   model.sh [HOLD] [LATE]      as root; FRONT is the program crates/way/examples/front.rs. The machine is held still for HOLD
#   seconds, and the front hears of its new place LATE seconds after it goes on there. LATE `never` shows what the front is for
set -eu; hold=${1:-0.5} late=${2:-0.3}; cd "$(dirname "$0")/../move"; front=${FRONT:-/tmp/front}
key() { printf "$1%.0s" $(seq 32); }; for n in 1 2 3 4 5; do eval "K$n=$(key $n$n) P$n=$($front $(key $n$n))"; done
for n in C W F O N G P; do ip netns add $n; ip -n $n link set lo up; done; x() { local n=$1; shift; ip netns exec $n "$@"; }
# Everybody is behind a router of their own, 5 ms from the middle. Pieces of packets do not get through there.
wire() { ip link add wan netns $1 type veth peer name $1 netns W; ip -n $1 addr add 10.$2.0.2/24 dev wan; ip -n W addr add 10.$2.0.1/24 dev $1; ip -n W link set $1 up; ip -n $1 link set wan up; ip -n $1 route add default via 10.$2.0.1; x $1 tc qdisc add dev wan root netem delay 5ms limit 20000; x W tc qdisc add dev $1 root netem delay 5ms limit 20000; }
wire C 1; wire F 2; wire O 3; wire N 4; ip -n W route add 10.64.0.0/16 via 10.3.0.2
x W nft 'add table ip w; add chain ip w in { type filter hook prerouting priority -450; }; add rule ip w in ip frag-off & 0x3fff != 0 counter drop'
[ -z "${NARROW:-}" ] || { ip -n W link set C mtu $NARROW; }
for h in W O N; do x $h sysctl -qw net.ipv4.ip_forward=1 net.ipv4.conf.all.rp_filter=0 net.ipv4.conf.default.rp_filter=0; done
M=02:00:0a:40:00:03 GW=02:00:0a:40:00:01
port() { local h=$1 t=$2; ip -n $h link set dev $t address $GW mtu 1450 up; ip -n $h route replace 10.64.0.3 dev $t; ip -n $h neigh replace 10.64.0.3 lladdr $M dev $t nud permanent; }
ip link add eth0 netns G address $M mtu 1450 type veth peer name tap netns O; ip -n G link set dev eth0 up; ip -n G addr add 10.64.0.3/32 dev eth0; ip -n G route add 10.64.0.1 dev eth0; ip -n G route add default via 10.64.0.1; ip -n G neigh add 10.64.0.1 lladdr $GW dev eth0 nud permanent; port O tap
# Each server has pinned programs of its own, as real ones have. `say` tells one something and waits until it is done.
for h in F O N; do rm -f /tmp/to$h; mkfifo /tmp/to$h; ip netns exec $h sh -c "mount -t bpf bpf /sys/fs/bpf; exec $front" < /tmp/to$h > /tmp/said$h 2>&1 & eval "pid$h=$!"; done; exec 3> /tmp/toF 4> /tmp/toO 5> /tmp/toN
say() { local h=$1 to n; shift; case $h in F) to=3;; O) to=4;; N) to=5;; esac; n=$(wc -l < /tmp/said$h); echo "$*" >&$to; for _ in $(seq 200); do [ "$(wc -l < /tmp/said$h)" -gt "$n" ] && break; sleep .02; done; tail -1 /tmp/said$h | grep -q "^$1" || { echo "$h did not do: $*: $(tail -2 /tmp/said$h)"; exit 1; }; }
say F front $K1 7700 wan 10.2.0.2; say F lets 5 $P2; say F lets 6 $P3; say F door tcp 5000 7000; say F door tcp 5001 7001; say F door udp 5353 7002; say F at 5; say F only 5
say O serves $K2 $P1 10.2.0.2:7700 5; say O lead tap
(exec ip netns exec G python3 talk.py serve 10.1.0.2) & serves=$!; (exec ip netns exec G python3 ../front/udp.py serve) & answers=$!; sleep 1
x C python3 ../front/udp.py ask 10.2.0.2 5353 ${SECS:-20} > /tmp/udp & udp=$!
x C python3 talk.py ask 10.2.0.2 ${SECS:-20} 5000 5001 > /tmp/said & asks=$!; sleep 4; [ -n "$(x G ss -Htn state established '( sport = :7000 )' | grep -o '10.1.0.2' | head -1)" ] && echo "the machine sees its clients' own address"
x C timeout 2 bash -c 'echo > /dev/tcp/10.2.0.2/7000' 2> /dev/null && echo "A PORT NOBODY NAMED IS OPEN" || echo "no other port is open"
# The programs are hung anew at the port, as when it has changed, and then the line to the front is laid anew as well: they still have
# to know who came by the front.
say O lead tap; say O serves $K2 $P1 10.2.0.2:7700 5; say O lead tap; sleep 1
# Three that came to the machine's own address, by O: one says nothing any more, one is known to nobody but the test, and one ends.
x C python3 -c 'import socket, time; s = socket.create_connection(("10.64.0.3", 7000), 3, ("", 20001)); time.sleep(60)' & x C python3 -c 'import socket, time; s = socket.create_connection(("10.64.0.3", 7000), 3, ("", 20002)); time.sleep(5)' & sleep .5
# The move, step by step as ferry does it.
say O line old $K4 $P5 5000 10.4.0.2:5001; say N line new $K5 $P4 5001 -; say F lets 6 $P3; say F at 5
say N serves $K3 $P1 10.2.0.2:7700 6; say O way tap
# The lines are open before anything is held still, as ferry has them.
until x O ping -c 1 -W .3 169.254.4.6 > /dev/null && x N ping -c 1 -W .3 169.254.101.25 > /dev/null; do sleep .2; done
# 10.1.0.2 with its ports 20001 and 7000: one that says nothing any more, and that came to this server itself.
say O others; grep -q '0a0100021b584e21' <<< "$(tail -1 /tmp/saidO)" && echo "a silent neighbour is known"
kill -STOP $serves $answers; say O gather; say O forward; say O after yes; say O known; flows=$(tail -1 /tmp/saidO | cut -d' ' -f2-)
ip -n O link set dev tap down; ip -n O link set dev tap netns N name tapN
# The port the machine leaves behind: the old monitor still holds it.
ip link add tap netns O type veth peer name gone netns P; port O tap; ip -n P link set dev gone up; say O way tap; say O lead tap; say O gather; say O forward; say O after yes; say O gone
# Its port is switched on last: what runs in this machine is a program that is stopped, and its kernel is not.
say N way tapN; say N lead tapN relay; say N learn $flows; say N forward; port N tapN; sleep $hold; kill -CONT $serves $answers; say O release
say O expects 10.1.0.2 20001 7000; say O expects 10.1.0.2 20002 7000; say O expects 10.1.0.2 20003 7000; sleep ${KNOCK:-1}; say O knocks; sleep .3; say O through; echo "O is needed by: $(tail -1 /tmp/saidO)"
if [ $late != never ]; then sleep $late; say F at 6; say F only 6; fi; sleep 1
# The old server is gone, all of it.
kill -9 $pidO; ip -n W link del O; ip netns del O; echo "the old server is gone, $(wc -w <<< "$flows") connections came along"
wait $asks || true; wait $udp || true; cat /tmp/said /tmp/udp; kill -9 $serves $answers $pidF $pidN 2> /dev/null || true
