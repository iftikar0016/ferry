#!/usr/bin/env bash
# A machine whose saved state names registers that hold nothing and that this server's kernel does not know. First with a
# ferry that leaves them in (proof/virtax/registers.patch), then with ferry as it is.
#   proof/virtax/registers.sh LINK BROKEN-FERRY
set -uo pipefail
echo "here: $(grep -m1 'model name' /proc/cpuinfo | cut -d: -f2), Linux $(uname -r), virtax $(vx version | head -1), $(vx cluster version | head -1)"
as_root() { sudo --preserve-env=VIRTAX_API,VIRTAX_API_KEY,FERRY_STEPS "$@"; }
echo "with them:"; as_root "$2" land "$1" --as with 2>&1 | tail -2 | cut -c1-400
sudo journalctl -u 'virtax-*' --no-pager -o cat | sed 's/\x1b\[[0-9;]*m//g' | grep -E "does not take the machine's MSR|every MSR" | tail -2 | cut -c1-400
echo "without them:"; FERRY_STEPS=1 as_root ferry land "$1" --as without 2>&1 | grep -E 'left out|goes on here|refused|cannot' | cut -c1-300
