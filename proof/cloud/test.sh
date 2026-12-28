#!/usr/bin/env bash
# ferry move between two servers that stand far apart, Intel and AMD, with clients on a third computer that come over the
# internet, and then with a front, until the old server is switched off for good. Runs on the clients' computer, and tells the
# others over SSH what to do. Their addresses are in ~/cloud.env: OLD, NEW, FRONT and ME. ferry is ~/ferry.tar.gz, the key ~/cloud.key.
#   test.sh [PART...]     PART is `prepare`, `moves` or `front`; without one it is all three. `update` puts another ferry on servers
#   that are prepared, and `older` moves a machine there that a ferry before 0.6.0 has made ready
set -uo pipefail; cd "$(dirname "$0")" || exit; . ~/cloud.env; export PACE=${PACE:-.03} PATIENCE=40; out=~/out; mkdir -p $out; fails=0 user=${CLOUD_USER:-ferry}
MOVES=${MOVES:-10} FRONTS=${FRONTS:-5} STAY=${STAY:-60} EVERY=${EVERY:-120} VIRTAX=${VIRTAX:-latest} SMALL=${SMALL:-}
trap 'echo "CLOUD done, $fails wrong"; touch $out/ended' EXIT
say() { echo "$(date -u +%T) $*"; }
wrong() { fails=$((fails + 1)); say "WRONG | $*"; }
# on ADDRESS WORDS: there, with virtax's own words if it has a cluster
on() { local at=$1; shift; ssh -q -i ~/cloud.key -o IdentitiesOnly=yes -o StrictHostKeyChecking=accept-new -o ConnectTimeout=8 -o ServerAliveInterval=3 -o ServerAliveCountMax=5 "$user@$at" "[ ! -e ~/virtax/env ] || . ~/virtax/env; $*"; }
id='jq -r .id'; which='$(vx --json machine list | jq -r "[.. | objects | select(.name? == \"shop\") | .id][0] // empty")'
phase() { on "$1" 'vx --json machine list' < /dev/null | jq -r '[.. | objects | select(.name? == "shop") | .phase][0] // "none"'; }
# inside ADDRESS WORDS: in the machine there. `vx machine exec` passes nothing on from its input, so the words go as an argument
inside() { on "$1" "words=\$(cat); timeout 60 vx machine exec $which -- bash -c \"\$words\" < /dev/null" <<< "$2"; }
boot() { inside "$1" 'cat /proc/sys/kernel/random/boot_id'; }
public() { on "$1" "p=\$(vx --json port allocate ports tcp); vx port route \$($id <<< \"\$p\") --to $which:eth0:$2 > /dev/null; jq -r .port <<< \"\$p\"" < /dev/null; }
opens() { for _ in $(seq 600); do timeout 3 bash -c "echo > /dev/tcp/$1/$2" 2> /dev/null && return; sleep .2; done; wrong "$1 does not answer at port $2"; return 1; }
gone() { on "$1" "m=$which; [ -z \"\$m\" ] || { vx machine stop \$m --force --wait; vx machine remove \$m --disks all; }" < /dev/null > /dev/null 2>&1; }
model() { on "$1" "grep -m1 'model name' /proc/cpuinfo | cut -d: -f2 | tr -s ' '" < /dev/null; }
away() { on "$1" "ping -c 10 -i .2 $2 | tail -1 | cut -d/ -f5" < /dev/null; }
# why ADDRESS NAME: what the machine, its Postgres and both kernels there have noted, kept for later. Programs that crash show here
why() { { echo "--- the machine's kernel"; inside "$1" 'dmesg | tail -40; echo "--- its Postgres"; grep -vE "checkpoint" /var/log/pg.log | tail -40'; echo "--- the kernel of $1"; on "$1" 'sudo dmesg | grep -iE "segfault|kvm|virtax|bug|oops|killed" | tail -20' < /dev/null; echo "--- the kernel here"; sudo dmesg | grep -iE 'segfault|kvm|bug|oops|killed' | tail -20; } > $out/why."$2" 2>&1; say "noted | $(grep -ciE 'segfault|trap invalid|general protection' $out/why."$2") crashes, see why.$2"; }
# receives ADDRESS: that server waits for a machine. Says the line for `ferry move`
receives() { on "$1" "rm -f /tmp/code; setsid nohup ferry receive --at $1 > /tmp/code 2> /tmp/receive < /dev/null & for _ in \$(seq 100); do [ -s /tmp/code ] && break; sleep .1; done; sed \"s/.*'\\(.*\\)'.*/\\1/\" /tmp/code" < /dev/null; }
whole() { local w n=8; [ -z "$SMALL" ] || n=1; inside "$1" "$(cat ../check-postgres.sh)" > /tmp/inside 2>&1; for w in 'sums agree' "clients at work: $n" 'tables and indexes whole' 'bad words in the log: 0'; do grep -q "$w" /tmp/inside || wrong "in the machine it is not so: $w: $(tail -4 /tmp/inside | paste -sd';' -)"; done; }

