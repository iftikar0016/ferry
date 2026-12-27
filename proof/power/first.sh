#!/usr/bin/env bash
# Can it be done: a machine of virtax's in a virtual server on this computer, and does its disk forget?
set -uo pipefail; cd "$(dirname "$0")"; . ./server.sh; s() { echo "== $(date +%T) $*"; }
cat /sys/module/kvm_*/parameters/nested; free -g | head -2; df -h / /mnt | cat
s make; make_server; s power; power_on || exit 1; s up; on 'ls -l /dev/kvm; nproc; uname -r; df -h /; grep -m1 "model name" /proc/cpuinfo'
on 'echo flushed > a; sync; dd if=/dev/urandom of=b bs=1M count=20 2> /dev/null; echo not > c'; cut_power; s cut; power_on; on 'cat a; ls -l b c 2>&1'
tar -C ../.. -cf - proof | on 'mkdir -p ferry; tar -C ferry -xf -'; s cluster; on 'cd ferry && proof/cluster.sh latest 2>&1 | tail -5'; s made; there 'vx version; vx machine list'
there 'net=$(vx --json network create --name n | jq -r .id); time vx machine create docker.io/library/postgres:17 --name t --memory 1G --net eth0=$net -- sleep 9999; sleep 20; vx machine list; m=$(vx --json machine list | jq -r "[.. | objects | select(.name? == \"t\") | .id][0]"); time vx machine exec $m -- uname -r' ; s cut; cut_power; power_on; for i in 1 2 3 4 5 6; do there 'vx machine list'; sleep 5; done; s end
