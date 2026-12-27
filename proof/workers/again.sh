#!/usr/bin/env bash
# Where does virtax start a machine again that ran on one of two workers, when its worker has no room left for it by then?
#   Once stopped and started, once with its monitor ended while virtax wants it to run. Each a few times.
set -uo pipefail; cd "$(dirname "$0")"; . ./two.sh; make_two || exit 1; b there 'vx version; vx node list 2>/dev/null || vx cluster nodes; free -m | sed -n 2p'
b there 'net=$(vx --json network create --name n | jq -r .id); disk=$(vx --json disk from-image docker.io/library/debian:trixie-slim --name d | jq -r .id); vx disk wait $disk > /dev/null; echo "net=$net disk=$disk" > ids'
cat > /tmp/try <<'E2'
. ~/virtax/env; . ~/ids; how=$1 n=$2 full=$3; get() { vx --json machine list | jq -r "[.. | objects | select(.name? == \"$1\")][0] | \"\(.on) \(.phase) \(.wanted) \(.waiting)\""; }
c=$(vx --json disk copy $disk --name t$how$n | jq -r .id); vx disk wait $c > /dev/null; m=$(vx --json machine create $c --name t$how$n --memory 1G --on worker-b --net eth0=$net -- sleep 9999 | jq -r .id); vx machine wait $m running > /dev/null; sleep 2; vx machine pause $m --wait > /dev/null
fill() { [ $full = full ] || return; for i in $(seq 9); do vx machine create $(vx --json disk copy $disk --name f$how$n$i | jq -r .id) --name f$how$n$i --memory 1500M --on worker-b --net eth0=$net -- sleep 9999 > /dev/null 2>&1 & done; wait; }
now() { date +%s.%N; }; echo "before: $(get t$how$n)"
if [ $how = stop ]; then vx machine stop $m --force --wait > /dev/null; fill; t=$(now); vx machine start $m > /dev/null 2>&1
else pid=$(for p in $(pgrep -f virtax-vmm); do sudo grep -lE "$m" /proc/$p/maps /proc/$p/cmdline 2> /dev/null; sudo ls -l /proc/$p/fd 2> /dev/null | grep -q "$m" && echo /proc/$p/; done | grep -oE '[0-9]+' | sort -u); [ $(wc -w <<< "$pid") = 1 ] || { echo "which monitor? <$pid>"; for p in $(pgrep -f virtax-vmm); do tr '\0' ' ' < /proc/$p/cmdline | cut -c1-200; echo; done; exit; }
  t=$(now); [ $how = still ] && sudo kill -STOP $pid; vx machine resume $m > /dev/null 2>&1 & sleep .3; [ $how = still ] || wait; sudo kill -9 $pid; fill; fi
last=; for _ in $(seq 400); do s=$(get t$how$n); [ "$s" = "$last" ] || { echo "$(awk "BEGIN { printf \"%.2f\", $(now) - $t }") s: $s"; last=$s; }; [[ $s = *" running running "* ]] && [ $(awk "BEGIN { print ($(now) - $t > 9) }") = 1 ] && break; sleep .05; done
echo "TRY | $how | $full | $n | ended at: $(get t$how$n)"; for x in $(vx --json machine list | jq -r '.. | objects | select(.phase?) | .id'); do vx machine stop $x --force --wait > /dev/null 2>&1; vx machine remove $x --disks all > /dev/null 2>&1; done
E2
b on 'cat > try' < /tmp/try; for n in 1 2 3; do for how in stop still goes; do b on "timeout 150 bash try $how $n full"; done; done; for how in stop still goes; do b on "timeout 150 bash try $how 9 empty"; done
b on "sudo journalctl -u virtax-worker --no-pager -o cat | sed 's/\x1b\[[0-9;]*m//g' | grep -E 'WARN|ERROR' | cut -c1-300 | tail -30"
