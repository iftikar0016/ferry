#!/usr/bin/env bash
# Looks for ten seconds at what becomes of the packets on this computer: look.sh DEVICE...
sudo sh -c 'cd /sys/kernel/tracing; echo > trace; echo 16384 > buffer_size_kb; echo 1 > events/skb/kfree_skb/enable'
for d in "$@"; do sudo timeout 10 tcpdump -l -nn -e -vv -c 40 -i "$d" 'tcp or udp or arp or icmp' 2>&1 | tr '\n' ' ' | sed "s/ \([0-9][0-9]:[0-9][0-9]:[0-9][0-9]\.\)/\n\1/g" | cut -c1-330 | sed "s/^/$d | /" | head -16 > "/tmp/look.$d" & done; sleep 11
sudo sh -c 'cd /sys/kernel/tracing; echo 0 > events/skb/kfree_skb/enable; cat trace' | grep -o 'protocol=.*' | sort | uniq -c | sort -rn | head -12 | sed 's/^/dropped | /'
cat /tmp/look.*; for d in "$@"; do ip -s -s link show "$d" 2> /dev/null | sed -n '3,20p' | tr '\n' ' ' | tr -s ' ' | cut -c1-300 | sed "s/^/$d | /"; echo; done; nstat -az 2> /dev/null | awk '$2 > 0 && /Err|Drop|Invalid|Martian|RPFilter|Csum|Discard/ {printf "%s %s, ", $1, $2} END {print ""}' | sed 's/^/counted | /'
