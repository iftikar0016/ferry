# What the tests of a visit share (sourced): one computer with a virtax cluster, and a small world outside of it.
root=$(cd "$(dirname "${BASH_SOURCE[0]}")/../.." && pwd); moving=$root/proof/move
id() { jq -r .id; }
as_root() { sudo --preserve-env=VIRTAX_API,VIRTAX_API_KEY,FERRY_STEPS,FERRY_TRIAL "$@"; }
world() { sudo ip netns exec world "$@"; }
phase() { vx --json machine list | jq -r "[.. | objects | select(.name? == \"$1\") | .phase][0] // \"none\""; }
ready() { for _ in $(seq 400); do vx machine exec "$1" -- test -e /dev/shm/ready 2> /dev/null < /dev/null && return; sleep .5; done; echo "Postgres never came up in $1"; vx machine exec "$1" -- tail -5 /var/log/pg.log < /dev/null; return 1; }
public() { local i; i=$(vx --json port allocate ports tcp); vx port route "$(id <<< "$i")" --to "$1:eth0:$2" > /dev/null; jq -r .port <<< "$i"; }
# postgres NAME [MEMORY]: a machine with Postgres at work; its id is in $machine, its public port in $p
postgres() {
  net=${net:-$(vx --json network create --name visits | id)}; disk=${disk:-$(vx --json disk from-image docker.io/library/postgres:17 --name visits | id)}; vx disk wait "$disk" > /dev/null
  local copy; copy=$(vx --json disk copy "$disk" --name "$1" | id); vx disk wait "$copy" > /dev/null
  machine=$(vx --json machine create "$copy" --name "$1" --memory "${2:-1G}" --net eth0="$net" -- bash -c "$(cat "$root/proof/postgres-small.sh")" | id); vx machine wait "$machine" running > /dev/null
  ready "$machine"; p=$(public "$machine" 5432); world python3 "$moving/db.py" 198.51.100.1 "$p" wait
}
clients() { world env PATIENCE="${3:-45}" python3 "$moving/db.py" 198.51.100.1 "$p" "$1" "${2:-4}"; }
