#!/usr/bin/env bash
# What becomes of commands that are asked of a machine while a worker of a newer virtax gives the machine its own init.
#   proof/virtax/init.sh LINK TIMES       the link of a machine from an older virtax
set -uo pipefail
for n in $(seq "${2:-5}"); do
  sudo --preserve-env=VIRTAX_API,VIRTAX_API_KEY ferry land "$1" --as "moved-$n" > /tmp/id 2> /dev/null; machine=$(tail -1 /tmp/id)
  for when in "right after it came" "later"; do
    good=0 bad=0; : > /tmp/bad; end=$(($(date +%s) + 12))
    while [ "$(date +%s)" -lt $end ]; do
      since=$(date +%s%3N); said=$(timeout 30 vx machine exec "$machine" -- echo here 2>&1 < /dev/null); code=$?
      if [ $code = 0 ] && [ "$said" = here ]; then good=$((good + 1)); else bad=$((bad + 1)); echo "    asked at $(date -u +%T), ended with $code after $(($(date +%s%3N) - since)) ms: $(tr '\n' ' ' <<< "$said" | cut -c1-200)" >> /tmp/bad; fi
    done
    echo "$n, $when: $good commands answered, $bad not"; cat /tmp/bad
  done
  sudo journalctl -u 'virtax-*' --no-pager -o cat | sed 's/\x1b\[[0-9;]*m//g' | grep "uses this worker's library now" | grep "$machine" | tail -1 | cut -c1-110 | sed 's/^/    /'
done
