#!/usr/bin/env bash
# Gives this computer its part of the test with three: an outside of its own, with a small world behind the card `out0` in which
# clients live, the lines of the test itself, and the ways for ferry's own. Fails when one of the three does not have all its ways.
#   lay.sh front|old|new
set -uo pipefail; cd "$(dirname "$0")" || exit; . ./three.sh "$1"
sudo ip netns add world; sudo ip link add out0 type veth peer name eth0 netns world; sudo ip addr add $outside.1/24 dev out0; sudo ip link set dev out0 up
sudo ip -n world addr add $outside.2/24 dev eth0; sudo ip -n world link set dev eth0 up; sudo ip -n world link set dev lo up; sudo ip -n world route add default via $outside.1
card=$(ip -4 route get 1.1.1.1 | awk '{for(i=1;i<NF;i++)if($i=="dev")print $(i+1)}'); sudo nft add table ip ferry_test; sudo nft 'add chain ip ferry_test out { type nat hook postrouting priority srcnat; }'; sudo nft add rule ip ferry_test out oifname "$card" ip saddr 10.64.0.0/10 masquerade
sudo modprobe -a wireguard geneve sch_plug 2> /dev/null; sudo sysctl -qw net.ipv4.ip_forward=1; sudo iptables -I FORWARD -s 10.99.0.0/24 -j ACCEPT
line() { sudo ip link add "$1" type wireguard; sudo wg set "$1" listen-port "$(jq -r ".ways[\"$2\"].port" /tmp/ways.json)" private-key /etc/wireguard/key peer "$(jq -r ".keys.$3" /tmp/ways.json)" allowed-ips "$4" endpoint "$(jq -r ".ways[\"$2\"].to | join(\":\")" /tmp/ways.json)" persistent-keepalive 5; sudo ip addr add $mine/32 dev "$1"; sudo ip link set dev "$1" mtu 1420 up; sudo ip route add "$4" dev "$1"; }
if [ $me = front ]; then line wgo test-old old $O/32; line wgn test-new new $N/32; else line wg0 test-$me front 10.99.0.0/24; for a in $FRONT $NEW $BACK; do sudo ip addr add $a/32 dev lo; done; fi
if [[ $(tail -1 /tmp/meet.log) = *'ended with 0' ]]; then whole=yes; else whole=no; fi
tell ways $whole; (cd $share && exec setsid nohup python3 -m http.server 8000 > /dev/null 2>&1 < /dev/null) &
# One that has not all of its ways says so for as long as the others may still ask.
[ $whole = yes ] || { echo "NOT ALL WAYS here"; sleep 50; exit 1; }
for who in $F $O $N; do said=; for _ in $(seq 20); do said=$(curl -fsS -m 2 "http://$who:8000/ways" 2> /dev/null) && break; sleep .5; done; [ "$said" = yes ] || { echo "$who does not have all its ways, or is not reached"; whole=no; break; }; done
sleep 30; [ $whole = yes ] || exit 1
for w in line-old line-new move; do case $me/$w in old/line-new|new/line-old|front/move) ;; *) way $w;; esac; done; ping -c 10 -i .2 $F | tail -1; ping -c 10 -i .2 $N | tail -1
