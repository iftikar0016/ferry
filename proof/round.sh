#!/usr/bin/env bash
# The whole way in one cluster: a machine is made, made ready, pushed while it runs, pushed again, landed, pushed from
# where it landed and landed once more. What landed is then treated like any other machine of virtax's.
#
#   proof/round.sh [TIMES]      in a cluster of one worker, such as proof/cluster.sh makes, with its key in the environment
set -euo pipefail
here=$(cd "$(dirname "$0")" && pwd) times=${1:-5} place=/srv/round
as_root() { sudo --preserve-env=VIRTAX_API,VIRTAX_API_KEY,FERRY_STEPS "$@"; }
id() { jq -r '.id'; }
inside() { timeout 60 vx machine exec "$1" -- sh -c "$2" < /dev/null; }
whole() {
  local said; said=$(inside "$1" "$(cat "$here/check.sh")"); echo "$2: $(tr '\n' ' ' <<<"$said")"
  [ "$(awk 'NR==1{print $1}' <<<"$said")" = "$secret" ] && [ "$(grep -o ': OK' <<<"$said" | wc -l)" = 2 ] && grep -q 'log whole' <<<"$said"
}
net=$(vx --json network create round | id)
disk=$(vx --json disk from-image docker.io/library/alpine:3.22 --name round | id); vx disk wait "$disk"
machine=$(vx --json machine create "$disk" --name round --memory 512M --net eth0="$net" -- sh -c "$(cat "$here/witness.sh")" | id)
vx machine wait "$machine" running
as_root ferry ready round --grace 3
sleep 3; secret=$(inside "$machine" 'cut -d" " -f1 /dev/shm/count')

sudo rm -rf $place; : > /tmp/links
for n in $(seq "$times"); do
  count=$(inside "$machine" 'cut -d" " -f2 /dev/shm/count')
  said=$(as_root ferry push round $place --yes --json 2> /dev/null); echo "push $n: $(jq -c 'del(.link)' <<<"$said")"
  sudo cp $place/round.bill "$place/round-$n.bill"
  key=$(jq -r .link <<<"$said"); echo "$place#round-$n.${key##*.} $count $secret" >> /tmp/links
done
whole "$machine" "the machine that was pushed runs on"
"$here/land-all.sh" /tmp/links

# From where it landed, on to the next: as another cluster would.
link=$(tail -1 /tmp/links | cut -d' ' -f1)
as_root ferry land "$link" --as round-two; two=$(vx --json machine list | jq -r '.. | objects | select(.name? == "round-two") | .id')
whole "$two" "landed"
link=$(as_root ferry push round-two $place --yes --json 2> /dev/null | jq -r .link)
as_root ferry land "$link" --as round-three; three=$(vx --json machine list | jq -r '.. | objects | select(.name? == "round-three") | .id')
whole "$three" "landed, pushed from there and landed again"

# What virtax does with its machines it does with this one.
vx machine pause "$three" > /dev/null && vx machine resume "$three" > /dev/null && whole "$three" "paused and resumed"
vx machine hibernate "$three" > /dev/null; vx machine wait "$three" hibernated > /dev/null; vx machine wake "$three" > /dev/null; vx machine wait "$three" running > /dev/null
whole "$three" "hibernated and woken"
point=$(vx --json machine capture "$three" --name round | id); vx point wait "$point" && whole "$three" "captured"
vx machine stop "$three" > /dev/null; vx machine wait "$three" stopped > /dev/null; vx machine start "$three" > /dev/null; vx machine wait "$three" running > /dev/null
sleep 3; echo "stopped and started anew: $(inside "$three" 'cat /dev/shm/count; uname -r' | tr '\n' ' ')"
echo "nothing of ferry's is left: $(vx --json point list | jq '[.. | objects | select(.labels?.ferry?)] | length') points, $(vx --json disk list | jq '[.. | objects | select(.name? == "ferry")] | length') disks"
as_root ferry uninstall && ! command -v ferry && echo "ferry is removed; the machines run on: $(vx --json machine list | jq '[.. | objects | select(.phase? == "running")] | length')"
