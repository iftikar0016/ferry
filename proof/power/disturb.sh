#!/usr/bin/env bash
# Disturbs the memory of virtual servers in a way the kernel of any computer does by itself now and then, only more often.
#   disturb.sh HOW SECONDS PID,FROM,TO...
#     quiet      nothing                                     browser   programs take much memory and give it back, and files are read
#     compact    the kernel moves pages together             split     it splits the large pages      join   it joins small ones again
#     churn      it splits and joins all the time (transplant's test)
set -uo pipefail; how=$1 seconds=$2; shift 2; until=$((SECONDS + seconds)); thp=/sys/kernel/mm/transparent_hugepage
case $how in
  quiet) sleep "$seconds";;
  browser) while [ $SECONDS -lt $until ]; do for _ in 1 2 3; do python3 -c 'import mmap,time
m = [mmap.mmap(-1, 64 << 20) for _ in range(12)]
for x in m:
    x.madvise(mmap.MADV_HUGEPAGE)
    for i in range(0, len(x), 4096): x[i] = 1
time.sleep(1)' & done; cat /usr/bin/* /usr/lib/x86_64-linux-gnu/* > /dev/null 2>&1; wait; done;;
  compact) while [ $SECONDS -lt $until ]; do sudo sh -c 'echo 1 > /proc/sys/vm/compact_memory'; sleep 1; done;;
  split|join|churn) was=$(for f in enabled khugepaged/{scan_sleep_millisecs,alloc_sleep_millisecs,pages_to_scan}; do echo "$f=$(grep -oE '\[[a-z]+\]' $thp/$f | tr -d '[]' | grep . || cat $thp/$f)"; done)
    [ -d /sys/kernel/debug/kvm ] || sudo mount -t debugfs none /sys/kernel/debug
    if [ $how = split ]; then sudo sh -c "echo never > $thp/enabled"; else sudo sh -c "cd $thp; echo always > enabled; cd khugepaged; echo 10 > scan_sleep_millisecs; echo 10 > alloc_sleep_millisecs; echo 65536 > pages_to_scan"; fi
    while [ $SECONDS -lt $until ]; do [ $how = join ] || for p in "$@"; do IFS=, read -r pid from to <<< "$p"; sudo sh -c "$(printf 'echo %d,0x%x,0x%x > /sys/kernel/debug/split_huge_pages' "$pid" "$from" "$to")" 2> /dev/null; done; sleep 3; done
    for f in $was; do sudo sh -c "echo ${f#*=} > $thp/${f%%=*}"; done;;
  *) echo "it cannot disturb so: $how"; exit 1;;
esac
