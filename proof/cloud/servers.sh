#!/usr/bin/env bash
# The servers at Google Cloud for proof/cloud/test.sh: made, used and deleted from the computer you sit at, with `gcloud`.
#
#   servers.sh plan              which servers, for how long, and what they cost. Asks Google for nothing
#   servers.sh up yes            makes them. This costs money
#   servers.sh test FERRY.TAR.GZ [PART...]    starts the test on them. It goes on when this computer sleeps or loses its line
#   servers.sh watch             shows how it goes, deletes the old server when the test asks for that, and fetches the results
#   servers.sh down              deletes everything that `up` made, and says what is left
#   servers.sh left              says what is left. Deletes nothing
#
# Three things see to it that nothing goes on costing: `watch` deletes everything once the test has ended or HOURS are over;
# `down` does it at any time; and if this computer is off, Google itself deletes each server, with its disk, HOURS after it was
# made. Only what has one of the names below and the label of this test is ever deleted.
set -uo pipefail; cd "$(dirname "$0")" || exit
HOURS=${HOURS:-4} LABEL=ferry-cloud-test NET=ferry-test-net OUT=${OUT:-$PWD/out} IMAGE=ubuntu-2604-lts-amd64
# name, zone, type, disk, GiB, whether machines run in it, dollars an hour for the type, and for a GiB of the disk
SERVERS='ferry-test-old us-central1-a n2-standard-8 pd-balanced 100 nested 0.388472 0.000136986
ferry-test-new us-east1-b n4d-standard-8 hyperdisk-balanced 100 nested 0.3388 0.000109589
ferry-test-front us-east4-a e2-standard-2 pd-balanced 20 plain 0.0755 0.000136986
ferry-test-clients us-east4-c e2-standard-2 pd-balanced 20 plain 0.0755 0.000136986'
GIB=${GIB:-150} # that may go from one server to another
case ${1:-} in up|test|watch|down|left) PROJECT=${PROJECT:-$(gcloud config get-value project 2> /dev/null)}; [ -n "$PROJECT" ] || { echo "say which project: PROJECT=… $0 $1"; exit 1; };; esac
g() { gcloud --quiet --project "$PROJECT" compute "$@" < /dev/null; }
key=$OUT/key; mkdir -p "$OUT"; chmod 700 "$OUT"
address() { awk -v n="$1" '$1 == n { print $2 }' "$OUT/addresses"; }
s() { ssh -q -i "$key" -o IdentitiesOnly=yes -o StrictHostKeyChecking=accept-new -o UserKnownHostsFile="$OUT/known" -o ConnectTimeout=10 -o ServerAliveInterval=5 -o ServerAliveCountMax=6 "ferry@$(address "$1")" "${@:2}"; }
mine() { g instances list --filter="labels.purpose=$LABEL" --format='value(name,zone.basename())'; }

