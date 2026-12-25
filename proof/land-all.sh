#!/usr/bin/env bash
# Lands every link of a file, one after another, on this worker, and checks each machine after it has gone on by itself
# for a while. A clear refusal is counted apart from a failure.
#
#   proof/land-all.sh LINKS CHECK       LINKS: one link a line, then what its witness had counted to when it was pushed
set -uo pipefail
links=$1 check=$(cat "$2") landed=0 refused=0 failed=0 number=0
as_root() { sudo env VIRTAX_API="$VIRTAX_API" VIRTAX_API_KEY="$VIRTAX_API_KEY" "$@"; }
inside() { timeout 60 vx machine exec "$1" -- sh -c "$2" 2>&1; }
while read -r link before secret; do
  [ -n "$link" ] || continue
  number=$((number + 1)); said=$(as_root ferry land "$link" --as "carried-$number" --json 2>&1 < /dev/null); code=$?
  if [ $code = 3 ]; then refused=$((refused + 1)); echo "$number refused: $said"; continue; fi
  machine=$(grep '^{' <<<"$said" | jq -r .machine) took=$(grep '^{' <<<"$said" | jq -r .took)
  if [ $code != 0 ] || [ -z "$machine" ]; then failed=$((failed + 1)); echo "$number FAILED to land: $said"; continue; fi
  first=$(inside "$machine" "$check"); sleep 3; second=$(inside "$machine" "$check")
  count1=$(awk 'NR==1{print $2}' <<<"$first") count2=$(awk 'NR==1{print $2}' <<<"$second") token=$(awk 'NR==1{print $1}' <<<"$second")
  good=yes
  [ "$token" = "$secret" ] || good="another secret"
  [ "${count1:-0}" -ge "$before" ] && [ "${count2:-0}" -gt "${count1:-0}" ] || good="it does not count on"
  [ "$(grep -o ': OK' <<<"$second" | wc -l)" = 2 ] || good="a file changed"
  grep -q 'log whole' <<<"$second" || good="its log is broken"
  if [ "$good" = yes ]; then landed=$((landed + 1)); else failed=$((failed + 1)); fi
  printf '%2d %-24s %s s; pushed at %s, here %s and 3 s later %s\n' "$number" "$([ "$good" = yes ] && echo whole || echo "FAILED: $good")" "$took" "$before" "$count1" "$count2"
  [ "$good" = yes ] || { echo "$first"; echo "$second"; }
  vx machine stop "$machine" --force >/dev/null 2>&1; vx machine wait "$machine" stopped >/dev/null 2>&1; vx machine remove "$machine" >/dev/null 2>&1
done < "$links"
echo "landed $landed of $number, refused $refused, failed $failed"
[ "$failed" = 0 ]
