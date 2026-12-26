#!/usr/bin/env bash
# A model of a move, without virtax: a "machine" leaves host A for host B while clients of A talk to it.
#   model.sh forward|nothing HOLD [WAN-MTU]      as root, with clang and libbpf there
set -eu; how=$1 hold=$2 wan=${3:-1500}; cd "$(dirname "$0")"
clang -O2 -g -target bpf -I"/usr/include/$(uname -m)-linux-gnu" -c way.bpf.c -o /tmp/way.bpf.o; gcc -O2 way.c -o /tmp/way -lbpf
for n in C A B G P; do ip netns add $n; ip -n $n link set lo up; done; x() { local n=$1; shift; ip netns exec $n "$@"; }
M=02:00:0a:40:00:03 GW=02:00:0a:40:00:01
ip link add eth0 netns C type veth peer name cl netns A; ip -n C addr add 10.9.0.2/24 dev eth0; ip -n A addr add 10.9.0.1/24 dev cl; ip -n C link set dev eth0 up; ip -n A link set dev cl up; ip -n C route add default via 10.9.0.1
ip link add wan netns A type veth peer name wan netns B; ip -n A addr add 192.0.2.1/30 dev wan; ip -n B addr add 192.0.2.2/30 dev wan
for h in A B; do ip -n $h link set dev wan mtu $wan up; x $h tc qdisc add dev wan root netem delay 10ms limit 20000; x $h sysctl -qw net.ipv4.ip_forward=1 net.ipv4.conf.all.rp_filter=0 net.ipv4.conf.default.rp_filter=0; wg genkey > /tmp/$h.key; done
for h in A B; do [ $h = A ] && o=B n=1 || o=A n=2; ip -n $h link add line type wireguard; x $h wg set line listen-port 5000 private-key /tmp/$h.key peer "$(wg pubkey < /tmp/$o.key)" allowed-ips 0.0.0.0/0 endpoint 192.0.2.$((3 - n)):5000; ip -n $h link set dev line mtu 1420 up; ip -n $h addr add 10.99.0.$n/24 dev line; ip -n $h link add far type geneve id 7 remote 10.99.0.$((3 - n)); ip -n $h link set dev far mtu 1450 up; x $h nft 'add table ip w; add chain ip w in { type filter hook prerouting priority -450; }; add rule ip w in iifname "wan" ip frag-off & 0x3fff != 0 counter drop'; done
port() { local h=$1; ip -n $h link set dev tap address $GW mtu 1450 up; ip -n $h route replace 10.64.0.3 dev tap; ip -n $h neigh replace 10.64.0.3 lladdr $M dev tap nud permanent; x $h tc qdisc replace dev tap clsact
 x $h tc filter add dev tap ingress prio 10 protocol ip flower src_mac $M src_ip 10.64.0.3 action pass; x $h tc filter add dev tap ingress prio 20 protocol all u32 match u32 0 0 action drop; }
ip link add eth0 netns G address $M mtu 1450 type veth peer name tap netns A; ip -n G link set dev eth0 up; ip -n G addr add 10.64.0.3/32 dev eth0; ip -n G route add 10.64.0.1 dev eth0; ip -n G route add default via 10.64.0.1; ip -n G neigh add 10.64.0.1 lladdr $GW dev eth0 nud permanent; port A
(exec ip netns exec G python3 talk.py serve) & serves=$!; sleep .5; x C python3 talk.py ask 10.64.0.3 ${SECS:-14} > /tmp/said & asks=$!; sleep 4
[ $how = nothing ] || { x B /tmp/way new far tapB 10.64.0.3 /tmp/way.bpf.o > /tmp/new & new=$!; sleep .3; }
kill -STOP $serves; ip -n A link set dev tap down; ip -n A link set dev tap netns B name tapX; [ $how = nothing ] || { ip link add tap netns A type veth peer name gone netns P; port A; ip -n P link set dev gone up; x A /tmp/way old far tap 10.64.0.3 /tmp/way.bpf.o > /tmp/old & old=$!; }
sleep $hold; ip -n B link set dev tapX name $([ $how = nothing ] && echo tap || echo tapB); sleep .05; [ $how = nothing ] || ip -n B link set dev tapB name tapB; ip -n B link property add dev $([ $how = nothing ] && echo tap || echo tapB) altname tapport 2> /dev/null || true
h=B; t=$([ $how = nothing ] && echo tap || echo tapB); ip -n B link set dev $t address $GW mtu 1450 up; ip -n B route replace 10.64.0.3 dev $t; ip -n B neigh replace 10.64.0.3 lladdr $M dev $t nud permanent; kill -CONT $serves
wait $asks || true; cat /tmp/said; for p in ${new:-} ${old:-}; do kill $p; wait $p || true; done; cat /tmp/new /tmp/old 2> /dev/null | grep ':' ; [ $how = nothing ] || x A tc -s filter show dev tap ingress | grep Sent; kill -9 $serves 2> /dev/null || true
