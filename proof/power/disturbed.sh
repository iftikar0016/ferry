#!/usr/bin/env bash
# Do virtax's machines come upon wrong contents in memory when the kernel under the virtual server moves the server's memory? Two
# servers side by side on one computer of GitHub's, each with a virtax cluster and two plain machines. Ferry is not even installed.
# One server has ordinary memory, the other has memory that was set aside. Both are disturbed in the same way at the same time.
#   disturbed.sh HOW:SECONDS...      see disturb.sh; one after the other. It says what happened. It ends with 1 when the server with
#                                    the memory set aside was damaged, or when nothing was tested.
# With KVM="enlightened_vmcs=0" this computer's KVM is loaded anew with that, so without its special way of working under Hyper-V.
set -uo pipefail; cd "$(dirname "$0")" || exit; . ./server.sh; . ./watch.sh; export MEMORY=${MEMORY:-5500M} MOST=900
a() { vm=/tmp/vm-a address=198.51.100.1 card=line1 RAM=ordinary; "$@"; }; b() { vm=/tmp/vm-b address=198.51.100.3 card=line3 RAM=aside; "$@"; }
s() { echo "  $(date +%T) $*"; }; named() { [ "$RAM" = ordinary ] && echo "ordinary memory" || echo "memory set aside"; }
grep -m1 'model name' /proc/cpuinfo; echo "under this computer: $(systemd-detect-virt), kernel $(uname -r), $(free -m | awk '/^Mem/ { print $2 }') MB"
[ -z "${KVM:-}" ] || { sudo modprobe -r kvm_intel && sudo modprobe kvm_intel $KVM && echo "KVM is loaded with $KVM: $(grep . /sys/module/kvm_intel/parameters/{enlightened_vmcs,ept} | paste -sd' ' -), $(sudo dmesg | grep kvm_intel | tail -1)"; }
gcc -O2 -static -pthread -o /tmp/memory memory.c || exit 1; mkdir -p /tmp/vm-{a,b}
# Set aside first, before anything has cut this computer's memory into pieces.
for v in b a; do $v make_server || exit 1; done
ready() { power_on || return 1; tar -C ../.. -cf - proof/cluster.sh | on 'tar -xf -'; on 'cat > memory; chmod +x memory' < /tmp/memory
  on 'cloud-init status --wait > /dev/null; sudo systemctl mask -q --now apt-daily.timer apt-daily-upgrade.timer; sudo apt-get update -qq; sudo apt-get install -y -qq jq > /dev/null 2>&1; proof/cluster.sh latest > /tmp/cluster 2>&1 || tail -5 /tmp/cluster'
  there 'vx version; net=$(vx --json network create --name plain | jq -r .id); disk=$(vx --json disk from-image docker.io/library/debian:trixie-slim --name one | jq -r .id); vx disk wait $disk > /dev/null
    for n in 1 2; do d=$disk; [ $n = 1 ] || { d=$(vx --json disk copy $disk --name two | jq -r .id); vx disk wait $d > /dev/null; }; m=$(vx --json machine create $d --name plain$n --cpus 2 --memory 1G --net eth0=$net -- sh -c "echo 1 > /proc/sys/kernel/print-fatal-signals; until [ -x /memory ] && [ -s /sums ]; do sleep 1; done; sleep 1; sh /sums & /memory 99999 256 /file 32; echo ended with \$?; sleep infinity" | jq -r .id); vx machine wait $m running > /dev/null; echo $m >> ~/machines
      cat > sums <<< "all() { find /usr -type f | sort | xargs sha256sum | sha256sum; }; was=\$(all); n=0; while :; do is=\$(all); n=\$((n + 1)); [ \"\$is\" = \"\$was\" ] || echo \"WRONG \$(cut -d\" \" -f1 /proc/uptime) \$is\"; echo \"summed \$n times\"; done"; vx machine fs write $m /sums --input sums; vx machine fs write $m /memory --input memory --mode 755; done'
}
for v in a b; do $v ready > "/tmp/ready.$v" 2>&1 & done; wait; for v in a b; do tail -3 "/tmp/ready.$v" | cut -c1-200; [ "$($v on 'wc -l < machines')" = 2 ] || { echo "NOT SET UP | $v"; tail -30 "/tmp/ready.$v" "$($v eval 'echo $vm')/console"; exit 1; }; done
begin() { on 'nohup ./memory 99999 256 > said 2>&1 & cat /proc/sys/kernel/random/boot_id > boot'; }
for v in a b; do $v begin; $v watch_it; done; sleep 5
# look: what the machines and their server say. A machine's programs write into its log, which virtax keeps outside of the machine.
# Whoever does not answer in time is damaged too, and whose program does not come further.
look() {
  local n=0 m log out up reads word; up=$(on 'cat /proc/sys/kernel/random/boot_id | cmp -s - boot && echo same start || echo ANOTHER START'); [ -n "$up" ] || up="THE SERVER DOES NOT ANSWER"
  for m in $(cat "$vm/machines" 2> /dev/null); do n=$((n + 1)); word=
    log=$(there "timeout 20 vx machine logs $m" 2> /dev/null); reads=$(grep -oE '^read [0-9]+' <<< "$log" | tail -1 | cut -d' ' -f2)
    out=$(there "timeout 20 vx machine exec $m -- sh -c 'dmesg | grep -cE \"fatal signal|segfault|general protection|invalid opcode|BUG|Oops|Bad page|detected stalls|soft lockup\"; true'" 2>&1 | tail -1)
    [[ $out =~ ^[0-9]+$ ]] || { word="$word NO ANSWER,"; out="$(cut -c1-90 <<< "$out") $(there "vx --json machine get $m" 2> /dev/null | jq -r .phase)"; }; [ "$out" = 0 ] || word="$word CRASHES,"; ! grep -qE '^ended with|Segmentation|Bus error|Illegal' <<< "$log" || word="$word A PROGRAM ENDED,"
    ! grep -q WRONG <<< "$log" || word="$word WRONG CONTENTS $(grep -c WRONG <<< "$log") times,"; if [ "${reads:-0}" -gt "$(cat "$vm/reads.$n" 2> /dev/null || echo -1)" ]; then echo "${reads:-0}" > "$vm/reads.$n"; elif [ $(($(date +%s) - $(stat -c %Y "$vm/reads.$n"))) -gt 60 ]; then word="$word NO FURTHER,"; fi
    echo "machine $n: ${word:-fine,} read ${reads:-0} times, $(grep -oE '^summed [0-9]+' <<< "$log" | tail -1) times, crashes: $out"; grep -h WRONG <<< "$log" | head -4 | cut -c1-230 | sed 's/^/  it says: /'; done
  out=$(on 'tail -1 said; grep -c WRONG said; sudo dmesg | grep -cE "segfault|general protection|BUG|Oops|Bad page"' | paste -sd'|' -); [[ $out = *"|0|0" ]] || up="$up, DAMAGED"; echo "the server itself: $up, $out"
}
bad() { grep -qE 'NO ANSWER|CRASHES|ENDED|WRONG|NO FURTHER|DOES NOT ANSWER|ANOTHER START|DAMAGED' <<< "$1"; }
for v in a b; do $v eval 'on "cat machines" > $vm/machines'; done; wrong=0; tested=0; declare -A broke
# Nothing begins before every program has read all of its memory a few times.
for _ in $(seq 60); do slow=0; for v in a b; do $v eval 'look > $vm/look; cat $vm/reads.*' | awk '$1 < 3 { few = 1 } END { exit !few }' && slow=1; done; [ $slow = 1 ] || break; sleep 5; done
# A machine on ordinary memory may be broken before that. Then there is nothing left to disturb in it.
[ $slow = 0 ] || { cat /tmp/vm-{a,b}/look; if bad "$(cat /tmp/vm-a/look)" && ! bad "$(cat /tmp/vm-b/look)"; then broke[a]="nothing, by itself"; else echo "NOT SET UP | the programs do not come on"; exit 1; fi; }
# The same program on this computer itself, outside every virtual server, disturbed as they are.
nice -n 10 /tmp/memory 99999 256 > /tmp/here 2>&1 & here=$!; sleep 8; at_here="$here,$(where_it_lies $here | tr ' ' ,)"
for part in "$@"; do how=${part%:*} seconds=${part#*:}; declare -A was; for v in a b; do was[$v]=$($v moved); done; began=$(cut -d' ' -f1 /proc/uptime)
  ./disturb.sh "$how" "$seconds" $(for v in a b; do $v eval 'echo "$(cat $vm/qemu.pid),$(tr " " , < $vm/lies)"'; done) "$at_here"; tested=$((tested + 1))
  for v in a b; do if [ $v = a ] && [ -n "${broke[a]:-}" ]; then echo "DAMAGED BEFORE | $how for $seconds s | ordinary memory"; continue; fi; read -r u0 g0 <<< "${was[$v]}"; read -r u1 g1 <<< "$($v moved)"; said=$($v look); word=whole; bad "$said" && { word=DAMAGED; [ -n "${broke[$v]:-}" ] || { broke[$v]=$how; $v moved_when "$began" | awk '{ n[$1] += $3; k = $1 } END { for (k in n) print k, n[k] }' | sort -n | head -12 | paste -sd';' | sed 's/^/  moved at which second: /'; }; [ $v = a ] || wrong=1; }
    echo "$word | $how for $seconds s | $($v named) | taken away $((${u1:-0} - ${u0:-0})) times, asked whether used $((${g1:-0} - ${g0:-0})) times"; sed 's/^/    /' <<< "$said"; done
  echo "    this computer itself: $(tail -1 /tmp/here), $(grep -c WRONG /tmp/here) WRONG, $(sudo dmesg | grep -cE 'segfault|general protection') crashes"
done
grep -m 10 WRONG /tmp/here | sed 's/^/  this computer itself: /'; sudo dmesg | grep -E 'segfault|general protection' | head -5 | sed 's/^/  this computer itself: /'
for v in a b; do echo "=== $($v named): it broke at: ${broke[$v]:-never}"; echo "who moved it:"; $v who_moved 10; echo "by which way:"; $v by_which_way 7; [ -z "${broke[$v]:-}" ] || { for m in $(cat /tmp/vm-$v/machines); do $v there "timeout 20 vx machine exec $m -- sh -c 'dmesg | tail -25'; timeout 20 vx machine logs $m | grep -vE '^summed|times, 0 pages' | head -60" 2>&1 | cut -c1-230 | sed 's/^/  inside: /'; done
    $v on 'grep WRONG said | head; sudo dmesg | tail -15; sudo journalctl -b -p warning -n 15 --no-pager -o cat' 2>&1 | cut -c1-230 | sed 's/^/  the server: /'; tail -25 "/tmp/vm-$v/console" | cut -c1-200 | sed 's/^/  its console: /'; }; done
sudo dmesg | grep -iE 'kvm|hyper-v|bug|ept' | tail -12 | cut -c1-200
echo "DISTURBED done | $(systemd-detect-virt) | $(grep -m1 'model name' /proc/cpuinfo | cut -d: -f2 | xargs) | ordinary: ${broke[a]:-never broke} | set aside: ${broke[b]:-never broke}"; [ $wrong = 0 ] && [ $tested -gt 0 ]
