#!/usr/bin/env bash
# The facts the way home is built on: see crates/dock/examples/lab.rs
set -uo pipefail; cd "$(dirname "$0")"; . ./one.sh; lab() { as_root /tmp/ferry/lab "$@"; }
boot() { timeout 5 vx machine exec "$machine" -- cat /proc/sys/kernel/random/boot_id < /dev/null 2>&1 | tail -1; }
postgres one; b=$(boot); echo "boot $b"
for n in 1 2 3; do clients 14 > /tmp/db 2>&1 & sleep 4; echo "home $n"; lab home "$machine"; wait $!; tail -1 /tmp/db; done
echo "still the same start: $([ "$(boot)" = "$b" ] && echo yes || echo no); in and out: $(vx machine exec "$machine" -- date +%s.%N < /dev/null | cut -c1-14) $(date +%s.%N | cut -c1-14)"
echo copy; lab copy "$machine"; sleep 1; echo "after the copy: $(phase one)"
for w in filled; do
  postgres "dies-$w"; b=$(boot); echo "dies at $w"; lab dies "$machine" $w
  for _ in $(seq 30); do echo "$(date +%S.%N | cut -c1-6) $(phase "dies-$w") $(boot)"; sleep .3; done | uniq -c -f1
  sudo journalctl -u 'virtax-worker*' --since -30s --no-pager -o cat | sed 's/\x1b\[[0-9;]*m//g' | grep -iE "$machine" | cut -c1-260 | tail -12
done
