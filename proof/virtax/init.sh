#!/usr/bin/env bash
# What becomes of a command that runs inside a machine while a worker of a newer virtax gives the machine its own init.
#   proof/virtax/init.sh LINK       the link of a machine from an older virtax
set -uo pipefail
count='i=0; while [ $i -lt 40 ]; do i=$((i+1)); echo $i; echo $i > /tmp/at; sleep 0.5; done; echo done'
sudo --preserve-env=VIRTAX_API,VIRTAX_API_KEY ferry land "$1" --as moved > /tmp/id; machine=$(tail -1 /tmp/id)
for when in "right after it came" "once more, later"; do
  timeout 60 vx machine exec "$machine" -- sh -c "$count" > /tmp/out 2> /tmp/err < /dev/null; code=$?
  echo "$when: the command said $(grep -c '^[0-9]' /tmp/out) of 40 numbers, $(grep -q done /tmp/out && echo 'and done' || echo 'and never done'); vx ended with $code: $(tail -1 /tmp/err)"
  sleep 25; echo "  inside, 25 s later, the program had come to $(timeout 20 vx machine exec "$machine" -- cat /tmp/at < /dev/null)"
done
sudo journalctl -u 'virtax-*' --no-pager -o cat | sed 's/\x1b\[[0-9;]*m//g' | grep "uses this worker's library now" | tail -1 | cut -c1-240
timeout 20 vx machine exec "$machine" -- dmesg < /dev/null | grep -iE 'grace period|library' | tail -4
