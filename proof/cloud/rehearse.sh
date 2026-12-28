#!/usr/bin/env bash
# test.sh as it will run at Google, but on three virtual servers on one computer of GitHub's: nothing is paid, and all stand side
# by side. It says whether the test itself works. How long a move takes here says nothing.
set -uo pipefail; cd "$(dirname "$0")" || exit; . ../power/server.sh
a() { vm=/tmp/vm-a address=198.51.100.1 card=line1 MEMORY=5500M; "$@"; }; b() { vm=/tmp/vm-b address=198.51.100.3 card=line3 MEMORY=5500M; "$@"; }; c() { vm=/tmp/vm-c address=198.51.100.4 card=line4 MEMORY=1500M; "$@"; }
mkdir -p /tmp/vm-{a,b,c}; for v in a b c; do $v make_server; $v power_on || exit 1; done
rm -rf ~/ferry ~/out; ln -s "$(cd ../.. && pwd)" ~/ferry; cp /tmp/ferry/ferry.tar.gz ~/ferry.tar.gz; cp "$key" ~/cloud.key; chmod 600 ~/cloud.key; echo 'OLD=198.51.100.1 NEW=198.51.100.3 FRONT=198.51.100.4 ME=198.51.100.2' > ~/cloud.env; mkdir -p ~/out
(until [ -e ~/out/delete-old ]; do sleep 1; done; a cut_power; echo "the old server has no power any more") & waits=$!
CLOUD_USER=me SMALL=1 MOVES=${MOVES:-2} FRONTS=${FRONTS:-3} STAY=40 EVERY=60 ./test.sh "$@"; how=$?; kill $waits 2> /dev/null; cat ~/out/why.* 2> /dev/null; sudo dmesg | grep -iE 'segfault|general protection|trap invalid' | tail -5; [ $how = 0 ] || { tail -n 15 ~/out/prepare.* ~/out/machine ~/out/front* ~/out/off* 2> /dev/null; }; exit $how
