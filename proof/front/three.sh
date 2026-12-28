# What the tests with three computers share (sourced). `10.99.0.x` joins them for the test itself: the front is .3, the old server .1
# and the new one .2, and those two reach each other through the front's computer. Ferry's own lines take three other ways, which
# `cut` cuts and `way` opens again: line-old and line-new from the servers to the front, and `move` from the old to the new.
me=$1; share=/srv/front; sudo mkdir -p $share; sudo chmod 777 $share; id() { jq -r .id; }; case $me in front) mine=10.99.0.3;; old) mine=10.99.0.1;; new) mine=10.99.0.2;; esac
F=10.99.0.3 O=10.99.0.1 N=10.99.0.2 FRONT=192.0.2.7 NEW=192.0.2.2 BACK=192.0.2.1; export FERRY_STEPS=1
[ $me = front ] && outside=203.0.113 || outside=198.51.100
tell() { echo "${2:-1}" > $share/.t; mv $share/.t "$share/$1"; }
heard() { for _ in $(seq "${3:-4000}"); do curl -fsS -m 3 "http://$1:8000/$2" 2> /dev/null && return; sleep .1; done; echo "never heard $2 from $1" >&2; return 1; }
world() { sudo ip netns exec world "$@"; }
way() { local port to; read -r port to < <(jq -r ".ways[\"$1\"] | \"\(.port) \(.to[0]) \(.to[1])\"" /tmp/ways.json); case $me/$1 in
  front/line-*) set -- "$1" gives 127.0.0.1 7700;; */line-*) set -- "$1" takes $FRONT 7700;; new/move) set -- "$1" both $BACK 7601;; *) set -- "$1" both $NEW 7601;; esac
  # shellcheck disable=SC2086 # an address and a port
  sudo setsid nohup /tmp/relay "$port" $to "$2" "$3" "$4" > /tmp/relay."$1" 2>&1 < /dev/null & sleep .1; }
severed() { local port; port=$(jq -r ".ways[\"$1\"].port" /tmp/ways.json); sudo pkill -f "^/tmp/relay $port "; }
phase() { vx --json machine list | jq -r "[.. | objects | select(.name? == \"$1\") | .phase][0] // \"none\""; }
which() { vx --json machine list | jq -r "[.. | objects | select(.name? == \"$1\") | .id][0]"; }
gone() { [ "$(phase "$1")" = none ] || { local m; m=$(which "$1"); vx machine stop "$m" --force --wait > /dev/null 2>&1; vx machine remove "$m" --disks all > /dev/null 2>&1; }; }
inside() { timeout 30 vx machine exec "$1" -- bash -c "$2" < /dev/null 2> /dev/null; }
ready() { for _ in $(seq 400); do vx machine exec "$1" -- test -e /dev/shm/ready < /dev/null 2> /dev/null && return; sleep .5; done; echo "Postgres never came up in $1"; vx machine exec "$1" -- tail -5 /var/log/pg.log; return 1; }
public() { local i; i=$(vx --json port allocate ports tcp); vx port route "$(id <<< "$i")" --to "$1:eth0:$2" > /dev/null; jq -r .port <<< "$i"; }
# What is left of ferry here, after a move whose traces the test does not want to keep.
swept() { local d u; for u in $(cd /etc/systemd/system && ls -d ferry-*.service 2> /dev/null); do sudo systemctl disable --now "$u" > /dev/null 2>&1; sudo rm -f "/etc/systemd/system/$u"; done; sudo systemctl daemon-reload
  sudo sh -c 'rm -rf /sys/fs/bpf/ferry* /var/lib/ferry/moves /var/lib/ferry/fronts'; for d in $(ip -br link | grep -oE '^ferry[a-z]?[0-9a-f]{8}'); do sudo ip link del "$d" 2> /dev/null; done; }
