#!/usr/bin/env bash
# How long a running machine stands still while it is pushed, seen from outside: its web server is asked for a page all the
# while, one question right after the other, and the longest wait for an answer is noted.
#
#   proof/pause.sh MACHINE FOLDER PORT/PATH [PUSHES]      on its worker, with ferry installed and the cluster's key in the environment
set -euo pipefail
machine=$1 folder=$2 port=${3%%/*} path=/${3#*/} pushes=${4:-6}
id=$(vx --json machine list | jq -r --arg name "$machine" '.. | objects | select(.name? == $name) | .id' | head -1)
ip=$(vx --json machine get "$id" | jq -r '.. | strings | select(test("^10\\.[0-9.]+$"))' | head -1)
grep -m1 'model name' /proc/cpuinfo | cut -d: -f2; echo "$machine is at $ip"
asks() { python3 -u - "$ip" "$port" "$path" "$1" <<'P'
import http.client, sys, time
ip, port, path, seconds = sys.argv[1], int(sys.argv[2]), sys.argv[3], float(sys.argv[4]); to = http.client.HTTPConnection(ip, port, timeout=30); waits = []; end = time.monotonic() + seconds
while time.monotonic() < end:
    since = time.monotonic(); to.request('GET', path); answer = to.getresponse(); answer.read(); waits.append((time.monotonic() - since) * 1000); assert answer.status == 200
waits.sort(); n = len(waits); print(f'longest wait {waits[-1]:.0f} ms, then {waits[-2]:.0f} and {waits[-3]:.0f} ms; half of them under {waits[n // 2]:.1f} ms; {n} answers in {seconds:.0f} s')
P
}
echo "left alone: $(asks 15)"
for i in $(seq "$pushes"); do
  sudo rm -rf "$folder"; asks 15 > /tmp/asked & sleep 2; said=$(ferry push "$machine" "$folder" --yes --json); wait $!
  echo "push $i, $(jq -r '.took * 10 | round / 10' <<<"$said") s: $(cat /tmp/asked)"
done
