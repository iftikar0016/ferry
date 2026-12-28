#!/usr/bin/env bash
# Do virtax's machines come upon wrong contents in memory when the kernel under the virtual server moves the server's memory? Two
# servers side by side on one computer of GitHub's, each with a virtax cluster and two plain machines. Ferry is not even installed.
# One server has ordinary memory, the other has memory that was set aside. Both are disturbed in the same way at the same time.
#   disturbed.sh HOW:SECONDS...      see disturb.sh; one after the other. It says what happened. It ends with 1 when the server with
#                                    the memory set aside was damaged, or when nothing was tested.
set -uo pipefail; cd "$(dirname "$0")" || exit; . ./server.sh; . ./watch.sh; export MEMORY=${MEMORY:-5500M}
a() { vm=/tmp/vm-a address=198.51.100.1 card=line1 RAM=ordinary; "$@"; }; b() { vm=/tmp/vm-b address=198.51.100.3 card=line3 RAM=aside; "$@"; }
s() { echo "  $(date +%T) $*"; }; named() { [ "$RAM" = ordinary ] && echo "ordinary memory" || echo "memory set aside"; }
grep -m1 'model name' /proc/cpuinfo; echo "under this computer: $(systemd-detect-virt), kernel $(uname -r), $(free -m | awk '/^Mem/ { print $2 }') MB"
gcc -O2 -static -pthread -o /tmp/memory memory.c || exit 1; mkdir -p /tmp/vm-{a,b}
# Set aside first, before anything has cut this computer's memory into pieces.
for v in b a; do $v make_server || exit 1; done
ready() { power_on || return 1; tar -C ../.. -cf - proof/cluster.sh | on 'tar -xf -'; on 'cat > memory; chmod +x memory' < /tmp/memory
  on 'cloud-init status --wait > /dev/null; sudo systemctl mask -q --now apt-daily.timer apt-daily-upgrade.timer; sudo apt-get update -qq; sudo apt-get install -y -qq jq > /dev/null 2>&1; proof/cluster.sh latest > /tmp/cluster 2>&1 || tail -5 /tmp/cluster'
  there 'vx version; net=$(vx --json network create --name plain | jq -r .id); disk=$(vx --json disk from-image docker.io/library/debian:trixie-slim --name one | jq -r .id); vx disk wait $disk > /dev/null
    for n in 1 2; do d=$disk; [ $n = 1 ] || { d=$(vx --json disk copy $disk --name two | jq -r .id); vx disk wait $d > /dev/null; }; m=$(vx --json machine create $d --name plain$n --cpus 2 --memory 1G --net eth0=$net -- sleep infinity | jq -r .id); vx machine wait $m running > /dev/null; echo $m >> ~/machines
      vx machine fs write $m /memory --input memory; cat > sums <<< "all() { find /usr -type f | sort | xargs sha256sum | sha256sum; }; was=\$(all); n=0; while :; do is=\$(all); n=\$((n + 1)); [ \"\$is\" = \"\$was\" ] || echo \"WRONG \$(cut -d\" \" -f1 /proc/uptime) \$is\"; echo \"summed \$n times\"; done"; vx machine fs write $m /sums --input sums; done'
}
for v in a b; do $v ready > "/tmp/ready.$v" 2>&1 & done; wait; for v in a b; do tail -3 "/tmp/ready.$v" | cut -c1-200; [ "$($v on 'wc -l < machines')" = 2 ] || { echo "NOT SET UP | $v"; tail -30 "/tmp/ready.$v" "$($v eval 'echo $vm')/console"; exit 1; }; done
begin() { there 'for m in $(cat ~/machines); do vx machine exec $m -- sh -c "echo 1 > /proc/sys/kernel/print-fatal-signals; chmod +x /memory; (/memory 99999 300 /file 48; echo ended with \$?) > /said 2>&1 & (sh /sums; echo ended with \$?) > /summed 2>&1 &"; done'; on 'nohup ./memory 99999 256 > said 2>&1 & uptime -s > since; cat /proc/sys/kernel/random/boot_id > boot'; }
for v in a b; do $v begin; $v watch_it; done; sleep 5
# look: what the machines and their server say. Whoever does not answer in time is damaged too.
look() {
  local n=0 m out up; up=$(on 'cat /proc/sys/kernel/random/boot_id | cmp -s - boot && echo same || echo ANOTHER START'); [ -n "$up" ] || up="THE SERVER DOES NOT ANSWER"
  for m in $(cat "$vm/machines" 2> /dev/null); do n=$((n + 1))
    out=$(there "timeout 20 vx machine exec $m -- sh -c 'echo \$(tail -1 /said), \$(tail -1 /summed), \$(grep -c WRONG /said) + \$(grep -c WRONG /summed) WRONG, \$(dmesg | grep -cE \"fatal signal|segfault|general protection|invalid opcode|BUG|Oops|Bad page|detected stalls|soft lockup\") crashes'" 2>&1 | tail -1); [[ $out = *crashes* ]] || out="NO ANSWER ($(cut -c1-110 <<< "$out"); $(there "vx --json machine get $m" 2> /dev/null | jq -r .phase))"
    echo "machine $n: $out"; done; echo "the server itself: $up, $(on 'tail -1 said; grep -c WRONG said; sudo dmesg | grep -cE "segfault|general protection|BUG|Oops|Bad page"' | paste -sd' ' | sed 's/ \([0-9]*\) \([0-9]*\)$/, \1 WRONG, \2 crashes/')"
}
bad() { grep -qE 'NO ANSWER|DOES NOT ANSWER|ANOTHER START|ended with| [1-9][0-9]* (\+ [0-9]+ )?WRONG| 0 \+ [1-9][0-9]* WRONG| [1-9][0-9]* crashes' <<< "$1"; }
for v in a b; do $v eval 'on "cat machines" > $vm/machines'; done; wrong=0; tested=0; declare -A broke
for part in "$@"; do how=${part%:*} seconds=${part#*:}; declare -A was; for v in a b; do was[$v]=$($v moved); done; began=$(cut -d' ' -f1 /proc/uptime)
  ./disturb.sh "$how" "$seconds" $(for v in a b; do $v eval 'echo "$(cat $vm/qemu.pid),$(tr " " , < $vm/lies)"'; done); tested=$((tested + 1))
  for v in a b; do read -r u0 g0 <<< "${was[$v]}"; read -r u1 g1 <<< "$($v moved)"; said=$($v look); word=whole; bad "$said" && { word=DAMAGED; [ -n "${broke[$v]:-}" ] || { broke[$v]=$how; $v moved_when "$began" | awk '{ n[$1] += $3; k = $1 } END { for (k in n) print k, n[k] }' | sort -n | head -12 | paste -sd';' | sed 's/^/  moved at which second: /'; }; [ $v = a ] || wrong=1; }
    echo "$word | $how for $seconds s | $($v named) | taken away $((${u1:-0} - ${u0:-0})) times, asked whether used $((${g1:-0} - ${g0:-0})) times"; sed 's/^/    /' <<< "$said"; done
done
for v in a b; do echo "=== $($v named): it broke at: ${broke[$v]:-never}"; echo "who moved it:"; $v who_moved 10; echo "by which way:"; $v by_which_way 60 | cut -c1-90; [ -z "${broke[$v]:-}" ] || { for m in $(cat /tmp/vm-$v/machines); do $v there "timeout 20 vx machine exec $m -- sh -c 'grep -h WRONG /said /summed | head -12; dmesg | tail -25'; timeout 20 vx machine logs $m | tail -15" 2>&1 | cut -c1-230 | sed 's/^/  inside: /'; done
    $v on 'grep WRONG said | head; sudo dmesg | tail -15; sudo journalctl -b -p warning -n 15 --no-pager -o cat' 2>&1 | cut -c1-230 | sed 's/^/  the server: /'; tail -25 "/tmp/vm-$v/console" | cut -c1-200 | sed 's/^/  its console: /'; }; done
sudo dmesg | grep -iE 'kvm|hyper-v|bug|ept' | tail -12 | cut -c1-200
echo "DISTURBED done | $(systemd-detect-virt) | $(grep -m1 'model name' /proc/cpuinfo | cut -d: -f2 | xargs) | ordinary: ${broke[a]:-never broke} | set aside: ${broke[b]:-never broke}"; [ $wrong = 0 ] && [ $tested -gt 0 ]
