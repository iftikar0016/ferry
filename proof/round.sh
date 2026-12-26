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
# Its network rules go with it: one address it may not reach, and one it may.
outside() {
  local shut open; shut=$(inside "$1" 'nc -z -w 4 1.1.1.1 443 && echo yes || echo no'); open=$(inside "$1" 'nc -z -w 8 8.8.8.8 443 && echo yes || echo no')
  echo "$2 reaches 1.1.1.1, which its rules forbid: $shut; 8.8.8.8: $open"; [ "$shut$open" = noyes ]
}
whole() {
  local said; said=$(inside "$1" "$(cat "$here/check.sh")"); echo "$2: $(tr '\n' ' ' <<<"$said")"
  outside "$1" "$2"; [ "$(awk 'NR==1{print $1}' <<<"$said")" = "$secret" ] && [ "$(grep -o ': OK' <<<"$said" | wc -l)" = 2 ] && grep -q 'log whole' <<<"$said"
}
net=$(vx --json network create --name round | id)
disk=$(vx --json disk from-image docker.io/library/alpine:3.22 --name round | id); vx disk wait "$disk"
machine=$(vx --json machine create "$disk" --name round --memory 512M --net eth0="$net" --egress "eth0=deny 1.1.1.1/32" -- sh -c "$(cat "$here/witness.sh")" | id)
vx machine wait "$machine" running
as_root ferry ready round --grace 3
sleep 3; secret=$(inside "$machine" 'cut -d" " -f1 /dev/shm/count')

sudo rm -rf $place; : > /tmp/links
for n in $(seq "$times"); do
  count=$(inside "$machine" 'cut -d" " -f2 /dev/shm/count')
  said=$(as_root ferry push round $place --yes --json 2> /tmp/said); grep -v '^Whoever' /tmp/said || true; echo "push $n: $(jq -c 'del(.link)' <<<"$said")"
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
vx machine pause "$three" --wait > /dev/null; vx machine resume "$three" --wait > /dev/null
whole "$three" "paused and resumed"
vx machine hibernate "$three" --wait > /dev/null; vx machine wake "$three" --wait > /dev/null
whole "$three" "hibernated and woken"
point=$(vx --json machine capture "$three" --name round | id); vx point wait "$point" && whole "$three" "captured"
vx machine stop "$three" --wait > /dev/null; vx machine start "$three" --wait > /dev/null
sleep 3; echo "stopped and started anew: $(inside "$three" 'cat /dev/shm/count; uname -r' | tr '\n' ' ')"
echo "left of ferry's: $(vx --json point list | jq --arg own "$point" '[.. | objects | select(.labels?.ferry? and .id != $own)] | length') points, $(vx --json disk list | jq '[.. | objects | select(.name? == "ferry")] | length') disks"
as_root ferry uninstall && ! command -v ferry && echo "ferry is removed; the machines run on: $(vx --json machine list | jq '[.. | objects | select(.phase? == "running")] | length')"
