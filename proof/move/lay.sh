#!/usr/bin/env bash
# Gives this computer an outside of its own for a virtax cluster: the card `out0`, with a small world behind it in which
# clients live. The machines' way to the real internet stays the computer's own card.
set -euo pipefail
sudo ip netns add world; sudo ip link add out0 type veth peer name eth0 netns world; sudo ip addr add 198.51.100.1/24 dev out0; sudo ip link set dev out0 up
sudo ip -n world addr add 198.51.100.2/24 dev eth0; sudo ip -n world link set dev eth0 up; sudo ip -n world link set dev lo up; sudo ip -n world route add default via 198.51.100.1
card=$(ip -4 route get 1.1.1.1 | awk '{for(i=1;i<NF;i++)if($i=="dev")print $(i+1)}')
sudo nft add table ip ferry_test; sudo nft 'add chain ip ferry_test out { type nat hook postrouting priority srcnat; }'
sudo nft add rule ip ferry_test out oifname "$card" ip saddr 10.64.0.0/10 masquerade
