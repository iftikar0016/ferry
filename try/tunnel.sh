#!/usr/bin/env bash
# A way from the internet to a port of this computer, by a Quick Tunnel of Cloudflare's, without an account.
#
#   tunnel.sh opens CLOUDFLARED PORT FOLDER       opens three, and goes on at once. Nothing has to listen at PORT yet
#   tunnel.sh reaches PATH FOLDER [SECONDS]       says the address of the first by which PATH is reached from the internet, and ends the
#                                                 others. SECONDS is how long after `opens` it waits at the most
#
# A tunnel has its name at once, but Cloudflare publishes that after a few seconds, or after eight minutes, as it happens. Now and then
# one is not given out at all. So they are opened first of all, and there are three. What happens is said on the error output. Whoever
# asks for a name too soon hears that there is none, and a name server that others share remembers that for a minute, for everybody.
# So the one is asked that has the names itself.
set -uo pipefail; names=() steps=(opened opened opened) asks= last=
case ${1:-} in
opens)
  at=$4; mkdir -p "$at"; rm -f "$at"/tunnel.*; date +%s > "$at/tunnel.since"
  for one in 0 1 2; do nohup "$2" tunnel --no-autoupdate --url "http://127.0.0.1:$3" > "$at/tunnel.$one" 2>&1 < /dev/null & echo $! > "$at/tunnel.$one.pid"; sleep 1; done
  command -v dig > /dev/null || { sudo apt-get update -qq; sudo apt-get install -y -qq bind9-dnsutils; } > /dev/null 2>&1;;
reaches)
  path=$2 at=$3 most=${4:-720}; since=$(cat "$at/tunnel.since")
  says() { echo "$(date +%T) tunnel $1 $2, $(($(date +%s) - since)) s after it was opened" >&2; }
  while [ $(($(date +%s) - since)) -lt "$most" ]; do
    [ -n "$asks" ] || asks=$(dig +short +time=3 +tries=2 NS trycloudflare.com 2> /dev/null | sed -n '/cloudflare/{p;q;}')
    for one in 0 1 2; do
      if [ "${steps[one]}" = opened ]; then
        grep -a 'Registered tunnel connection' "$at/tunnel.$one" > /dev/null || continue
        names[one]=$(grep -aoE 'https://[a-z0-9-]+\.trycloudflare\.com' "$at/tunnel.$one" | sed -n '1s#https://##p'); [ -n "${names[one]}" ] || continue
        steps[one]=registered; says "$one" "is called ${names[one]}"
      fi
      there=$(dig +short +time=3 +tries=1 A "${names[one]}" "@${asks:-kevin.ns.cloudflare.com}" 2> /dev/null | sed -nE '/^[0-9.]+$/{p;q;}'); [ -n "$there" ] || continue
      [ "${steps[one]}" = published ] || { steps[one]=published; says "$one" "has its name published"; }
      code=$(curl -s -m 8 -o /dev/null -w '%{http_code}' --resolve "${names[one]}:443:$there" "https://${names[one]}$path"); [ "$code" = 200 ] || { [ "$code" = "$last" ] || says "$one" "answers $code"; last=$code; continue; }
      says "$one" "is reached"; for other in 0 1 2; do [ "$other" = "$one" ] || kill "$(cat "$at/tunnel.$other.pid")" 2> /dev/null; done
      echo "https://${names[one]}"; exit 0
    done; sleep 2
  done
  for one in 0 1 2; do echo "tunnel $one: ${steps[one]}, ${names[one]:-no name}" >&2; grep -aE 'ERR|WRN' "$at/tunnel.$one" | tail -n 3 | cut -c1-240 >&2; done; exit 1;;
*) sed -n 2,7p "$0"; exit 2;;
esac
