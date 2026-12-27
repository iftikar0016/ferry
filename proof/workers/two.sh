# Two virtual servers on this computer with one virtax cluster on both (sourced): `a` has the control node, the way in from
# outside and a worker, `b` a worker alone. Their disks are in a store that both reach over NVMe, which virtax asks for.
. "$(dirname "${BASH_SOURCE[0]}")/../power/server.sh"; export MEMORY=${MEMORY:-6G}
a() { vm=/tmp/vm-a address=198.51.100.1 card=line1; "$@"; }
b() { vm=/tmp/vm-b address=198.51.100.3 card=line3; "$@"; }
make_two() {
  mkdir -p /tmp/vm-a /tmp/vm-b; a make_server; b make_server; a power_on || return 1; b power_on || return 1; local pool=00000000-0000-4000-8000-0000000000aa
  a on 'sudo apt-get update -qq; sudo apt-get install -y -qq jq linux-modules-extra-$(uname -r) > /dev/null 2>&1; truncate -s 256G pool; d=$(sudo losetup -f --show pool); sudo modprobe -a nvmet nvmet-tcp loop && sudo bash -s' <<X
c=/sys/kernel/config/nvmet; mountpoint -q /sys/kernel/config || mount -t configfs none /sys/kernel/config; mkdir -p \$c/subsystems/nqn.test:ferry/namespaces/1 \$c/ports/1; echo 1 > \$c/subsystems/nqn.test:ferry/attr_allow_any_host
echo -n \$(losetup -j /home/me/pool | cut -d: -f1) > \$c/subsystems/nqn.test:ferry/namespaces/1/device_path; echo $pool > \$c/subsystems/nqn.test:ferry/namespaces/1/device_nguid; echo 1 > \$c/subsystems/nqn.test:ferry/namespaces/1/enable
echo tcp > \$c/ports/1/addr_trtype; echo ipv4 > \$c/ports/1/addr_adrfam; echo 198.51.100.1 > \$c/ports/1/addr_traddr; echo 4420 > \$c/ports/1/addr_trsvcid; ln -s \$c/subsystems/nqn.test:ferry \$c/ports/1/subsystems/
X
  a on "mkdir -p ~/virtax ~/.ssh; cat > ~/.ssh/id_ed25519; chmod 600 ~/.ssh/id_ed25519; ssh-keyscan -H 198.51.100.1 198.51.100.3 >> ~/.ssh/known_hosts 2> /dev/null" < "$key"
  b on "sudo apt-get update -qq; sudo apt-get install -y -qq jq > /dev/null 2>&1"
  a on 'cat > ~/virtax/cluster.toml' <<X
[release]
url = "https://storage.googleapis.com/virtax-releases"
version = "latest"
[cluster]
name_servers = ["1.1.1.1", "8.8.8.8"]
[[cluster.ranges]]
name = "ports"
use = "ports"
blocks = ["198.51.100.1/32"]
only = [{ from = 30000, to = 32767 }]
[[cluster.ranges]]
name = "hosts"
use = "hosts"
blocks = ["198.51.100.1/32"]
[cluster.worker.storage.target]
paths = ["198.51.100.1:4420"]
subsystem = "nqn.test:ferry"
[cluster.worker.storage.pools.shared]
nguid = "$pool"
[[control]]
name = "ctl-0"
ssh = "me@198.51.100.1"
at = "198.51.100.1"
$(for w in "a 1 1" "b 3 2"; do set -- $w; printf '[[worker]]\nname = "worker-%s"\nssh = "me@198.51.100.%s"\nat = "198.51.100.%s"\noutside = "%s"\n[worker.storage.target]\nhost_nqn = "nqn.2014-08.test:worker-%s"\nhost_id = "00000000-0000-4000-8000-00000000000%s"\n' $1 $2 $2 "$($1 on 'ip -4 route get 1.1.1.1' | grep -oE 'dev [^ ]+' | cut -d' ' -f2)" $1 $3; done)
[[ingress]]
name = "ingress-0"
ssh = "me@198.51.100.1"
at = "198.51.100.1"
addresses = ["198.51.100.1"]
X
  a on 'cd ~/virtax; r=https://storage.googleapis.com/virtax-releases; curl -fsSL -o virtax-install $r/latest/virtax-install-linux-x86_64 && chmod +x virtax-install && ./virtax-install up cluster.toml > up.log 2>&1 || { tail -30 up.log; exit 1; }; tail -2 up.log; curl -fsSL $r/install-vx.sh | sh > /dev/null; umask 077; printf "export VIRTAX_API=198.51.100.1 VIRTAX_API_KEY=%s PATH=\"\$HOME/.local/bin:\$PATH\"\n" "$(cat .virtax-state/api-key)" > env; scp -q env me@198.51.100.3:/tmp/env' || return 1
  b on 'mkdir -p ~/virtax; mv /tmp/env ~/virtax/env; curl -fsSL https://storage.googleapis.com/virtax-releases/install-vx.sh | sh > /dev/null'
}
