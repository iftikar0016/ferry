#!/usr/bin/env bash
# Makes this computer a virtax cluster of one server. For a computer that is thrown away afterwards, such as one of
# GitHub's: it changes the network, installs a kernel module and lets this user sign in here without asking.
#
#   proof/cluster.sh [VERSION]     then:  . ~/virtax/env
set -euo pipefail
version=${1:-latest}
releases=https://storage.googleapis.com/virtax-releases
mkdir -p ~/virtax && cd ~/virtax

read -r card addr < <(ip -4 route get 1.1.1.1 | awk '{for(i=1;i<NF;i++){if($i=="dev")d=$(i+1);if($i=="src")s=$(i+1)}} END{print d,s}')
card=${CARD:-$card} addr=${ADDR:-$addr}
[ -e /dev/kvm ] || { echo "this computer has no /dev/kvm"; exit 1; }
free=$(df --output=avail -B1G /var/lib | tail -1)
[ "$free" -ge 24 ] || { echo "this computer has $free GiB free: with less than 20, a virtax worker holds every write of its machines back"; exit 1; }

# The installer reaches its servers over SSH, also when the server is this computer.
mkdir -p ~/.ssh && chmod 700 ~/.ssh && chmod go-w ~
[ -f ~/.ssh/id_ed25519 ] || ssh-keygen -q -t ed25519 -N '' -f ~/.ssh/id_ed25519
cat ~/.ssh/id_ed25519.pub >> ~/.ssh/authorized_keys && chmod 600 ~/.ssh/authorized_keys
sudo systemctl start ssh
ssh-keyscan -H "$addr" >> ~/.ssh/known_hosts 2>/dev/null

# Docker, which GitHub's computers have, lets nothing through that it does not know.
sudo sysctl -qw net.ipv4.conf.all.rp_filter=2
sudo iptables -I FORWARD -s 10.64.0.0/10 -j ACCEPT
sudo iptables -I FORWARD -d 10.64.0.0/10 -m conntrack --ctstate RELATED,ESTABLISHED -j ACCEPT

from=$releases/latest; [ "$version" = latest ] || from=$releases/releases/$version
curl -fsSL -o virtax-install "$from/virtax-install-linux-x86_64"
curl -fsSL "$from/SHA256SUMS" | grep ' virtax-install-linux-x86_64$' | sed 's/ [^ ]*$/ virtax-install/' | sha256sum -c --quiet
chmod +x virtax-install
# The pool is a file that takes room only as it is written, and a pool gives room to a worker by the 64 GiB.
cat > cluster.toml <<TOML
[release]
url = "$releases"
version = "$version"
[cluster]
ssh = "$USER@$addr"
at = "$addr"
name_servers = ["1.1.1.1", "8.8.8.8"]
[[cluster.ranges]]
name = "ports"
use = "ports"
blocks = ["$addr/32"]
only = [{ from = 30000, to = 32767 }]
[[cluster.ranges]]
name = "hosts"
use = "hosts"
blocks = ["$addr/32"]
[cluster.worker]
outside = "$card"
[[control]]
name = "ctl-0"
[[worker]]
name = "worker-0"
[worker.storage.pools.local]
file = "/var/lib/virtax/pool.img"
size = "${POOL:-128GiB}"
[[ingress]]
name = "ingress-0"
addresses = ["$addr"]
TOML
./virtax-install up cluster.toml
curl -fsSL "$releases/install-vx.sh" | sh > /dev/null
key=$(cat .virtax-state/api-key)
[ -z "${GITHUB_ACTIONS:-}" ] || echo "::add-mask::$key"
# Which virtax really runs here: `vx` is always the newest one and says nothing of it, but each version has the number of its build.
runs=$(VIRTAX_API=$addr VIRTAX_API_KEY=$key "$HOME/.local/bin/vx" cluster version | head -1)
if [ "$version" != latest ]; then
  build=$(curl -fsSL "$from/manifest.json" | sed -n 's/^ *"cluster": "\([0-9a-f]*\)".*/\1/p')
  [ -n "$build" ] && [[ $runs == *"$build"* ]] || { echo "virtax $version was asked for (build $build), and it is not what runs here: $runs"; exit 1; }
fi
echo "virtax $version was asked for: $runs"
umask 077
printf 'export VIRTAX_API=%s VIRTAX_API_KEY=%s PATH="$HOME/.local/bin:$PATH"\n' "$addr" "$key" > env
