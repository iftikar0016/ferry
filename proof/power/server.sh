# A server that can lose its power (sourced): a virtual one, on a computer of GitHub's, with a virtax cluster of its own in it.
# Its disk has a cache that forgets: what was written but not flushed is in the memory of nbdkit, and goes with it when
# `cut_power` kills both without a word. What was flushed stays. So it is as strict as a real disk with a real power cut.
vm=${VM:-/tmp/vm}; address=${ADDRESS:-198.51.100.1}; card=line${address##*.}; key=/tmp/vmkey; mkdir -p "$vm"
# With MOST=SECONDS no command there takes longer: a server that is broken may never answer.
on() { ${MOST:+timeout -k 5 $MOST} ssh -q -i "$key" -o StrictHostKeyChecking=no -o UserKnownHostsFile=/dev/null -o ConnectTimeout=5 -o ServerAliveInterval=2 -o ServerAliveCountMax=3 "me@$address" "$@"; }
there() { on ". ~/virtax/env; $*"; }
# Its memory is set aside before it starts, in large pages that the kernel of this computer never moves, splits, joins or takes away.
# With RAM=ordinary it is like that of any program. On GitHub's computers at Microsoft machines then come upon wrong contents (disturbed.sh).
set_aside() {
  [ "${RAM:-}" != ordinary ] || { echo "the memory of server ${address##*.} is ordinary"; return; }
  local need=$(($(numfmt --from=iec "${MEMORY:-9G}") / 2097152)) had; had=$(cat /proc/sys/vm/nr_hugepages)
  for _ in 1 2 3 4 5; do sudo sh -c "sync; echo 3 > /proc/sys/vm/drop_caches; echo 1 > /proc/sys/vm/compact_memory; echo $((had + need)) > /proc/sys/vm/nr_hugepages"; [ "$(cat /proc/sys/vm/nr_hugepages)" -lt $((had + need)) ] || { echo "the memory of server ${address##*.} is set aside: $need large pages"; return; }; sleep 1; done
  echo "NOT TESTED | this computer has no $need large pages to set aside: $(($(cat /proc/sys/vm/nr_hugepages) - had))"; exit 1
}
# make_server: the server's disk with Ubuntu, and its line, on which this computer is the world outside
make_server() {
  # A virtual server on GitHub's computers, which are virtual themselves, and a machine in it: with AMD's processors that crawls.
  grep -q GenuineIntel /proc/cpuinfo || { echo "NOT TESTED | this computer has no processor of Intel's: $(grep -m1 'model name' /proc/cpuinfo | cut -d: -f2)"; exit 1; }
  { sudo apt-get update -qq && sudo apt-get install -y -qq qemu-system-x86 qemu-utils nbdkit cloud-image-utils; } > "$vm/apt" 2>&1 || { tail -5 "$vm/apt"; exit 1; }; sudo chmod a+rw /dev/kvm; set_aside
  [ -e "$key" ] || ssh-keygen -q -t ed25519 -N '' -f "$key"
  [ -e /tmp/ubuntu.img ] || curl -fsSL -o /tmp/ubuntu.img https://cloud-images.ubuntu.com/releases/26.04/release/ubuntu-26.04-server-cloudimg-amd64.img
  qemu-img convert -O raw /tmp/ubuntu.img "$vm/disk"; truncate -s 60G "$vm/disk"
  printf '#cloud-config\nusers: [{name: me, sudo: "ALL=(ALL) NOPASSWD:ALL", shell: /bin/bash, ssh_authorized_keys: ["%s"]}]\nhostname: server%s\n' "$(cat "$key.pub")" "${address##*.}" > "$vm/user"
  printf 'version: 2\nethernets:\n  one:\n    match: {name: "en*"}\n    addresses: [%s/24]\n    routes: [{to: default, via: 198.51.100.2}]\n    nameservers: {addresses: [1.1.1.1, 8.8.8.8]}\n' $address > "$vm/net"
  cloud-localds --network-config="$vm/net" "$vm/seed" "$vm/user"
  # All such servers hang at one switch, `out0`, and this computer is at it as well.
  [ -e /sys/class/net/out0 ] || { sudo ip link add out0 type bridge; sudo ip addr add 198.51.100.2/24 dev out0; sudo ip link set out0 up; sudo sysctl -qw net.ipv4.ip_forward=1
    sudo iptables -I FORWARD -i out0 -j ACCEPT; sudo iptables -I FORWARD -o out0 -j ACCEPT; sudo iptables -t nat -I POSTROUTING -s 198.51.100.0/24 ! -o out0 -j MASQUERADE; }
  sudo ip tuntap add $card mode tap user "$USER"; sudo ip link set $card master out0 up
}
power_on() {
  # The kernel lets go of the line a moment after the program that had it is gone. Started too soon, the new one ends at once.
  for _ in $(seq 100); do [ "$(cat "/sys/class/net/$card/carrier" 2> /dev/null)" = 1 ] || break; sleep .1; done
  rm -f "$vm/nbd" "$vm"/*.pid; nbdkit -U "$vm/nbd" -P "$vm/nbdkit.pid" --filter=cache file "$vm/disk" cache=writeback
  local ram=(); [ "${RAM:-}" = ordinary ] || ram=(-object "memory-backend-memfd,id=ram,size=${MEMORY:-9G},hugetlb=on,hugetlbsize=2M,prealloc=on" -machine memory-backend=ram)
  for _ in $(seq 20); do qemu-system-x86_64 -enable-kvm -cpu "${CPU:-host}" -smp 3 -m "${MEMORY:-9G}" "${ram[@]}" -display none -serial "file:$vm/console" -pidfile "$vm/qemu.pid" -monitor "unix:$vm/monitor,server=on,wait=off" -daemonize \
    -drive "file=nbd:unix:$vm/nbd,format=raw,if=virtio,cache=none" -drive "file=$vm/seed,format=raw,if=virtio" -device virtio-rng-pci \
    -netdev tap,id=line,ifname=$card,script=no,downscript=no -device virtio-net-pci,netdev=line,csum=off,guest_csum=off,gso=off,host_tso4=off,host_tso6=off,host_ecn=off,host_ufo=off,guest_tso4=off,guest_tso6=off,guest_ecn=off,guest_ufo=off,mac=52:54:00:00:00:0${address##*.} 2> "$vm/qemu.says" && break; sleep .5; done; [ -e "$vm/qemu.pid" ] || { echo "the virtual server is not started: $(cat "$vm/qemu.says")"; return 1; }
  for _ in $(seq 90); do on true && return; sleep 1; done; echo "the server does not come up"; what_it_does; return 1
}
ask() { python3 -c 'import socket,sys,time
s=socket.socket(socket.AF_UNIX); s.connect(sys.argv[1]); s.settimeout(2)
for word in sys.argv[2:]:
    s.sendall(word.encode()+b"\n"); time.sleep(1)
    try: print(s.recv(1<<20).decode(errors="replace"))
    except TimeoutError: pass' "$vm/monitor" "$@"; }
# What a server does that says nothing: whether it answers at all, where its processors are, what its kernel says, and, started
# once more, what it had written down before.
what_it_does() {
  echo "--- ping"; ping -c 3 -W 2 "$address" | tail -3; echo "--- its processors here"; top -b -H -n 1 -p "$(cat "$vm/qemu.pid")" | tail -n +7 | head -8; dmesg 2> /dev/null | tail -5; sudo dmesg | tail -5
  echo "--- its state"; ask 'info status' 'info registers -a' 'info registers -a' | grep -aE 'status|CPU#|RIP|HLT' | cut -c1-160; local size; size=$(stat -c %s "$vm/console"); ask 'sendkey alt-sysrq-l' 'sendkey alt-sysrq-w' 'sendkey alt-sysrq-m' > /dev/null; sleep 5
  echo "--- its console before"; head -c "$size" "$vm/console" | tail -25 | cut -c1-200; echo "--- what its kernel says when asked"; tail -c +"$size" "$vm/console" | cut -c1-200 | head -150
  sleep 20; kill -9 "$(cat "$vm/qemu.pid")"; sleep 1; kill "$(cat "$vm/nbdkit.pid")"; while pgrep -f "nbdkit -U $vm/" > /dev/null; do sleep .1; done; cp "$vm/console" "$vm/console.before"
  [ -z "${ONCE:-}" ] || return; ONCE=1 power_on || return; echo "--- the start before, as it wrote it down"; on "sudo journalctl -b -1 --no-pager -o short-monotonic | grep -vE 'snapd|cloud-init|audit' | tail -120" | cut -c1-260
}
# Its card leaves nothing to the other end, such as a checksum, as a card with a cable does not.
# Both at the same moment, with what they hold in their memory.
cut_power() { kill -9 "$(cat "$vm/qemu.pid")" "$(cat "$vm/nbdkit.pid")"; while pgrep -f "nbdkit -U $vm/|$vm/qemu.pid" > /dev/null; do sleep .05; done; }
