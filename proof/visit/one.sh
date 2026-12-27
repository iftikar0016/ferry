# What the tests of a visit share (sourced): one computer with a virtax cluster, and a small world outside of it.
root=$(cd "$(dirname "${BASH_SOURCE[0]}")/../.." && pwd); moving=$root/proof/move
id() { jq -r .id; }
as_root() { sudo --preserve-env=VIRTAX_API,VIRTAX_API_KEY,FERRY_STEPS,FERRY_TRIAL "$@"; }
world() { sudo ip netns exec world "$@"; }
phase() { vx --json machine list | jq -r "[.. | objects | select(.name? == \"$1\") | .phase][0] // \"none\""; }
ready() { for _ in $(seq 400); do vx machine exec "$1" -- test -e /dev/shm/ready 2> /dev/null < /dev/null && return; sleep .5; done; echo "Postgres never came up in $1"; vx machine exec "$1" -- tail -5 /var/log/pg.log < /dev/null; return 1; }
public() { local i; i=$(vx --json port allocate ports tcp); vx port route "$(id <<< "$i")" --to "$1:eth0:$2" > /dev/null; jq -r .port <<< "$i"; }
# postgres NAME [MEMORY]: a machine with Postgres at work; its id is in $machine, its public port in $p
postgres() {
  net=${net:-$(vx --json network create --name visits | id)}; disk=${disk:-$(vx --json disk from-image docker.io/library/postgres:17 --name visits | id)}; vx disk wait "$disk" > /dev/null
  local copy; copy=$(vx --json disk copy "$disk" --name "$1" | id); vx disk wait "$copy" > /dev/null
  machine=$(vx --json machine create "$copy" --name "$1" --memory "${2:-1G}" --net eth0="$net" -- bash -c "$(cat "$root/proof/postgres-small.sh")" | id); vx machine wait "$machine" running > /dev/null
  ready "$machine"; p=$(public "$machine" 5432); world python3 "$moving/db.py" 198.51.100.1 "$p" wait
}
# watches: notes twice a second what Postgres's processes wait for, in a file in the machine, until `watched` is asked
watches() { timeout 20 vx machine exec "$machine" -- sh -c 'rm -f /dev/shm/waits; (while :; do echo "select extract(epoch from clock_timestamp())::numeric(14,2), string_agg(backend_type || chr(32) || coalesce(wait_event, state), chr(44) order by backend_type) from pg_stat_activity where pid <> pg_backend_pid() and state is distinct from chr(105)||chr(100)||chr(108)||chr(101) and coalesce(wait_event_type, chr(45)) <> chr(65)||chr(99)||chr(116)||chr(105)||chr(118)||chr(105)||chr(116)||chr(121);"; sleep .5; done | psql -h 127.0.0.1 -U postgres -At > /dev/shm/waits 2>&1) > /dev/null 2>&1 & echo $! > /dev/shm/watch' < /dev/null; }
# watched LINES: what it noted while the clients waited longest
watched() { timeout 20 vx machine exec "$machine" -- sh -c 'cat /dev/shm/waits; ls -l --time-style=+%s /var/lib/postgresql/data/pg_wal | tail -4; tail -4 /var/log/pg.log' < /dev/null | sed 's/^/  watched: /' | cut -c1-300 | tail -"$1"; }
# waited_or_slow SECONDS: the same, or Postgres was at work itself all that time. Now and then it makes a new file of 16 MiB for
# its log, and all who write wait for that. In a tab on GitHub's computers it takes seconds.
waited_or_slow() {
  waited "$1" && return; local makes; makes=$(timeout 20 vx machine exec "$machine" -- grep -c WalInit /dev/shm/waits < /dev/null); echo "  Postgres made a new file for its log for about $(awk "BEGIN { print $makes * .6 }") s"
  waited "$(awk "BEGIN { print 3 + $makes * .75 }")"
}
# waited SECONDS: whether no client waited longer than that for an answer
waited() { awk -v most="$1" 'match($0, /longest wait [0-9.]+/) { ok = substr($0, RSTART + 13, RLENGTH - 13) + 0 < most } END { exit !ok }' /tmp/db; }
# quiet: says what clients wait for that got no answer for a second, if there are any
# The connection that made the table is done, and waits for nothing.
quiet() { [ "$(world ss -tnoiH state established "( dport = :$p )" | paste - - | grep -cE 'lastrcv:[0-9]{4,}')" -le 1 ] || hangs 1 0; }
# hangs PID SECONDS: waits for the clients, and says what they wait for when that takes longer than it should
hangs() {
  for _ in $(seq "$2"); do kill -0 "$1" 2> /dev/null || return 0; sleep 1; done
  echo "  hangs: a client waits still, $(date +%s.%N | cut -c1-14)"; [ ! -e /tmp/cap ] || sudo tcpdump -r /tmp/cap -tt -n -S 2> /dev/null | grep -E "\.($(world ss -tnH state established "( dport = :$p )" | awk '{print $3}' | sed "s/.*://" | paste -sd"|" -))[ :>]" | tail -40 | cut -c1-200 | sed "s/^/  hangs packets: /"; world ss -tnoi state established "( dport = :$p )" | paste - - | grep -vE ' 0 +0 ' | sed 's/^/  hangs outside: /' | cut -c1-420
  timeout 20 vx machine exec "$machine" -- sh -c 'psql -h 127.0.0.1 -U postgres -Atc "select pid, state, wait_event_type, wait_event, now() - state_change, left(query, 60) from pg_stat_activity where client_addr is not null and client_addr <> '"'127.0.0.1'"'"; cat /proc/net/tcp; cat /proc/uptime; for p in $(psql -h 127.0.0.1 -U postgres -Atc "select pid from pg_stat_activity where application_name = '"''"' and client_addr is not null"); do echo "$p $(cat /proc/$p/wchan) $(cut -d" " -f3 /proc/$p/stat)"; done; dmesg | tail -5' < /dev/null 2>&1 | sed 's/^/  hangs inside: /' | cut -c1-260
}
# records the heads of what goes over the outside line; a new recording begins with each call
records() { sudo pkill tcpdump; sudo rm -f /tmp/cap; sudo sh -c "ip netns exec world tcpdump -i eth0 -s 90 -U -w /tmp/cap tcp port $p > /dev/null 2>&1 &"; }
# they write until `enough` is said, and so many seconds at the most
enough() { touch /tmp/until; }
clients() { sudo rm -f /tmp/until; world env PATIENCE="${3:-45}" WAITS=/tmp/waits UNTIL=/tmp/until python3 "$moving/db.py" 198.51.100.1 "$p" "$1" "${2:-4}"; }
