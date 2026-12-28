#!/usr/bin/env bash
# The same new machines (first.sh) on two virtual servers of one computer, in turns: one server has ordinary memory, the other has
# memory that was set aside. So both meet the same computer in the same hour.
#   pairs.sh HOW...
# With DISTURB=SECONDS this computer's kernel splits and joins the memory of both servers for ten seconds, every so many seconds (disturb.sh).
# With ONE_BY_ONE=ordinary or =aside one server follows the other, this one first, each as big as the one in power.sh.
set -uo pipefail; cd "$(dirname "$0")" || exit; grep -m1 'model name' /proc/cpuinfo; echo "under this computer: $(systemd-detect-virt), kernel $(uname -r), $(free -m | awk '/^Mem/ { print $2 }') MB"
mkdir -p /tmp/vm-{a,b}
if [ -n "${ONE_BY_ONE:-}" ]; then
  gone() { kill -9 "$(cat "$1/qemu.pid")" "$(cat "$1/nbdkit.pid")"; while pgrep -f "nbdkit -U $1/|$1/qemu.pid" > /dev/null; do sleep .2; done; rm -f "$1/disk"; sudo sh -c 'echo 0 > /proc/sys/vm/nr_hugepages'; } 2> /dev/null
  one() { case $1 in aside) set -- aside /tmp/vm-b 198.51.100.3 "${@:2}";; *) set -- ordinary /tmp/vm-a 198.51.100.1 "${@:2}";; esac; RAM=$1 VM=$2 ADDRESS=$3 ./first.sh "${@:4}" 2>&1 | sed -u "s/^/[$1] /" | tee "/tmp/$1.said"; sed 's/^\[[a-z]*\] //' "/tmp/$1.said" > "/tmp/$1"; gone "$2"; }
  one "$ONE_BY_ONE" "$@"; one "$([ "$ONE_BY_ONE" = aside ] && echo ordinary || echo aside)" "$@"; a=0 o=0; grep -q '^FIRST done' /tmp/aside || a=1; grep -q '^FIRST done' /tmp/ordinary || o=1
else
: > /tmp/aside; : > /tmp/ordinary; export MOST=600 TURNS=/tmp/turns MEMORY=${MEMORY:-5000M}
RAM=aside VM=/tmp/vm-b ADDRESS=198.51.100.3 ./first.sh "$@" >> /tmp/aside 2>&1 & aside=$!
# Its memory is set aside first, before anything has cut this computer's memory into pieces.
for _ in $(seq 300); do grep -q 'is set aside' /tmp/aside && break; kill -0 $aside 2> /dev/null || break; sleep 1; done
ENOUGH=${DISTURB:+1} RAM=ordinary VM=/tmp/vm-a ADDRESS=198.51.100.1 ./first.sh "$@" >> /tmp/ordinary 2>&1 & ordinary=$!
(tail -q -n +1 -F /tmp/aside | sed -u 's/^/[aside] /' & tail -q -n +1 -F /tmp/ordinary | sed -u 's/^/[ordinary] /' & wait) 2> /dev/null & tails=$!
if [ -n "${DISTURB:-}" ]; then
  lies() { for v in a b; do echo "$(cat /tmp/vm-$v/qemu.pid),$(tr ' ' , < /tmp/vm-$v/lies)"; done; }
  (until [ -e /tmp/vm-a/begun ] && [ -e /tmp/vm-b/begun ]; do sleep 2; done; while kill -0 $aside $ordinary 2> /dev/null; do ./disturb.sh split 4 $(lies); ./disturb.sh join 6 $(lies); echo "  $(date +%T) both servers were disturbed" >> /tmp/aside; sleep "$DISTURB"; done) & disturbs=$!
fi
wait $aside; a=$?; wait $ordinary; o=$?; sleep 2; kill $tails ${disturbs:-}; pkill -f 'tail -q -n .1 -F /tmp/'
fi
count() { echo "$(grep -cE "^(OK|SILENT|NOT SET UP|NOT A VISIT) \| [0-9]+ \| $2 " "$1") new machines, $(grep -cE "^SILENT \| [0-9]+ \| $2 " "$1") went silent, $(grep -cE "^NOT (SET UP|A VISIT) \| [0-9]+ \| $2 " "$1") did not even get that far"; }
for how in $(printf '%s\n' "$@" | sort -u); do echo "PAIRS | $how | $(systemd-detect-virt) | $(grep -m1 'model name' /proc/cpuinfo | cut -d: -f2 | xargs) | ordinary memory: $(count /tmp/ordinary "$how") | set aside: $(count /tmp/aside "$how")"; done
# What happens with ordinary memory is only told. With memory set aside every machine has to go on.
[ $a = 0 ] && grep -q '^FIRST done' /tmp/ordinary && ! grep -qE '^(SILENT|NOT )' /tmp/aside
