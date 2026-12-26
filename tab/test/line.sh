#!/usr/bin/env bash
# A line that really loses and delays packets: the kernel does it, between this computer and a network of its own where the
# test's host stands. Nothing else on this computer is touched. Linux, with sudo.
#
#   line.sh SITE PAGE         sets the host up as https://ferry.test/ (and ferry.test.), speaking HTTP/2; its words go to /tmp/host.log
#   line.sh dies SECONDS      every so often one of the open connections is dead from then on, and says nothing; new ones work
#   line.sh lose PINGS DELAY   loses that share of round trips (0.5 = half of all pings), DELAY milliseconds there and back
set -euo pipefail
here=$(cd "$(dirname "$0")" && pwd)
if [ "$1" = lose ]; then
  each=$(awk -v p="$2" 'BEGIN { printf "%.2f", (1 - sqrt(1 - p)) * 100 }') half=$(($3 / 2))
  for at in "" "sudo ip netns exec far"; do
    dev=$([ -z "$at" ] && echo near || echo far)
    ${at:-sudo} tc qdisc replace dev "$dev" root netem delay "${half}ms" $((half / 8))ms loss "$each%" rate 10mbit limit 2000
  done
  echo "loses $each % of packets each way, $3 ms"; ping -c 60 -i 0.02 -q 10.77.0.2 | tail -2 || true
  exit
fi
if [ "$1" = dies ]; then
  while sleep "$2"; do
    port=$(ss -Htn state established dst 10.77.0.2 | awk '{ print $3 }' | sed 's/.*://' | sort -u | while read -r one; do grep -qx "$one" /tmp/dead 2> /dev/null || echo "$one"; done | shuf -n 1)
    [ -z "$port" ] && continue
    echo "$port" >> /tmp/dead
    sudo iptables -I OUTPUT -o near -p tcp --sport "$port" -j DROP; sudo iptables -I INPUT -i near -p tcp --dport "$port" -j DROP
  done
fi
site=$1 page=$2 keys=/tmp/keys; mkdir -p $keys
openssl req -x509 -newkey rsa:2048 -nodes -days 30 -keyout $keys/ca.key -out $keys/ca.pem -subj "/CN=Ferry test" -addext basicConstraints=critical,CA:TRUE 2> /dev/null
openssl req -newkey rsa:2048 -nodes -keyout $keys/key.pem -out $keys/csr -subj /CN=ferry.test 2> /dev/null
openssl x509 -req -in $keys/csr -CA $keys/ca.pem -CAkey $keys/ca.key -CAcreateserial -days 30 -out $keys/cert.pem -extfile <(echo subjectAltName=DNS:ferry.test) 2> /dev/null
which certutil > /dev/null || sudo apt-get install -y -qq libnss3-tools > /dev/null
mkdir -p ~/.pki/nssdb; certutil -N -d sql:$HOME/.pki/nssdb --empty-password 2> /dev/null || true
certutil -A -d sql:$HOME/.pki/nssdb -n ferry -t C,, -i $keys/ca.pem
sudo mkdir -p /etc/firefox/policies; echo "{\"policies\":{\"Certificates\":{\"Install\":[\"$keys/ca.pem\"]}}}" | sudo tee /etc/firefox/policies/policies.json > /dev/null
printf '10.77.0.2 ferry.test ferry.test.\n' | sudo tee -a /etc/hosts > /dev/null
sudo ip netns add far; sudo ip link add near type veth peer name far netns far
sudo ip addr add 10.77.0.1/24 dev near; sudo ip link set near up
sudo ip netns exec far ip addr add 10.77.0.2/24 dev far; sudo ip netns exec far ip link set far up; sudo ip netns exec far ip link set lo up
# How the host paces itself: cubic takes every lost packet for a full line; bbr, which large hosts use, does not.
[ -z "${PACE:-}" ] || { sudo modprobe "tcp_$PACE" 2> /dev/null || true; sudo ip netns exec far sysctl -q -w net.ipv4.tcp_congestion_control="$PACE"; }
# Whole bundles of packets must not count as one.
sudo ethtool -K near tso off gso off gro off > /dev/null; sudo ip netns exec far ethtool -K far tso off gso off gro off > /dev/null
sudo ip netns exec far env TLS=$keys "$(which node)" "$here/host.mjs" "$site" 443 "$page" > /tmp/host.log 2>&1 &
for _ in $(seq 40); do curl -s --cacert $keys/ca.pem -o /dev/null -w '%{http_code} http/%{http_version}\n' https://ferry.test/ && break; sleep 0.25; done
