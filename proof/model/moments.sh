#!/usr/bin/env bash
# Three weak spots that the model found (`goes`, `ended` and `looked` in WEAK.md), forced on a real machine with a real browser. One
# machine goes through all of it, one trial after the other.
#   moments.sh old|mended TIMES      on a computer with a virtax cluster, as in proof/visit/one.sh
# `old`: a ferry that has only the moments to strike at. `mended`: none of it may show any more, and a machine that comes home as ever is
# not taken for one that somebody let go on.
set -uo pipefail; cd "$(dirname "$0")" || exit; . ../visit/one.sh; want=$1 times=$2 shown=0 not=0 idle=0 used=0; export FERRY_STEPS=1 FERRY_TRIAL=/run/ferry-trial
half=$(python3 -c 'import base64,os; print(base64.urlsafe_b64encode(os.urandom(32)).decode().rstrip("="))')
f() { as_root timeout "${MOST:-90}" ferry "$@" 2>&1; }
inside() { timeout 20 vx machine exec "$machine" -- sh -c "$1" < /dev/null 2>&1; }
strikes() { echo "$1" | sudo tee $FERRY_TRIAL > /dev/null; }
newest() { sudo sh -c 'cat "$(ls -t /var/lib/ferry/visits/*.json | head -1)"' | jq -r "$1"; }
SHOWN() { shown=$((shown + 1)); echo "SHOWN | $want | $*"; }
NOT() { not=$((not + 1)); echo "NOT SEEN | $want | $*"; }
NOTHING() { idle=$((idle + 1)); echo "NOT TESTED | $want | $*"; sudo journalctl -u 'ferry-*' --since '-120s' --no-pager -o cat | grep -vE 'Consumed|Deactivated' | tail -30 | cut -c1-220 | sed 's/^/  said: /'; echo "  tab: $(tail -1 /tmp/tab | cut -c1-300)"; }
boot() { inside 'cat /proc/sys/kernel/random/boot_id'; }
# goes_away HOW SECONDS: the machine goes into a tab, and is there
goes_away() {
  # The visit before ends a moment after it says so, and has its port until then.
  for _ in $(seq 100); do ss -Hltn 'sport = :7602' | grep -q . || break; sleep .1; done
  local link; [ "$(phase five)" = running ] || { echo "  it is $(phase five)"; return 1; }; link=$(as_root ferry visit five 2> /tmp/visit); [[ $link = http*#* ]] || { cat /tmp/visit; return 1; }
  (exec timeout 200 node "$root/tab/test/visit.mjs" chrome "$link" "$2" "$1" > /tmp/tab 2>&1) & tab=$!
  for _ in $(seq 900); do [[ $(f visits) = *'and was held still'* ]] && return; sleep .1; done; return 1
}
# is_home: the visit is over, by itself
is_home() { for _ in $(seq "${1:-900}"); do [[ $(f visits) = 'No machine'* ]] && return; sleep .1; done; return 1; }
closes() { pkill -9 chrome; kill $tab 2> /dev/null; wait $tab 2> /dev/null; sudo rm -f $FERRY_TRIAL; }
# all_over: ends what still goes on, only with the words that Ferry names
all_over() {
  for _ in $(seq 25); do
    [[ $(f moves) != *five* ]] || MOST=5 f moves --end five > /dev/null; [[ $(f visits) != *five* ]] || MOST=60 f visits --home five > /dev/null
    [[ $(f moves) = 'No machine'* ]] && [[ $(f visits) = 'No machine'* ]] && return; sleep 1
  done; return 1
}
again() { # the machine is there as at first
  if [ "$(phase five)" != running ]; then vx machine start "$machine" --wait > /dev/null 2>&1; fi; for _ in $(seq 200); do [ "$(phase five)" = running ] && break; sleep .1; done; ready "$machine"
}
# goes MOMENT: ferry is killed between two records when the machine is to go from its tab to another cluster. Nobody is there.
goes() {
  local said; goes_away called 999 || { NOTHING "goes, $1 | it never left"; closes; return; }; sleep 2; strikes "$1 kill"; used=$((used + 1)); said=$(f move five "$(printf '198.51.100.2:7600#%08x.%s.%s' $used "$half" "$half")" | tail -1 | cut -c1-140)
  for _ in $(seq 300); do [ -e $FERRY_TRIAL ] || break; sleep .1; done; [ ! -e $FERRY_TRIAL ] || { NOTHING "goes, $1 | the moment never came: $said"; closes; all_over; return; }
  # It may stay in the tab when the move came to nothing. Then it is called home.
  is_home 200 || f visits --home five > /dev/null; is_home || { NOTHING "goes, $1 | it does not come home"; closes; return; }; closes
  if all_over && said=$(f visit five) && [[ $said = *http*#* ]]; then f visits --home five > /dev/null; is_home; NOT "goes, $1 | nothing is left, and it can go on a visit again"
  else
    SHOWN "goes, $1 | left for ever: $(f moves | grep five | cut -c1-120) | ferry visit says: $(f visit five | tail -1 | cut -c1-140) | ferry moves --end says: $(MOST=8 f moves --end five | tail -1 | cut -c1-120)"
    # Nothing that Ferry names takes it away. So this test does.
    sudo sh -c "rm -f /var/lib/ferry/moves/*.*; rm -rf /sys/fs/bpf/ferry*"; for d in $(ip -br link | grep -oE '^ferryt?[0-9a-f]{8}'); do sudo ip link del "$d" 2> /dev/null; done
  fi
}
# ended off|anew: ferry is killed when the last round of a machine that switched itself off, or restarted itself, is laid
ended() {
  local first now said rows; first=$(boot); goes_away "$1" 2 || { NOTHING "ended, $1 | it never left"; closes; return; }; strikes "visit-ended kill"
  for _ in $(seq 600); do [ -e $FERRY_TRIAL ] || break; sleep .1; done; [ ! -e $FERRY_TRIAL ] || { NOTHING "ended, $1 | the moment never came"; closes; f visits --home five > /dev/null; again; return; }
  is_home || { NOTHING "ended, $1 | it does not come home"; closes; return; }; closes; sleep 5; now=$(phase five); said=$(newest .said | cut -c1-120)
  if [ $1 = off ]; then
    if [ "$now" = stopped ]; then NOT "ended, off | it is stopped: $said"; else SHOWN "ended, off | it is $now, and a command in it says: $(inside 'echo it lives' | tail -1 | cut -c1-100) | Ferry said: $said"; vx machine stop "$machine" --force --wait > /dev/null 2>&1; fi
  else
    for _ in $(seq 60); do now=$(boot); [[ $now =~ ^[0-9a-f-]{36}$ && $now != "$first" ]] && break; sleep 1; done
    if [[ $now =~ ^[0-9a-f-]{36}$ && $now != "$first" ]]; then case $said in *anew*) NOT "ended, anew | it started anew: $said";; *) SHOWN "ended, anew | it went on as if nothing had been, and came to start anew by itself | Ferry said: $said";; esac
    else SHOWN "ended, anew | a minute later it had not started anew: ${now:0:100} | Ferry said: $said"; vx machine stop "$machine" --force --wait > /dev/null 2>&1; fi
  fi
  again || echo "  Postgres does not start"; written=$((written + 1)); rows=$(inside "psql -h 127.0.0.1 -U postgres bench -Atc 'select count(*) from visited'"); [ "$rows" = $written ] || { echo "WRONG | $want | the row that it wrote in the tab is lost: $rows of $written"; bad=1; }
}
# Somebody lets the old one go on, which then writes into a file that nobody else touches. With a word, ferry is killed later.
sudo tee /usr/local/bin/wakes > /dev/null <<W
#!/bin/bash
export HOME=/root; vx=$(command -v vx); \$vx machine resume \$1 --wait > /tmp/woken 2>&1; timeout 15 \$vx machine exec \$1 -- dd if=/dev/urandom of=/keep bs=4096 count=1 seek=100 conv=notrunc oflag=direct < /dev/null >> /tmp/woken 2>&1 && echo written >> /tmp/woken
[ -z "\${2:-}" ] || echo "\$2 kill" > $FERRY_TRIAL
W
sudo chmod 755 /usr/local/bin/wakes
# looked HOW: somebody lets the old one go on right after Ferry has looked at it. HOW: `alive`; `killed`, ferry was killed while it was away;
# `twice`, it is killed once more before it can look again; `off`, the machine switched itself off in the tab
looked() {
  local bytes most; most=$([ $1 = off ] && echo off || echo called); goes_away $most 3 || { NOTHING "looked, $1 | it never left"; closes; return; }; sleep 1; sudo rm -f /tmp/woken; strikes "home-looked run /usr/local/bin/wakes $machine $([ $1 != twice ] || echo home-let-go)"
  case $1 in alive | twice) f visits --home five > /dev/null;; killed) sudo pkill -9 -f 'ferry __visit';; esac
  is_home || { NOTHING "looked, $1 | it does not come home"; closes; return; }; closes; [ "$(tail -1 /tmp/woken 2> /dev/null)" = written ] || { NOTHING "looked, $1 | the old one did not write: $(paste -sd' ' /tmp/woken | cut -c1-200)"; again; return; }
  [ $1 != off ] || written=$((written + 1)); again; bytes=$(inside "dd if=/keep bs=4096 skip=100 count=1 iflag=direct 2> /dev/null | tr -d '\\0' | wc -c"); [[ $bytes =~ ^[0-9]+$ ]] || { NOTHING "looked, $1 | the file is not read: $bytes"; return; }
  if [ "$bytes" -gt 0 ]; then SHOWN "looked, $1 | $bytes bytes of its disk are what the old one wrote | noted: $(newest .disturbed)"; else NOT "looked, $1 | its disk is as it left it in the tab | noted: $(newest .disturbed), held still for $(newest '.measured.went * 100 | round / 100') s"; fi
  inside "dd if=/dev/zero of=/keep bs=4096 count=1 seek=100 conv=notrunc oflag=direct" > /dev/null
}
# plain HOW: nobody let it go on, and so its disk is not compared for nothing
plain() {
  goes_away called 999 || { NOTHING "plain, $1 | it never left"; closes; return; }; sleep 3; if [ $1 = killed ]; then sudo pkill -9 -f 'ferry __visit'; else f visits --home five > /dev/null; fi
  is_home || { NOTHING "plain, $1 | it does not come home"; closes; return; }; closes; if [ "$(newest .disturbed)" = false ]; then echo "right | plain, $1 | held still for $(newest '.measured.went * 100 | round / 100') s"; else bad=1; echo "WRONG | plain, $1 | it was taken for one that somebody let go on"; fi
}
bad=0 written=0
if [ "$(phase five)" != none ]; then machine=$(vx --json machine list | jq -r '[.. | objects | select(.name? == "five") | .id][0]'); vx machine stop "$machine" --force --wait > /dev/null 2>&1; vx machine remove "$machine" --disks all > /dev/null 2>&1; net=$(vx --json network list | jq -r '[.. | objects | select(.name? == "visits") | .id][0]'); disk=$(vx --json disk list | jq -r '[.. | objects | select(.name? == "visits") | .id][0]'); fi
postgres five; [ "$(phase five)" = running ] || { echo "NOT TESTED | the machine does not run"; exit 1; }; inside 'dd if=/dev/zero of=/keep bs=1M count=16 oflag=direct; sync' > /dev/null; ferry --version
for n in $(seq "$times"); do
  echo "== $want, round $n of $times, $(date +%T)"; goes else-kept; goes else-stays; ended off; ended anew; looked alive; looked killed; looked twice; looked off; [ $want = old ] || { plain called; plain killed; }
done
whole=$(inside 'pg_amcheck -h 127.0.0.1 -U postgres -d bench --heapallindexed > /dev/null 2>&1 && echo whole'); echo "its tables: ${whole:-broken}"; [ $want = old ] || [ "$whole" = whole ] || bad=1
echo "MOMENTS done, $want: seen $shown times, not seen $not times, not tested $idle times"
if [ $want = old ]; then [ $shown -gt 0 ]; else [ $shown = 0 ] && [ $idle = 0 ] && [ $bad = 0 ]; fi
