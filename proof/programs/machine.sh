# Machines with programs nobody changed (sourced after proof/visit/one.sh or proof/move/both.sh): nginx and redis from their own
# images, OpenSSH as Debian ships it, each with the settings it comes with.
declare -A image=([nginx]=docker.io/library/nginx:1.29 [redis]=docker.io/library/redis:8 [openssh]=docker.io/library/debian:trixie) inner=([nginx]=80 [redis]=6379 [openssh]=22)
declare -A runs=(
  [nginx]='cd /usr/share/nginx/html; [ -e large.sha ] || { dd if=/dev/urandom of=large bs=1M count=64 2> /dev/null; sha256sum large > large.sha; }; exec /docker-entrypoint.sh nginx -g "daemon off;"'
  [redis]='exec docker-entrypoint.sh redis-server'
  [openssh]='[ -x /usr/sbin/sshd ] || { until apt-get update && apt-get install -y openssh-server; do sleep 2; done; } > /dev/null 2>&1; mkdir -p /run/sshd ~/.ssh; echo "$K" > ~/.ssh/authorized_keys; exec /usr/sbin/sshd -D')
[ -e /tmp/pk ] || ssh-keygen -q -t ed25519 -N '' -f /tmp/pk; export KEY=/tmp/pk
# program PROGRAM NAME [NET-ADDRESS]: its machine's id is in $machine and its public port in $p
program() {
  net=${net:-$(vx --json network create --name programs --range 10.64.7.0/24 | id)}; local disk; disk=$(vx --json disk from-image "${image[$1]}" --name "$2" | id); vx disk wait "$disk" > /dev/null
  machine=$(vx --json machine create "$disk" --name "$2" --memory 512M --net eth0="$net${3:+:$3}" --env K="$(cat /tmp/pk.pub)" -- sh -c "${runs[$1]}" | id); vx machine wait "$machine" running > /dev/null; p=$(public "$machine" "${inner[$1]}")
}
# up PROGRAM: waits until it answers from outside
up() {
  local how; for _ in $(seq 600); do
    case $1 in nginx) how=$(world curl -s -m 3 "http://198.51.100.1:$p/large.sha" | grep -c large);; redis) how=$(world bash -c "exec 3<> /dev/tcp/198.51.100.1/$p; echo PING >&3; timeout 2 head -c 5 <&3" 2> /dev/null | grep -c PONG);;
      openssh) how=$(world ssh -i /tmp/pk -p "$p" -o BatchMode=yes -o ConnectTimeout=3 -o StrictHostKeyChecking=no -o UserKnownHostsFile=/dev/null -o LogLevel=ERROR root@198.51.100.1 echo ferry 2> /dev/null | grep -c ferry);; esac
    [ "$how" = 1 ] && return; sleep .3; done; echo "$1 does not answer from outside"; vx machine list; return 1
}
version() { timeout 20 vx machine exec "$machine" -- sh -c 'nginx -v 2>&1 || redis-server --version || dpkg-query -W openssh-server' < /dev/null 2>&1 | grep -v 'not found' | head -1; }
serves() { rm -f /tmp/until; sudo ip netns exec world env KEY=/tmp/pk PATIENCE=60 python3 "$programs/clients.py" "$1" 198.51.100.1 "$p" /tmp/until > /tmp/clients 2>&1 & asks=$!; }
