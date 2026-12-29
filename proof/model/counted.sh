#!/usr/bin/env bash
# What the jobs that ran cut.sh have really tested.
#   counted.sh FOLDER JOBS      FOLDER has one folder for each job, with what it said and how it ended
# It ends with 1 when a job has no result, went wrong for another reason than its processor, or when no job tested both moments.
set -uo pipefail; cd "$1" || exit; bad=0 idle=0 found=0
for job in */; do
  found=$((found + 1)); code=$(cat "$job/code" 2> /dev/null); said=$(grep -aE '^(SHOWN|NOT SEEN|NOT TESTED|NOT SET UP) \|' "$job/said" 2> /dev/null)
  if [ -z "$code" ]; then echo "- WRONG: ${job%/} has no result"; bad=1; continue; fi
  if [ "$code" != 0 ] && grep -q "no processor of Intel's" <<< "$said"; then idle=$((idle + 1)); continue; fi
  [ "$code" = 0 ] || { echo "- WRONG: ${job%/} ended with $code: $(tail -1 <<< "$said")"; bad=1; }
  [ -n "$said" ] || { echo "- WRONG: ${job%/} said nothing of any cut"; bad=1; }
done
[ $found = "$2" ] || { echo "- WRONG: $found of $2 jobs have a result"; bad=1; }
for how in left home; do
  shown=$(cat ./*/said 2> /dev/null | grep -acE "^SHOWN \| $how "); not=$(cat ./*/said 2> /dev/null | grep -acE "^NOT SEEN \| $how "); echo "- $how: $((shown + not)) cuts, the weak spot was seen in $shown"
  [ $((shown + not)) -gt 0 ] || { echo "- WRONG: \`$how\` was not tested at all"; bad=1; }
done
echo "- $idle of $2 jobs tested nothing, for want of a processor of Intel's"; exit $bad
