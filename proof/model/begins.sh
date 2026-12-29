#!/usr/bin/env bash
# The weak spot `command` (walk.py): `ferry visit` and `ferry move` are ended, as with Ctrl-C, right after they began.
#   begins.sh      on a computer with a virtax cluster, as in proof/visit/one.sh
set -uo pipefail; cd "$(dirname "$0")" || exit; . ../visit/one.sh; postgres begins; [ "$(phase begins)" = running ] || { echo "NOT TESTED | the machine does not run"; exit 1; }
records() { sudo sh -c "ls /var/lib/ferry/$1/*.json 2> /dev/null | wc -l"; }
half=$(python3 -c 'import base64,os; print(base64.urlsafe_b64encode(os.urandom(32)).decode().rstrip("="))')
tries() {
  local kind=$1 unit=$2 after before; shift 2
  for after in .06 .08 .1 .12 .14 .17 .2 .24 .28 .33 .4 .5 .6 .7; do
    before=$(records "$kind"); sudo --preserve-env=VIRTAX_API,VIRTAX_API_KEY timeout -s INT -k 5 $after ferry "$@" > /tmp/said 2>&1; sleep 2
    if [ "$(records "$kind")" -gt "$before" ]; then
      if systemctl list-units --all --plain --no-legend "$unit-*" | grep -q running; then sudo --preserve-env=VIRTAX_API,VIRTAX_API_KEY timeout 60 ferry $([ $kind = visits ] && echo visits --home begins || echo moves) > /dev/null 2>&1; [ $kind = visits ] || for _ in $(seq 60); do ferry moves | grep -q '^No machine' && break; sleep 1; done; ferry moves | grep -q '^No machine' || { sudo systemctl stop "$unit-*"; sudo sh -c "rm -f /var/lib/ferry/$kind/*"; }; continue; fi
      echo "SHOWN | ferry $1, ended after $after s: its record is there, and no service"; return 0
    fi
  done; echo "NOT SEEN | ferry $1: none of these moments left a record without a service"; return 1
}
said() { echo "  $ ferry $*"; sudo --preserve-env=VIRTAX_API,VIRTAX_API_KEY timeout 70 ferry "$@" 2>&1 | tail -2 | sed 's/^/    /'; }
tries visits ferry-visit visit begins && { said visits; said visits --home begins; said visit begins; said move begins "198.51.100.2:7600#00000001.$half.$half"; }
sudo sh -c 'rm -f /var/lib/ferry/visits/*'
tries moves ferry-move move begins "198.51.100.2:7600#00000002.$half.$half" && { said moves; said moves --end begins; said move begins "198.51.100.2:7600#00000003.$half.$half"; said visit begins; }
sudo sh -c 'rm -f /var/lib/ferry/moves/*'; echo "BEGINS done"
