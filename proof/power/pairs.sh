#!/usr/bin/env bash
# The same new machines (first.sh) on two virtual servers of one computer, in turns: one server has ordinary memory, the other has
# memory that was set aside. So both meet the same computer in the same hour.
#   pairs.sh HOW...
set -uo pipefail; cd "$(dirname "$0")" || exit; grep -m1 'model name' /proc/cpuinfo; echo "under this computer: $(systemd-detect-virt), kernel $(uname -r), $(free -m | awk '/^Mem/ { print $2 }') MB"
mkdir -p /tmp/vm-{a,b}; export TURNS=/tmp/turns MEMORY=${MEMORY:-5000M}
RAM=aside VM=/tmp/vm-b ADDRESS=198.51.100.3 ./first.sh "$@" > /tmp/aside 2>&1 & aside=$!
# Its memory is set aside first, before anything has cut this computer's memory into pieces.
for _ in $(seq 300); do grep -q 'is set aside' /tmp/aside && break; kill -0 $aside 2> /dev/null || break; sleep 1; done
RAM=ordinary VM=/tmp/vm-a ADDRESS=198.51.100.1 ./first.sh "$@" > /tmp/ordinary 2>&1 & ordinary=$!
(tail -q -n +1 -F /tmp/aside | sed -u 's/^/[aside] /' & tail -q -n +1 -F /tmp/ordinary | sed -u 's/^/[ordinary] /' & wait) 2> /dev/null & tails=$!
wait $aside; a=$?; wait $ordinary; o=$?; sleep 2; kill $tails; pkill -f 'tail -q -n .1 -F /tmp/'
count() { echo "$(grep -cE "^(OK|SILENT) \| [0-9]+ \| $2 " "$1") new machines, $(grep -cE "^SILENT \| [0-9]+ \| $2 " "$1") went silent"; }
for how in $(printf '%s\n' "$@" | sort -u); do echo "PAIRS | $how | $(systemd-detect-virt) | $(grep -m1 'model name' /proc/cpuinfo | cut -d: -f2 | xargs) | ordinary memory: $(count /tmp/ordinary "$how") | set aside: $(count /tmp/aside "$how")"; done
[ $a = 0 ] && [ $o = 0 ] && ! grep -q '^SILENT' /tmp/aside
