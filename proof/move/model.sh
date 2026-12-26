#!/usr/bin/env bash
# A model of a move, without virtax: a "machine" leaves host A for host B while clients of A talk to it.
#   model.sh forward|nothing HOLD [WAN-MTU]      as root; ENDS is the program crates/way/examples/ends.rs
set -eu; how=$1 hold=$2 wan=${3:-1500}; cd "$(dirname "$0")"
ends=${ENDS:-/tmp/ends}; K1=$(printf '11%.0s' {1..32}) K2=$(printf '22%.0s' {1..32}); P1=$($ends public $K1) P2=$($ends public $K2)
# Each host has pinned programs of its own, as two servers have.
end() { local h=$1; shift; ip netns exec $h sh -c 'mount -t bpf bpf /sys/fs/bpf; exec "$@"' sh $ends "$@"; }
for n in C A B G P; do ip netns add $n; ip -n $n link set lo up; done; x() { local n=$1; shift; ip netns exec $n "$@"; }
M=02:00:0a:40:00:03 GW=02:00:0a:40:00:01
ip link add eth0 netns C type veth peer name cl netns A; ip -n C addr add 10.9.0.2/24 dev eth0; ip -n A addr add 10.9.0.1/24 dev cl; ip -n C link set dev eth0 up; ip -n A link set dev cl up; ip -n C route add default via 10.9.0.1
ip link add wan netns A type veth peer name wan netns B; ip -n A addr add 192.0.2.1/30 dev wan; ip -n B addr add 192.0.2.2/30 dev wan
for h in A B; do ip -n $h link set dev wan mtu $wan up; x $h tc qdisc add dev wan root netem delay 10ms limit 20000; x $h sysctl -qw net.ipv4.ip_forward=1 net.ipv4.conf.all.rp_filter=0 net.ipv4.conf.default.rp_filter=0; done
# Pieces of packets do not get through, as on much of the internet.
for h in A B; do x $h nft 'add table ip w; add chain ip w in { type filter hook prerouting priority -450; }; add rule ip w in iifname "wan" ip frag-off & 0x3fff != 0 counter drop'; done
port() { local h=$1; ip -n $h link set dev tap address $GW mtu 1450 up; ip -n $h route replace 10.64.0.3 dev tap; ip -n $h neigh replace 10.64.0.3 lladdr $M dev tap nud permanent; x $h tc qdisc replace dev tap clsact
 x $h tc filter add dev tap ingress prio 10 protocol ip flower src_mac $M src_ip 10.64.0.3 action pass; x $h tc filter add dev tap ingress prio 20 protocol all u32 match u32 0 0 action drop; }
ip link add eth0 netns G address $M mtu 1450 type veth peer name tap netns A; ip -n G link set dev eth0 up; ip -n G addr add 10.64.0.3/32 dev eth0; ip -n G route add 10.64.0.1 dev eth0; ip -n G route add default via 10.64.0.1; ip -n G neigh add 10.64.0.1 lladdr $GW dev eth0 nud permanent; port A
(exec ip netns exec G python3 talk.py serve) & serves=$!; sleep .5; x C python3 talk.py ask 10.64.0.3 ${SECS:-14} > /tmp/said & asks=$!; sleep 4
kill -STOP $serves; ip -n A link set dev tap down; ip -n A link set dev tap netns B name tapB
if [ $how = forward ]; then
  # The port the machine leaves behind: the old monitor still holds it.
  ip link add tap netns A type veth peer name gone netns P; port A; ip -n P link set dev gone up; mkfifo /tmp/toA /tmp/toB
  end A old $K1 $P2 5000 192.0.2.2:5001 tap 10.64.0.3 < /tmp/toA > /tmp/saidA & old=$!; end B new $K2 $P1 5001 - tapB 10.64.0.3 < /tmp/toB > /tmp/saidB & new=$!; exec 3> /tmp/toA 4> /tmp/toB
  for f in /tmp/saidA /tmp/saidB; do for _ in $(seq 100); do grep -q ready $f && break; sleep .05; done; done; echo gather >&3; echo forward >&3
fi
sleep $hold; [ $how = nothing ] || { echo gone >&3; echo forward >&4; }
port_is() { ip -n B link set dev tapB address $GW mtu 1450 up; ip -n B route replace 10.64.0.3 dev tapB; ip -n B neigh replace 10.64.0.3 lladdr $M dev tapB nud permanent; }; port_is; kill -CONT $serves; [ $how = nothing ] || echo release >&3
# What the old one would send, should it be let go on, reaches nobody.
if [ $how = forward ]; then
  sleep 2; ip -n P addr add 10.64.0.3/32 dev gone; ip -n P link set dev gone address $M; ip -n P route add 10.64.0.1 dev gone; ip -n P route add default via 10.64.0.1; ip -n P neigh add 10.64.0.1 lladdr $GW dev gone nud permanent
  x P ping -c 3 -i .2 -W 1 10.9.0.2 > /dev/null && echo "THE OLD ONE IS HEARD" || echo "the old one is not heard"; echo open >&3; sleep .2; echo "while they are open: $(tail -1 /tmp/saidA)"
fi
wait $asks || true; cat /tmp/said; if [ $how = forward ]; then sleep .5; echo open >&3; sleep .2; echo "when they have ended: $(tail -1 /tmp/saidA)"; echo end >&3; echo end >&4; wait $old $new; ip -n A link | grep -c ferry || echo "the line is gone"; fi; kill -9 $serves 2> /dev/null || true
