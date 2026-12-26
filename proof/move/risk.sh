#!/usr/bin/env bash
# The riskiest parts of a move, on real virtax: does a machine that lands elsewhere with the address it had keep its open
# connections, when the port of the paused original sends its packets after it?
#   risk.sh old|new forward|nothing       on two computers joined by the line `wg0`, 10.99.0.1 (old) and 10.99.0.2 (new)
set -uo pipefail
cd "$(dirname "$0")"; . ~/virtax/env; role=$1 how=$2; share=/srv/risk; sudo mkdir -p $share; sudo chmod 777 $share; id() { jq -r .id; }
as_root() { sudo --preserve-env=VIRTAX_API,VIRTAX_API_KEY,FERRY_STEPS "$@"; }; ferry() { as_root /usr/local/bin/ferry "$@"; }
tell() { echo "${2:-1}" > $share/.t; mv $share/.t "$share/$1"; }; heard() { for _ in $(seq 1500); do curl -fsS -m 3 "http://$1:8000/$2" 2> /dev/null && return; sleep .1; done; echo "never heard $2" >&2; exit 1; }
clang -O2 -g -target bpf -I/usr/include/x86_64-linux-gnu -c way.bpf.c -o /tmp/way.bpf.o; gcc -O2 way.c -o /tmp/way -lbpf
(cd $share && exec python3 -m http.server 8000 > /dev/null 2>&1) & serves=$!; trap 'kill $serves' EXIT
if [ "$role" = old ]; then
  net=$(vx --json network create --name moves --range 10.64.7.0/24 | id); disk=$(vx --json disk from-image docker.io/library/python:3.13-alpine --name moves | id); vx disk wait "$disk"
  machine=$(vx --json machine create "$disk" --name moves --memory 512M --net eth0="$net":10.64.7.2 -- python3 -u -c "$(cat talk.py)" serve 198.51.100.2 | id); vx machine wait "$machine" running
  ferry ready moves --grace 3; sleep 4; port=$(comm -12 <(ls /sys/class/net | sort) <(ip -o link | awk -F': ' '/state/{print $2}' | sort) | grep '^vx' | head -3 | tr '\n' ' '); echo "ports: $port"
  P=(); for p in 7000 7001; do i=$(vx --json port allocate ports tcp); n=$(jq -r .port <<< "$i"); vx port route "$(id <<< "$i")" --to "$machine:eth0:$p" > /dev/null; P+=("$n"); done; echo "public ports: ${P[*]}"
  heard 10.99.0.2 waits > /dev/null
  sudo ip netns exec world env PATIENCE=60 python3 talk.py ask 198.51.100.1 ${SECS:-60} "${P[@]}" > /tmp/talked 2>&1 & asks=$!; sleep 8
  t=$(date +%s.%N); vx machine pause "$machine" --wait; echo "paused at $(bc <<< "$(date +%s.%N)-$t") s"
  tap=$(python3 -c 'import sys,functools; print(("virtax-x%08x" % functools.reduce(lambda h, b: (h ^ b) * 0x1000193 & 0xffffffff, sys.argv[1].encode(), 0x811c9dc5))[:15])' "$machine/eth0"); echo "its port is $tap: $(ip -br link show "$tap" 2>&1)"
  [ "$how" = nothing ] || { sudo /tmp/way old far0 "$tap" 10.64.7.2 /tmp/way.bpf.o > /tmp/way.log 2>&1 & way=$!; }
  link=$(ferry push moves $share --yes --json 2> /dev/null | jq -r .link); sudo chmod -R a+rX $share; echo "pushed at $(bc <<< "$(date +%s.%N)-$t") s"; tell link "${link#*#}"
  heard 10.99.0.2 landed; echo "landed at $(bc <<< "$(date +%s.%N)-$t") s"; sudo /tmp/way drops; (for _ in $(seq 10); do sudo ip netns exec world timeout 1 bash -c "echo > /dev/tcp/198.51.100.1/${P[0]}" 2> /dev/null && echo "new connection: ok"; sleep .3; done) & ./look.sh "$tap" out0 far0; sudo /tmp/way drops
  wait $asks; grep -vE '^  File|^    |Traceback|Exception|ConnectionError' /tmp/talked; [ "$how" = nothing ] || { sudo pkill -TERM -x way; sleep 1; ip -br link; cat /tmp/way.log; }; tell over; sleep 25
else
  net=$(vx --json network create --name moves --range 10.64.7.0/24 | id)
  [ "$how" = nothing ] || { sudo /tmp/way new far0 virtax-x 10.64.7.2 /tmp/way.bpf.o > /tmp/way.log 2>&1 & sleep 1; }
  # Nothing that began at the old place may leave by the new one, not even before the packet programs are at the port: the
  # client would answer a stranger, and that ends the connection.
  sudo iptables -I FORWARD -s 10.64.7.2 -p tcp ! --syn -m conntrack --ctstate NEW -j DROP
  sudo /tmp/way drops; sudo tcpdump -i any -nn -U -w /tmp/first.pcap 'tcp and host 10.64.7.2' 2> /dev/null & tell waits; key=$(heard 10.99.0.1 link); FERRY_STEPS=1 ferry land "http://10.99.0.1:8000#$key" --as moves --network "$net" --address 10.64.7.2 2>&1 | tail -3 | tee /tmp/landed; tell landed "$(grep 'goes on' /tmp/landed)"
  new=$(ip -br link | grep -o "^virtax-x[0-9a-f]*" | head -1); sudo pkill -x tcpdump; sleep 1; begin() { sudo tcpdump -nn -tt -r /tmp/first.pcap "$@" 2> /dev/null | cut -c1-210; }
  echo "recorded | $(begin | wc -l) packets, resets $(begin 'tcp[tcpflags] & tcp-rst != 0' | wc -l), ends $(begin 'tcp[tcpflags] & tcp-fin != 0' | wc -l)"
  begin 'src host 10.64.7.2' | head -8 | sed 's/^/recorded | first of the machine: /'; begin 'tcp[tcpflags] & (tcp-rst|tcp-fin) != 0' | head -14 | sed 's/^/recorded | end: /'
  port=$(begin 'tcp[tcpflags] & (tcp-rst|tcp-fin) != 0 and not port 9000' | head -1 | grep -oE '198.51.100.2.[0-9]+' | cut -d. -f5); begin "port ${port:-1}" | head -14 | sed 's/^/recorded | one: /'
  ./look.sh "$new" far0; machine=$(vx --json machine list | jq -r '.. | objects | select(.name? == "moves") | .id'); vx machine exec "$machine" -- sh -c "date; cat /proc/net/snmp | grep -E '^(Tcp|Ip):'; ip neigh; cat /tmp/out"; sudo /tmp/way drops; sudo iptables -vxnL FORWARD | sed -n 3p | sed 's/^/kept back | /'; heard 10.99.0.1 over > /dev/null; machine=$(vx --json machine list | jq -r '.. | objects | select(.name? == "moves") | .id'); vx machine exec "$machine" -- sh -c 'ip -br addr; ip route; ip neigh; cat /proc/net/tcp | wc -l; cat /tmp/out'; [ "$how" = nothing ] || { sudo pkill -TERM -x way; sleep 1; ip -br link; cat /tmp/way.log; }
fi
