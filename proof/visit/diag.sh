#!/usr/bin/env bash
# One visit, and when the machine is not in the tab after 45 s: what ferry and virtax's worker do.
set -uo pipefail; cd "$(dirname "$0")"; . ./one.sh; export FERRY_STEPS=1
postgres shop > /tmp/made 2>&1; since=$(date +%s); link=$(as_root ferry visit shop 2> /tmp/visit); (COMES=60 node "$root/tab/test/visit.mjs" chrome "$link" 4 home > /tmp/tab 2>&1; echo "tab ended $?" >> /tmp/tab) & tab=$!
for _ in $(seq 45); do as_root ferry visits | grep -q 'held still' && { echo "DIAG | it left after $(($(date +%s) - since)) s"; break; }; sleep 1; done
as_root ferry visits | sed 's/^/  visits: /' | head -4; vx machine list | sed 's/^/  machines: /'; vx --json machine list | jq -c '.. | objects | select(.name? | strings | startswith("move-")) | {id, name, phase, waiting, wants, desired}' | cut -c1-600
sudo ls -la /run/virtax/vmm | grep -v log | sed 's/^/  sockets: /'; sudo ss -xlp | grep -E 'vmm' | cut -c1-240 | sed 's/^/  listens: /'
ps -eo pid,ppid,stat,etimes,args | grep -E 'ferry|virtax-vmm|--orders' | grep -v grep | cut -c1-200 | sed 's/^/  runs: /'
for p in $(pgrep -x ferry); do echo "  ferry $p"; for t in /proc/$p/task/*; do echo "    $(sudo cat $t/comm) $(sudo cat $t/wchan) $(sudo cat $t/syscall | cut -c1-60)"; done; done
command -v gdb > /dev/null || sudo apt-get install -y -qq gdb > /dev/null 2>&1; p=$(systemctl show 'ferry-visit-*' -p MainPID --value | grep -v '^0$' | head -1); [ -z "$p" ] || sudo timeout 60 gdb -p "$p" -batch -ex 'thread apply all bt 25' 2> /dev/null | grep -E '^(Thread|#)' | cut -c1-200 | sed 's/^/  stack: /' | tail -150
sudo journalctl -u 'ferry-visit-*' --since "@$since" --no-pager -o short-precise | cut -c1-300 | sed 's/^/  said: /' | tail -30
sudo journalctl -u virtax-worker --since "@$since" --no-pager -o short-precise | sed 's/\x1b\[[0-9;]*m//g' | grep -vE 'virtax_network|granted a segment|raft' | cut -c1-420 | sed 's/^/  worker: /' | tail -90
wait $tab; tail -2 /tmp/tab | cut -c1-500
