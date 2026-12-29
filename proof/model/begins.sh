#!/usr/bin/env bash
# `ferry visit` and `ferry move` are ended right after they began (`command` in WEAK.md). Nothing may be left that keeps the machine
# from visiting or moving, and what a killed one leaves has to be gone when somebody says what Ferry names for it.
#   begins.sh      on a computer with a virtax cluster, as in proof/visit/one.sh
set -uo pipefail; cd "$(dirname "$0")" || exit; . ../visit/one.sh; export FERRY_TRIAL=/run/ferry-trial; bad=0 good=0 used=0
postgres begins; [ "$(phase begins)" = running ] || { echo "NOT TESTED | the machine does not run"; exit 1; }
half=$(python3 -c 'import base64,os; print(base64.urlsafe_b64encode(os.urandom(32)).decode().rstrip("="))')
f() { as_root timeout 90 ferry "$@" 2>&1; }
# Nobody is there: a move to it copies nothing, and the machine stays.
to() { used=$((used + 1)); there=$(printf '198.51.100.2:7600#%08x.%s.%s' $used "$half" "$half"); }
right() { good=$((good + 1)); echo "  right | $*"; }
wrong() { bad=$((bad + 1)); echo "WRONG | $*"; }
# without KIND UNIT: what is not over and has no service, by its number
without() {
  sudo sh -c "cat /var/lib/ferry/$1/*.json 2> /dev/null" | jq -r 'select(.step != "over" and (.step != "stays" or (.told | not))) | .number' | while read -r n; do
    n=$(printf %08x "$n"); case $(systemctl show --value -p ActiveState "$2-$n") in inactive | failed) echo "$n";; esac; done
}
# over: ends whatever still goes on, only with the words that Ferry names
over() {
  for _ in $(seq 100); do
    [[ $(f moves) != *begins* ]] || f moves --end begins > /dev/null; [[ $(f visits) != *begins* ]] || f visits --home begins > /dev/null
    [[ $(f moves) = 'No machine'* ]] && [[ $(f visits) = 'No machine'* ]] && return; sleep 1
  done; f moves; f visits; return 1
}
# usable WHAT: whether the machine can visit and move afterwards
usable() {
  local said; over || { wrong "$1: something stays for ever"; return; }
  said=$(f visit begins); [[ $said = *http*#* ]] || { wrong "$1: no visit afterwards: $said"; return; }; f visits --home begins > /dev/null
  to; said=$(f move begins "$there"); [[ $said = *'did not move'* && $said != *already* ]] || { wrong "$1: no move afterwards: $said"; return; }
  over || { wrong "$1: something stays for ever"; return; }; [ "$(phase begins)" = running ] || { wrong "$1: the machine does not run"; return; }; right "$1"
}
# In exactly that moment, by each way of ending a command.
for kind in visit move; do
  for how in INT TERM HUP KILL; do
    echo "$kind-kept run kill -$how \$PPID; sleep .2" | sudo tee $FERRY_TRIAL > /dev/null; to
    said=$([ $kind = visit ] && f visit begins || f move begins "$there"); [ ! -e $FERRY_TRIAL ] || { wrong "$kind, $how: the moment never came: $said"; sudo rm -f $FERRY_TRIAL; continue; }
    left=$(without ${kind}s ferry-$kind)
    if [ $how = KILL ]; then
      # A killed one can take nothing away itself. But it is said what does.
      [ -n "$left" ] || wrong "$kind, $how: nothing is left, so nothing is shown"; [[ $(f ${kind}s) = *'it never began'* ]] || wrong "$kind, $how: nobody says that it never began"
    else [ -z "$left" ] || wrong "$kind, $how: $left has no service"; fi
    [ $kind-$how != visit-INT ] || [[ $said != *http*#* ]] || wrong "a link that leads to nothing: $said"
    usable "$kind, ended by $how: $(tail -1 <<< "$said" | cut -c1-120)"
  done
done
# And at any moment, the program and all it had started: as with Ctrl-C in a terminal, or killed outright. (With -k the timeout of
# Ubuntu 26.04 kills at once, whatever signal it is to send.)
moments=".02 .03 .04 .05 .06 .07 .08 .09 .1 .12 .14 .17 .2 .24 .28 .33 .4 .5"
for kind in visit move; do
  for how in INT KILL; do
    began=0 found=0
    for after in $moments; do
      before=$(sudo sh -c "ls /var/lib/ferry/${kind}s/*.json 2> /dev/null | wc -l"); to; words=(visit begins); [ $kind = visit ] || words=(move begins "$there")
      as_root timeout -s $how $after ferry "${words[@]}" > /tmp/said 2>&1; code=$?
      [ "$(sudo sh -c "ls /var/lib/ferry/${kind}s/*.json 2> /dev/null | wc -l")" = "$before" ] || began=$((began + 1))
      left=$(without ${kind}s ferry-$kind); [ -z "$left" ] || { found=$((found + 1)); [ $how = KILL ] || wrong "$kind, ended by $how after $after s ($code): $left has no service: $(tail -1 /tmp/said)"; }
      over || { wrong "$kind, ended by $how after $after s: something stays for ever"; break; }
    done
    [ $began -ge 5 ] || wrong "$kind, $how: only $began had begun when they were ended, so little is shown"
    usable "$kind, ended by $how at $(wc -w <<< "$moments") moments, $began of them after it had begun; $found left something, and it could be taken away"
  done
done
# What a ferry before 0.6.1 has left.
to; echo "move-kept kill" | sudo tee $FERRY_TRIAL > /dev/null; f move begins "$there" > /dev/null; said=$(f move begins "$there"); [[ $said = *'moves already'* ]] || wrong "a move that never began does not show: $said"; usable "a move that a killed command left"
echo "BEGINS done, $good right, $bad wrong"; [ $bad = 0 ] && [ $good = 13 ]