prepare() {
  local at; sudo apt-get update -qq > /dev/null 2>&1; sudo apt-get install -y -qq jq python3 > /dev/null 2>&1
  for at in $OLD $NEW $FRONT; do
    { tar -C ~/ferry -cf - proof install.sh | on $at 'mkdir -p ferry from && tar -C ferry -xf -' && on $at 'cat > from/ferry.tar.gz && cd from && sha256sum ferry.tar.gz > SHA256SUMS' < ~/ferry.tar.gz
      on $at 'cloud-init status --wait > /dev/null 2>&1; sudo apt-get update -qq; sudo DEBIAN_FRONTEND=noninteractive apt-get install -y -qq jq iptables wireguard-tools curl > /dev/null 2>&1; uname -r' < /dev/null
      # Its kernel comes with some of its modules in a package of their own.
      on $at 'sudo modprobe -a wireguard geneve sch_plug 2> /dev/null || { sudo apt-get install -y -qq linux-modules-extra-$(uname -r) > /dev/null 2>&1; sudo modprobe -a wireguard geneve sch_plug; }' < /dev/null
      [ $at = $FRONT ] || on $at "ls -l /dev/kvm && ferry/proof/cluster.sh $VIRTAX > /tmp/cluster 2>&1; tail -3 /tmp/cluster" < /dev/null
      on $at 'sudo env FERRY_FROM=file://$HOME/from sh ferry/install.sh' < /dev/null; } > $out/prepare."$at" 2>&1 &
  done; wait
  for at in $OLD $NEW; do on $at 'vx version && ferry --version' < /dev/null > /tmp/v 2>&1 || { wrong "$at is not ready: $(tail -5 $out/prepare."$at")"; exit 1; }; say "READY | $at |$(model $at) | $(paste -sd' ' /tmp/v)"; done
  on $FRONT 'ferry --version' < /dev/null > /dev/null || { wrong "the front has no ferry"; exit 1; }
  say "WAYS | old to new $(away $OLD $NEW) ms, clients to old $(away $FRONT $OLD) ms, front to new $(away $FRONT $NEW) ms, clients to front $(ping -c 10 -i .2 $FRONT | tail -1 | cut -d/ -f5) ms"
}
update() {
  local at; for at in $OLD $NEW $FRONT; do on $at 'sudo pkill -INT -f "^/usr/local/bin/ferry receive"; sleep 2; cat > from/ferry.tar.gz && cd from && sha256sum ferry.tar.gz > SHA256SUMS && sudo env FERRY_FROM=file://$HOME/from sh ../ferry/install.sh 2> /dev/null' < ~/ferry.tar.gz || { wrong "no new ferry on $at"; exit 1; }; done | sort | uniq -c
}
# What was made ready before 0.6.0 may be refused, and has to be told what helps.
older() {
  local code said was=https://github.com/iftikar0016/ferry/releases/download/v0.5.2; machine "$ME"
  on $OLD "curl -fsSL $was/install.sh | sudo env FERRY_FROM=$was sh; ferry ready shop --grace 5; sudo env FERRY_FROM=file://\$HOME/from sh ferry/install.sh" < /dev/null; sleep 5
  code=$(receives $NEW); said=$(on $OLD "ferry move shop '$code'" < /dev/null 2>&1) && { say "OLDER | it moved as it was"; return; }
  echo "$said" | tail -6; grep -q 'It was made ready by an older ferry. Say `ferry ready shop` once more' <<< "$said" || wrong "it does not say what helps"
  on $OLD 'ferry ready shop --grace 5' < /dev/null; sleep 5; on $OLD "ferry move shop '$code'" < /dev/null || wrong "it does not move after that"; [ "$(phase $NEW)" = running ] && say "OLDER | made ready once more, it moved with the same words" || wrong "it is not there"
  on $OLD 'ferry moves --end shop' < /dev/null > /dev/null 2>&1; gone $OLD; gone $NEW
}
# machine CALLS: a new `shop` on the old server, with Postgres at full work, that has been made ready
machine() {
  gone $OLD; gone $NEW; local program=../postgres.sh size='--cpus 2 --memory 2G'; [ -z "$SMALL" ] || { program=../postgres-small.sh size='--memory 1G'; }
  { cat ../move/talk.py; } | on $OLD 'cat > /tmp/talk.py'; { printf '%s\n' '[ -e /booted ] || { touch /booted; sync; exec sleep 999; }' 'command -v python3 > /dev/null || (apt-get update; apt-get install -y python3) > /dev/null 2>&1' "python3 -u -c \"\$TALK\" serve $1 &"; cat $program; } | on $OLD 'cat > /tmp/run.sh'
  on $OLD "net=\$(vx --json network list | jq -r '[.. | objects | select(.name? == \"shops\") | .id][0] // empty'); [ -n \"\$net\" ] || net=\$(vx --json network create --name shops --range 10.64.7.0/24 | $id); disk=\$(vx --json disk from-image docker.io/library/postgres:17 --name shop | $id); vx disk wait \$disk
    m=\$(vx --json machine create \$disk --name shop $size --net eth0=\$net:10.64.7.2 --env PACE=$PACE --env TALK=\"\$(cat /tmp/talk.py)\" -- bash -c \"\$(cat /tmp/run.sh)\" | $id); vx machine wait \$m running; sleep 4; ferry ready shop --grace 5" < /dev/null > $out/machine 2>&1
  for _ in $(seq 300); do [ "$(inside $OLD 'test -e /dev/shm/ready && command -v python3 > /dev/null && echo it is' 2> /dev/null)" = 'it is' ] && return; sleep 1; done; wrong "Postgres never came up: $(tail -3 $out/machine)"; exit 1
}
# asks HOST SECONDS PORT PORT PORT: the clients. 20 conversations, 3 downloads, and 8 that write into Postgres
asks() {
  python3 ../move/talk.py ask "$1" "$2" "$3" "$4" > /tmp/talked 2>&1 & talks=$!; WAITS=$out/waits.$6 python3 ../move/db.py "$1" "$5" "$2" 8 > /tmp/db 2>&1 & writes=$!
}
answered() {
  wait $talks; wait $writes || wrong "writes: $(tail -1 /tmp/db)"; grep -q '^chat *20 open, 0 broke' /tmp/talked && grep -q '^bulk *3 open, 0 broke' /tmp/talked || wrong "conversations: $(grep open, /tmp/talked | paste -sd';' -)"; ! grep -qE '^outward .* [1-9][0-9]* broke' /tmp/talked || wrong "the connection it opened itself"
}
result() { echo "$(grep -oE '^[a-z]+ +[0-9]+ open, [0-9]+ broke|longest wait [0-9.]+ s' /tmp/talked | tr -s ' ' | paste -sd' ' -) | $(tail -1 /tmp/db)"; }

# Back and forth, each time with new clients that came before the move, at the address of the server the machine leaves.
moves() {
  machine "$ME"; local k here=$OLD there=$NEW first p code held bad; first=$(boot $OLD); [ ${#first} = 36 ] || { wrong "the machine does not say when it started: $first"; return; }
  for k in $(seq "$MOVES"); do bad=$fails
    p=("$(public $here 7000)" "$(public $here 7001)" "$(public $here 5432)"); opens $here "${p[0]}" && opens $here "${p[2]}" || return
    asks $here "$STAY" "${p[@]}" $k; sleep 10; code=$(receives $there); on $here "ferry move shop '$code'" < /dev/null > $out/move.$k 2>&1 || wrong "ferry move: $(tail -2 $out/move.$k)"
    on $here 'sleep 1; ferry moves' < /dev/null >> $out/move.$k 2>&1; answered; held=$(grep -oE 'held still for [0-9.]+ s' $out/move.$k | head -1)
    [ "$(phase $there)" = running ] || wrong "it is $(phase $there) at the new place"; [ -n "$first" ] && [ "$(boot $there)" = "$first" ] || wrong "it started anew"; whole $there
    say "MOVE | $k |$(model $here) to$(model $there) | $held | $(result)"; [ $fails = $bad ] || why $there move.$k
    [ -n "$held" ] || { say "it did not move: the rest of this is not tried"; return; }
    on $here 'ferry moves --end shop' < /dev/null > /dev/null 2>&1; gone $here; for _ in $(seq 60); do on $there 'ferry moves' < /dev/null | grep -q '^No machine' && break; sleep .5; done
    code=$here here=$there there=$code; [ $fails -lt 5 ] || { say "too much is wrong to go on"; return; }
  done
}
# The same clients all the time, at the front's address, while the machine goes back and forth behind it. After each move ferry has
# to say that the server it left can be switched off. At the end the first server is deleted, or loses its power.
front() {
  machine 127.0.0.1; local k here=$OLD there=$NEW first code card off began; first=$(boot $OLD); [ ${#first} = 36 ] || { wrong "the machine does not say when it started: $first"; return; }; [ $((FRONTS % 2)) = 1 ] || FRONTS=$((FRONTS + 1))
  card=$(on $FRONT "ip -4 route get 1.1.1.1 | grep -oE 'dev [^ ]+' | cut -d' ' -f2" < /dev/null)
  code=$(on $FRONT "ferry front --at $FRONT --card $card" < /dev/null 2> $out/front | sed "s/.*'\(.*\)'.*/\1/"); [ -n "$code" ] || { wrong "ferry front: $(tail -2 $out/front)"; return; }
  on $OLD "ferry behind shop '$code' --open 17000:7000 --open 17001:7001 --open 5432" < /dev/null > $out/behind 2>&1 || { wrong "ferry behind: $(tail -2 $out/behind)"; return; }
  opens $FRONT 17000 && opens $FRONT 5432 || return; ! timeout 3 bash -c "echo > /dev/tcp/$FRONT/7000" 2> /dev/null || wrong "a port nobody named is open"
  asks $FRONT $((FRONTS * EVERY + 600)) 17000 17001 5432 front; sleep 10; began=$(date +%s)
  for k in $(seq "$FRONTS"); do
    code=$(receives $there); on $here "ferry move shop '$code'" < /dev/null > $out/front.$k 2>&1 || wrong "ferry move: $(tail -2 $out/front.$k)"; off=$(date +%s); on $here 'ferry moves' < /dev/null >> $out/front.$k 2>&1
    on $here 'timeout 240 ferry moves --off shop' < /dev/null > $out/off.$k 2>&1; grep -q 'can be switched off now' $out/off.$k || wrong "off: $(tail -2 $out/off.$k)"; ! grep -q 'broken by that' $out/off.$k || wrong "it broke something"
    say "FRONT | $k |$(model $here) to$(model $there) | $(grep -oE 'held still for [0-9.]+ s' $out/front.$k | head -1) | could be switched off $(($(date +%s) - off)) s later"
    [ "$(phase $there)" = running ] || wrong "it is $(phase $there) at the new place"; [ -n "$first" ] && [ "$(boot $there)" = "$first" ] || wrong "it started anew"
    [ $k = "$FRONTS" ] || { gone $here; for _ in $(seq 60); do on $there 'ferry moves' < /dev/null | grep -q '^No machine' && break; sleep .5; done; while [ $(($(date +%s) - began)) -lt $((k * EVERY)) ]; do sleep 1; done; }
    code=$here here=$there there=$code; [ $fails -lt 5 ] || { say "too much is wrong to go on"; why $here front; kill $talks $writes; return; }
  done
  # Whoever watches deletes it. If nobody does, it is switched off from here.
  touch $out/delete-old; for k in $(seq 60); do ping -c 1 -W 2 $OLD > /dev/null 2>&1 || break; sleep 2; done
  ! ping -c 1 -W 2 $OLD > /dev/null 2>&1 || on $OLD 'sudo systemctl poweroff --force' < /dev/null; sleep 5; ! ping -c 2 -W 2 $OLD > /dev/null 2>&1 || wrong "the old server still answers"
  off=$(date +%s); say "OFF | the old server is gone"; kill -0 $talks 2> /dev/null || wrong "the clients had ended before that"; answered; say "FRONT | went on for $(($(date +%s) - off)) s after the old server was gone | $(result)"; whole $NEW; [ $fails = 0 ] || why $NEW end; on $FRONT 'ferry fronts' < /dev/null
}
[ $# -gt 0 ] || set -- prepare moves front
for part in "$@"; do case $part in prepare|update|older|moves|front) say "--- $part"; $part;; *) wrong "there is no part $part";; esac; done
[ $fails = 0 ]
