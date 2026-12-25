#!/usr/bin/env bash
# Lands every link of a file, one after another, on this worker, and checks each machine after it has gone on by itself
# for a while. A clear refusal is counted apart from a failure.
#
#   proof/land-all.sh LINKS       a line for each: the link, what its witness had counted to when it was pushed, and the
#                                 witness's secret; or the link and the word postgres
set -uo pipefail
rm -f /tmp/asked-again
here=$(cd "$(dirname "$0")" && pwd) links=$1 STAYS=${STAYS:-420} landed=0 refused=0 failed=0 number=0
as_root() { sudo --preserve-env=VIRTAX_API,VIRTAX_API_KEY,FERRY_STEPS,FERRY_PROVE "$@"; }
# Asks something in a machine. A worker gives a machine that comes from another version of virtax its own init, once,
# in the first seconds; what is asked in that very moment gets no answer and is asked again.
inside() {
  local said tries
  for tries in 1 2 3; do
    said=$(timeout "${3:-60}" vx machine exec "$1" -- sh -c "$2" 2>&1 < /dev/null)
    grep -q 'does not answer' <<<"$said" || break
    echo x >> /tmp/asked-again; sleep 2
  done
  echo "$said"
}

# Lands one link. When that takes longer than a minute, says what every thread of ferry waits for, and gives up.
land() {
  FERRY_STEPS=1 as_root ferry land "$1" --as "$2" ${EARLY:+--early} --json < /dev/null &
  local started=$! tries pid
  for tries in $(seq 1 "${PATIENCE:-600}"); do
    kill -0 $started 2> /dev/null || { wait $started; return; }
    sleep 0.1
  done
  pid=$(pgrep -x ferry | head -1)
  for thread in /proc/"$pid"/task/*; do
    echo "$(sudo cat "$thread/comm" "$thread/wchan" "$thread/syscall" 2> /dev/null | tr '\n\0' '  ') $(sudo sed -n '1,6s/^[^ ]* //p' "$thread/stack" 2> /dev/null | tr '\n' ' ')"
  done
  sudo ls -l /proc/"$pid"/fd | awk '{ print $9, $10, $11 }' | tail -30
  sudo journalctl -u 'virtax-*' -n 25 --no-pager -o cat | sed 's/\x1b\[[0-9;]*m//g' | cut -c1-300
  sudo kill -INT "$pid"; sleep 5; sudo kill "$pid" 2> /dev/null; wait $started
  return 124
}

# Both say in `good` whether the machine is whole, and in `told` what they saw.
witness() {
  local machine=$1 before=$2 secret=$3 first second count1 count2
  first=$(inside "$machine" "$(cat "$here/check.sh")"); sleep 3; second=$(inside "$machine" "$(cat "$here/check.sh")")
  count1=$(awk 'NR==1{print $2}' <<<"$first") count2=$(awk 'NR==1{print $2}' <<<"$second")
  good=yes
  [ "$(awk 'NR==1{print $1}' <<<"$second")" = "$secret" ] || good="another secret"
  [ "${count1:-0}" -ge "$before" ] && [ "${count2:-0}" -gt "${count1:-0}" ] || good="it does not count on"
  [ "$(grep -o ': OK' <<<"$second" | wc -l)" = 2 ] || good="a file changed"
  grep -q 'log whole' <<<"$second" || good="its log is broken"
  told="pushed at $before, here $count1 and 3 s later $count2"
  [ "$good" = yes ] || told="$told"$'\n'"$first"$'\n'"$second"
}
postgres() {
  told=$(inside "$1" "$(cat "$here/check-postgres.sh")" 300) good=yes
  grep -q 'sums' <<<"$told" || { good="it does not answer"; return; }
  grep -q 'sums agree' <<<"$told" || good="the sums differ"
  grep -q 'tables and indexes whole' <<<"$told" || good="a table or an index is broken"
  grep -qE 'clients at work: [1-9][0-9]*; transactions in 3 s: [1-9]' <<<"$told" || good="its clients stopped"
  grep -q 'bad words in the log: 0' <<<"$told" || good="its log has bad words"
  told=$'\n'"$told"
}

# The first witness lands once more and stays all the while: some of what Linux asks of its processor it asks only
# every five minutes.
read -r link kept_before kept_secret < <(grep -v ' postgres$' "$links" | head -1)
kept=$(land "$link" stays 2>&1 | grep '^{' | jq -r .machine) kept_since=$SECONDS

while read -r link before secret; do
  [ -n "$link" ] || continue
  number=$((number + 1)); said=$(land "$link" "carried-$number" 2>&1); code=$?
  if [ $code = 3 ]; then refused=$((refused + 1)); echo "$number refused: $said"; continue; fi
  machine=$(grep '^{' <<<"$said" | jq -r .machine) took=$(grep '^{' <<<"$said" | jq -r .took) early=$(grep '^{' <<<"$said" | jq -r 'if .early then ", ran after \(.early * 10 | round / 10) s, held still for \(.held * 10 | round / 10) s" else "" end')
  if [ $code != 0 ] || [ -z "$machine" ]; then failed=$((failed + 1)); echo "$number FAILED to land ($code): $said"; [ "$failed" = 3 ] && break; continue; fi
  if [ "$before" = postgres ]; then postgres "$machine"; else witness "$machine" "$before" "$secret"; fi
  if [ "$good" = yes ]; then landed=$((landed + 1)); else failed=$((failed + 1)); fi
  printf '%2d %-10s %.1f s%s; %s\n' "$number" "$([ "$good" = yes ] && echo whole || echo "FAILED: $good")" "$took" "$early" "$told"
  vx machine stop "$machine" --force > /dev/null 2>&1; vx machine wait "$machine" stopped > /dev/null 2>&1; vx machine remove "$machine" > /dev/null 2>&1
  # Its disks stay when a machine goes; one that something still has is not removed.
  vx --json disk list 2> /dev/null | jq -r '.. | objects | .id? // empty' | while read -r disk; do vx disk remove "$disk" > /dev/null 2>&1; done
done < "$links"
if [ -n "$kept" ]; then
  rest=$((STAYS - SECONDS + kept_since)); [ "$rest" -le 0 ] || sleep "$rest"
  witness "$kept" "$kept_before" "$kept_secret"
  [ "$good" = yes ] || failed=$((failed + 1))
  echo "the one that stayed: $([ "$good" = yes ] && echo whole || echo "FAILED: $good") after $(((SECONDS - kept_since) / 60)) minutes; faults its kernel tells of: $(inside "$kept" "dmesg | grep -ciE 'mce|oops|bug:|call trace|hardware error'")"
fi
echo "landed $landed of $number, refused $refused, failed $failed"
[ -e /tmp/asked-again ] && echo "asked again, because init was just being replaced: $(wc -l < /tmp/asked-again) times"
df -h /var/lib/virtax | tail -1
[ "$failed" = 0 ] && [ "$refused" = 0 ]
