# What the kernel of this computer does to the memory of a virtual server while that runs (sourced). Each time it moves, splits, joins or
# takes away a piece, it tells KVM first, and that is what is counted here. For the server that `vm` names.
traces=/sys/kernel/tracing/instances
# where_it_lies: from where to where the server's memory lies in the program that runs it
where_it_lies() { sudo cat "/proc/${1:-$(cat "$vm/qemu.pid")}/maps" | python3 -c 'import re,sys
print(*max(((int(a, 16), int(b, 16)) for a, b in re.findall(r"^([0-9a-f]+)-([0-9a-f]+) rw", sys.stdin.read(), re.M)), key=lambda r: r[1] - r[0]))'; }
watch_it() {
  local from to; read -r from to < <(where_it_lies); echo "$from $to" > "$vm/lies"; local at=$traces/server${address##*.}
  sudo sh -c "mountpoint -q /sys/kernel/tracing || mount -t tracefs none /sys/kernel/tracing; mkdir -p $at; cd $at && echo 0 > tracing_on && echo boot > trace_clock && echo 20000 > buffer_size_kb
    echo 'start >= $from && start < $to' > $at/events/kvm/kvm_unmap_hva_range/filter || exit 1
    echo 1 > $at/events/kvm/kvm_unmap_hva_range/enable
    echo 'hist:keys=common_pid.execname:sort=hitcount.descending if start >= $from && start < $to' > $at/events/kvm/kvm_age_hva/trigger
    echo 'hist:keys=common_pid.execname:sort=hitcount.descending if start >= $from && start < $to' > $at/events/kvm/kvm_unmap_hva_range/trigger
    echo 'hist:keys=common_stacktrace:sort=hitcount.descending if start >= $from && start < $to' >> $at/events/kvm/kvm_unmap_hva_range/trigger
    echo 1 > $at/tracing_on" || echo "NOT WATCHED: $(sudo ls /sys/kernel/tracing/events/kvm | tr '\n' ' ')"
}
hits() { sudo cat "$traces/server${address##*.}/events/kvm/$1/hist" 2> /dev/null | awk '/^    Hits:/ { print $2; exit }'; }
moved() { echo "$(hits kvm_unmap_hva_range) $(hits kvm_age_hva)"; }
# who_moved: which program or thread of the kernel it was, and by which way through the kernel
who_moved() { sudo cat "$traces/server${address##*.}/events/kvm/kvm_unmap_hva_range/hist" | awk '/common_pid/ && !/^#/ { sub(/ *\[[ 0-9]*\]/, ""); n[$3] += $NF } END { for (k in n) print "  " n[k], k }' | sort -rn | awk -v most="${1:-8}" 'NR <= most'; }
# The kernel's own steps are left out: what remains is who wanted it.
by_which_way() { sudo cat "$traces/server${address##*.}/events/kvm/kvm_unmap_hva_range/hist" | awk -v most="${1:-6}" '/^\{ common_stacktrace/ { way = ""; next } /^ +[a-z_].*\+0x/ { sub(/\+0x.*/, "", $1); if ($1 !~ /notifier|^rmap|^asm_|^ret_from|^exc_|handle_|alloc_pages|^kthread$|do_syscall|entry_SYSCALL/) way = way " < " $1; next } /^\} hitcount/ { if (n++ < most) print "  " $NF ": " substr(way, 4, 330) }'; }
# moved_when: at which second of this computer's time how many pieces, from the time given on
moved_when() { sudo cat "$traces/server${address##*.}/trace" | awk -v from="$1" 'match($0, / [0-9]+\.[0-9]+: kvm_unmap/) { t = substr($0, RSTART + 1, RLENGTH - 12) + 0; if (t >= from) { who = $1; sub(/-[0-9]+$/, "", who); n[int(t) " " who]++ } } END { for (k in n) print k, n[k] }' | sort -n; }
