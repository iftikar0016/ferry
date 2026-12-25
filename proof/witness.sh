# The program of a machine that can tell afterwards whether anything of it was lost: a secret and a counter that are in
# its memory alone, a file of random bytes in memory and one on disk with their hashes, and a log on disk of every count.
T=$(head -c8 /dev/urandom | od -An -tx1 | tr -d ' \n')
dd if=/dev/urandom of=/dev/shm/blob bs=1M count="${MEM:-8}" 2>/dev/null
dd if=/dev/urandom of=/root/blob bs=1M count="${DISK:-8}" 2>/dev/null
sha256sum /dev/shm/blob /root/blob > /dev/shm/sums; sync
: > /root/log; i=0
while :; do i=$((i+1)); echo "$T $i" > /dev/shm/count; echo "$T $i" >> /root/log; sleep 0.2; done
