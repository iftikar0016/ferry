#!/usr/bin/env bash
# Breaks Ferry's safety rules on purpose, one at a time, and says which test notices. Each rule is a patch in
# proof/rules: it says the rule, how it is broken, and where that has to be noticed.
#
#   proof/rules.sh programs [N/OF]     by the tests of the programs (every OFth rule from the Nth on)
#   proof/rules.sh cluster NAME        by proof/early.sh in a cluster of one worker, with a ferry that has the rule broken
set -uo pipefail
cd "$(dirname "$0")/.." || exit 2
target=x86_64-unknown-linux-musl unnoticed=0 names=0
says() { sed -n "s/^$1: //p" "$2"; }
tests() { cargo test -q --target $target -p ferry-bill -p ferry-store -p ferry-dock -p ferry --no-fail-fast > /tmp/tested 2>&1; }

case ${1:-programs} in
programs)
  IFS=/ read -r nth of <<< "${2:-1/1}"
  tests || { tail -30 /tmp/tested; echo "the tests fail before anything is broken"; exit 2; }
  for rule in $(grep -lE '^Noticed by: (programs|both)' proof/rules/*.patch); do
    names=$((names + 1)); [ $((names % of)) = $((nth % of)) ] || continue
    git apply "$rule" || exit 2
    tests; failed=$(sed -nE 's/^    ([a-z_0-9:]+)$/\1/p' /tmp/tested | sort -u | tr '\n' ' ')
    git apply -R "$rule" || exit 2
    name=$(basename "$rule" .patch)
    if grep -q '^error: could not compile' /tmp/tested; then grep -A9 '^error' /tmp/tested | head -30; echo "$name does not compile"; exit 2; fi
    if [ -n "$failed" ]; then echo "noticed      $name: $failed"; else echo "NOT NOTICED  $name: $(says Rule "$rule")"; unnoticed=$((unnoticed + 1)); fi
  done;;
cluster)
  if proof/early.sh 60 > /tmp/said-early 2>&1; then echo "NOT NOTICED  $2"; unnoticed=1; else echo "noticed      $2:"; fi
  grep -E 'WRONG|wrong$' /tmp/said-early | cut -c1-300
  # What fails for another reason says nothing about the rule: the ordinary landing in the same test must have gone well.
  grep -q 'well: the one that waited for everything is whole' /tmp/said-early || { echo "the test itself did not work"; exit 2; };;
esac
echo "$unnoticed not noticed"; [ $unnoticed = 0 ]