plan() {
  awk -v h="$HOURS" -v gib="$GIB" '{ hour = $7 + $5 * $8 + 0.005; all += hour; printf "%-19s %-14s %-15s %4d GiB %-19s $%.3f an hour\n", $1, $2, $3, $5, $4, hour }
    END { printf "all together $%.2f an hour: $%.2f for 2 hours, $%.2f for %s hours, after which Google deletes them\n", all, 2 * all, h * all, h
          printf "traffic, if it is %d GiB: $%.2f between regions, and $%.2f if Google counts it as going to the internet\n", gib, gib * .02, gib * .12
          printf "so at the most about $%.0f\n", h * all + gib * .12 + .5 }' <<< "$SERVERS"
}
left() {
  local n; n=$({ g instances list --filter='name~^ferry-test-' --format='value(name,zone.basename(),status)' && g disks list --filter='name~^ferry-test-' --format='value(name,zone.basename(),"disk")' && g networks list --filter="name=$NET" --format='value(name,"network")' && g firewall-rules list --filter="name~^ferry-test-" --format='value(name,"rule")'; }) || { echo "Google does not say what is left: ask again"; return 1; }
  [ -z "$n" ] && echo "nothing of this test is left" || { echo "still there:"; echo "$n"; return 1; }
}
down() {
  local try name zone found
  for try in 1 2 3 4; do
    # A server goes only with its name and its label. Its disk goes with it.
    if found=$(mine); then while read -r name zone; do [ -n "$name" ] || continue; grep -q "^$name $zone " <<< "$SERVERS" || { echo "$name has the label, and is none of ours: left alone"; continue; }; g instances delete "$name" --zone "$zone" > /dev/null 2>&1 & done <<< "$found"; wait; fi
    # A disk without its server should not be there. If one is, it has the server's name, and nobody uses it.
    while read -r name zone _; do g disks describe "$name" --zone "$zone" --format='value(users)' > "$OUT/.disk" 2> /dev/null && [ -z "$(tr -d '[:space:]' < "$OUT/.disk")" ] && g disks delete "$name" --zone "$zone" > /dev/null 2>&1; done <<< "$SERVERS"
    for name in ferry-test-ssh ferry-test-each-other; do g firewall-rules delete $name > /dev/null 2>&1; done
    while read -r _ zone _; do g networks subnets delete "ferry-test-${zone%-*}" --region "${zone%-*}" > /dev/null 2>&1 & done <<< "$SERVERS"; wait; g networks delete $NET > /dev/null 2>&1
    left && return; sleep 10
  done; echo "NOT ALL IS DELETED. Say it again: $0 down"; return 1
}
up() {
  [ "${1:-}" = yes ] || { plan; echo "This costs money. To make them: $0 up yes"; exit 1; }
  left || { echo "first: $0 down"; exit 1; }
  local me name zone type disk size kind n=0 more; me=$(dig +short -4 TXT o-o.myaddr.l.google.com @ns1.google.com | tr -d '"'); [[ $me =~ ^[0-9.]+$ ]] || { echo "no address of this computer's: $me"; exit 1; }
  plan; rm -f "$OUT"/{key,key.pub,known,addresses,began,ended}; ssh-keygen -q -t ed25519 -N '' -C ferry -f "$key"; date +%s > "$OUT/began"
  # From here on whatever goes wrong takes everything down again.
  # One that is still being made is waited for first, or it would be there after the rest is gone.
  trap 'trap - ERR INT TERM; set +eE; exec >&3 2>&3; tail -3 "$OUT/why" 2> /dev/null; echo "that did not work: all of it is deleted again"; wait; down; exit 1' ERR INT TERM; exec 3>&1; set -eE
  g networks create $NET --subnet-mode=custom > /dev/null 2> "$OUT/why"
  for zone in $(awk '{ sub(/-[a-z]$/, "", $2); print $2 }' <<< "$SERVERS" | sort -u); do n=$((n + 1)); g networks subnets create "ferry-test-$zone" --network=$NET --region="$zone" --range=10.20.$n.0/24 > /dev/null 2> "$OUT/why"; done
  g firewall-rules create ferry-test-ssh --network=$NET --allow=tcp:22 --source-ranges="$me/32" > /dev/null 2> "$OUT/why"
  while read -r name zone type disk size kind _; do
    more=(--subnet="ferry-test-${zone%-*}"); [ "${type%%-*}" != n4d ] || more=(--network-interface="subnet=ferry-test-${zone%-*},nic-type=GVNIC")
    [ "$kind" != nested ] || more+=(--enable-nested-virtualization)
    # Without a service account nothing in the server can ask Google for anything.
    g instances create "$name" --zone="$zone" --machine-type="$type" "${more[@]}" --image-family=$IMAGE --image-project=ubuntu-os-cloud \
      --boot-disk-type="$disk" --boot-disk-size="${size}GB" --boot-disk-auto-delete --no-service-account --no-scopes --labels=purpose=$LABEL \
      --max-run-duration="${HOURS}h" --instance-termination-action=DELETE --metadata="block-project-ssh-keys=true,enable-oslogin=false,ssh-keys=ferry:$(cat "$key.pub")" > "$OUT/$name.made" 2>&1 &
  done <<< "$SERVERS"
  for n in $(jobs -p); do wait "$n" || { grep -hE 'ERROR|- ' "$OUT"/*.made; false; }; done
  g instances list --filter="labels.purpose=$LABEL" --format='value(name,networkInterfaces[0].accessConfigs[0].natIP)' > "$OUT/addresses"; [ "$(grep -cE '[0-9]$' "$OUT/addresses")" = "$(wc -l <<< "$SERVERS" | tr -d ' ')" ]
  # They reach each other at their outer addresses, as strangers' servers would. Nobody else reaches them, but for this computer.
  g firewall-rules create ferry-test-each-other --network=$NET --allow=tcp,udp,icmp --source-ranges="$(awk '{ print $2 "/32" }' "$OUT/addresses" | paste -sd, -)" > /dev/null 2> "$OUT/why"
  # Google has to know itself when each of them ends.
  while read -r name zone _; do g instances describe "$name" --zone "$zone" --format='value(name,scheduling.instanceTerminationAction,resourceStatus.scheduling.terminationTimestamp,cpuPlatform)' | tee -a "$OUT/ends"; [ "$(g instances describe "$name" --zone "$zone" --format='value(scheduling.instanceTerminationAction)')" = DELETE ]; done <<< "$SERVERS"
  while read -r name _; do for _ in $(seq 40); do s "$name" true 2> /dev/null < /dev/null && continue 2; sleep 3; done; echo "$name does not answer"; false; done <<< "$SERVERS"
  set +eE; trap - ERR INT TERM; echo "all four are up. Next: $0 test FERRY.TAR.GZ, then $0 watch"
}
begin() {
  local tar=$1 to=ferry-test-clients; shift; [ -s "$tar" ] || { echo "there is no $tar"; exit 1; }
  { printf 'OLD=%s NEW=%s FRONT=%s ME=%s\n' "$(address ferry-test-old)" "$(address ferry-test-new)" "$(address ferry-test-front)" "$(address $to)"; } > "$OUT/cloud.env"
  s $to 'mkdir -p ferry out && chmod 700 out' && COPYFILE_DISABLE=1 tar --no-xattrs -C ../.. -cf - proof install.sh | s $to 'tar -C ferry -xf -' && s $to 'cat > ferry.tar.gz' < "$tar" && s $to 'umask 077; cat > cloud.key' < "$key" && s $to 'cat > cloud.env' < "$OUT/cloud.env" || exit 1
  s $to "rm -f out/ended; setsid nohup ferry/proof/cloud/test.sh $* > out/log 2>&1 < /dev/null & sleep 1; pgrep -f cloud/test.sh > /dev/null" && echo "the test has begun. Next: $0 watch"
}
watch() {
  local to=ferry-test-clients seen=0 most; most=$(($(cat "$OUT/began") + HOURS * 3600 - 300)); trap 'fetched; exit 1' INT TERM
  fetched() { s $to 'tar -C out -cf - .' 2> /dev/null < /dev/null | tar -C "$OUT" -xf - 2> /dev/null; }
  while :; do
    if s $to 'ls out > .there; cat .there; echo ::; cat out/log' > "$OUT/.now" 2> /dev/null < /dev/null; then
      sed '1,/^::$/d' "$OUT/.now" > "$OUT/log"; tail -n +$((seen + 1)) "$OUT/log"; seen=$(wc -l < "$OUT/log"); sed '/^::$/,$d' "$OUT/.now" > "$OUT/.there"
      # The test has shown that nothing needs the old server any more. Now it goes for good, while the clients are at work.
      if grep -qx delete-old "$OUT/.there" && [ ! -e "$OUT/old-deleted" ]; then date -u +%T > "$OUT/old-deleted"; echo "the old server is deleted now"; g instances delete ferry-test-old --zone us-central1-a > /dev/null 2>&1 & fi
      ! grep -qx ended "$OUT/.there" || break
    fi
    [ "$(date +%s)" -lt "$most" ] || { echo "HOURS are nearly over: what is there is fetched"; break; }; sleep "${LOOK:-15}"
  done; wait; fetched; rm -f "$OUT"/.now "$OUT"/.there; [ -n "${KEEP:-}" ] || down
}
case ${1:-} in plan) plan;; up) up "${2:-}";; test) begin "${@:2}";; watch) watch;; down) down;; left) left;; *) sed -n '2,16p' "$0";; esac
