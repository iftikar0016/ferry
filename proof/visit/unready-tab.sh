#!/usr/bin/env bash
# The machines of unready.sh in the tab's processor: the state in and out again without anything run, then an hour of their own
# in a time-lapse, then real Chrome.
#   unready-tab.sh RUN N MACHINE...      RUN is the run whose N-th computer made them
set -uo pipefail; cd "$(dirname "$0")/../.."; run=$1 n=$2; shift 2; fails=0
must() { "$@" || { fails=$((fails + 1)); echo "WRONG | $name | $*" | cut -c1-200; }; }
gh run download "$run" -n "out-unready-$n" -D /tmp/made || exit 1; page=/usr/local/lib/ferry/page; mkdir -p "$OUT"
echo "made on:$(cat /tmp/made/cpu), Linux $(cat /tmp/made/kernel); here:$(grep -m1 'model name' /proc/cpuinfo | cut -d: -f2)"
(cp $page/* /tmp/made/machines/; node tab/test/host.mjs /tmp/made/machines 8100 > /dev/null 2>&1 &)
for name; do
  key=$(cat "/tmp/made/$name.key"); sed "s/^/$name inside: /" "/tmp/made/$name.inside" | cut -c1-2000
  ferry save "/tmp/made/machines#$key" "/tmp/whole-$name" > /dev/null; cp "/tmp/whole-$name/state" "$OUT/$name.state"
  python3 tab/test/state.py "$OUT/$name.state" --shows
  /tmp/ferry/machine "/tmp/whole-$name" --seconds 0 --out "$OUT/$name.back" 2> /dev/null; python3 tab/test/state.py "$OUT/$name.state" "$OUT/$name.back" | tail -25
  NOTES=1 timeout 60 /tmp/ferry/machine "/tmp/whole-$name" --seconds 25 --type '' 2>&1 < /dev/null | grep -vE '^$' | tail -12 | cut -c1-300
  must env PACE=20 timeout 420 node tab/test/long.mjs $page /tmp/made/machines "$key" 60
  must timeout 200 node tab/test/browser.mjs chrome "http://localhost:8100/#$key" 1 "$OUT"
done
echo "UNREADY $n: $fails wrong"; [ $fails = 0 ]
