# A server that can lose its power (sourced): a virtual one, on a computer of GitHub's, with a virtax cluster of its own in it.
# Its disk has a cache that forgets: what was written but not flushed is in the memory of nbdkit, and goes with it when
# `cut_power` kills both without a word. What was flushed stays. So it is as strict as a real disk with a real power cut.
vm=${VM:-/tmp/vm}; address=${ADDRESS:-198.51.100.1}; card=line${address##*.}; key=/tmp/vmkey; mkdir -p "$vm"
on() { ssh -q -i "$key" -o StrictHostKeyChecking=no -o UserKnownHostsFile=/dev/null -o ConnectTimeout=5 -o ServerAliveInterval=2 -o ServerAliveCountMax=3 "me@$address" "$@"; }
there() { on ". ~/virtax/env; $*"; }
# make_server: the server's disk with Ubuntu, and its line, on which this computer is the world outside
make_server() {
  # A virtual server on GitHub's computers, which are virtual themselves, and a machine in it: with AMD's processors that crawls.
  grep -q GenuineIntel /proc/cpuinfo || { echo "NOT TESTED | this computer has no processor of Intel's: $(grep -m1 'model name' /proc/cpuinfo | cut -d: -f2)"; exit 0; }
  { sudo apt-get update -qq && sudo apt-get install -y -qq qemu-system-x86 qemu-utils nbdkit cloud-image-utils; } > "$vm/apt" 2>&1 || { tail -5 "$vm/apt"; exit 1; }; sudo chmod a+rw /dev/kvm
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
  rm -f "$vm/nbd" "$vm"/*.pid; nbdkit -U "$vm/nbd" -P "$vm/nbdkit.pid" --filter=cache file "$vm/disk" cache=writeback
  qemu-system-x86_64 -enable-kvm -cpu host -smp 3 -m "${MEMORY:-9G}" -display none -serial "file:$vm/console" -pidfile "$vm/qemu.pid" -daemonize \
    -drive "file=nbd:unix:$vm/nbd,format=raw,if=virtio,cache=none" -drive "file=$vm/seed,format=raw,if=virtio" -device virtio-rng-pci \
    -netdev tap,id=line,ifname=$card,script=no,downscript=no -device virtio-net-pci,netdev=line,csum=off,guest_csum=off,gso=off,host_tso4=off,host_tso6=off,host_ecn=off,host_ufo=off,guest_tso4=off,guest_tso6=off,guest_ecn=off,guest_ufo=off,mac=52:54:00:00:00:0${address##*.}
  for _ in $(seq 90); do on true && return; sleep 1; done; echo "the server does not come up"; tail -20 "$vm/console"; return 1
}
# Its card leaves nothing to the other end, such as a checksum, as a card with a cable does not.
# Both at the same moment, with what they hold in their memory.
cut_power() { kill -9 "$(cat "$vm/qemu.pid")" "$(cat "$vm/nbdkit.pid")"; while pgrep -f "nbdkit -U $vm/|$vm/qemu.pid" > /dev/null; do sleep .05; done; }
