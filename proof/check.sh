# Runs inside a witness (proof/witness.sh) and says whether it is still the same machine: its secret and its count from
# memory; its two files, one in memory and one on disk, read again from below the cache; and its log on disk, in which a
# lost or doubled write would show as a gap.
cat /dev/shm/count
sync; echo 3 > /proc/sys/vm/drop_caches
sha256sum -c /dev/shm/sums 2>&1 | tr '\n' ' '
awk '{ if ($2 != NR) bad = 1; if (!($1 in seen)) { seen[$1] = 1; n++ } } END { print "log", (!bad && n == 1) ? "whole" : "BROKEN", NR }' /root/log
