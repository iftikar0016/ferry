#!/usr/bin/env bash
# A way from the internet to a port of this computer, by a Quick Tunnel of Cloudflare's, without an account.
#
#   tunnel.sh CLOUDFLARED PORT PATH FOLDER [SECONDS]     says the address, once PATH is reached by it from the internet
#
# A tunnel has its name at once, but Cloudflare publishes that after a few seconds or after some minutes, as it happens. Now and then
# one is not given out at all. So a few are opened one after the other, and the first that is reached is taken; the others end. What
# happens is said on the error output. Whoever asks for a name too soon hears that there is none, and a name server that others share
# remembers that for a minute, for everybody. So the one is asked that has the names itself.
set -uo pipefail; program=$1 port=$2 path=$3 at=$4 most=${5:-360}; mkdir -p "$at"; since=$(date +%s); opened=0 ways=() names=() steps=() asks=
past() { echo $(($(date +%s) - since)); }
says() { echo "$(date +%T) tunnel $1 $2 after $(past) s" >&2; }
command -v dig > /dev/null || { sudo apt-get update -qq; sudo apt-get install -y -qq bind9-dnsutils; } > /dev/null 2>&1
while [ "$(past)" -lt "$most" ]; do
  if [ $opened -lt 4 ] && [ "$(past)" -ge $((opened * 30)) ]; then
    opened=$((opened + 1)); steps[opened]=opened; nohup "$program" tunnel --no-autoupdate --url "http://127.0.0.1:$port" > "$at/tunnel.$opened" 2>&1 < /dev/null & ways[opened]=$!
  fi
  sleep 2; [ -n "$asks" ] || asks=$(dig +short +time=3 +tries=2 NS trycloudflare.com 2> /dev/null | grep -m1 cloudflare)
  for one in $(seq $opened); do
    if [ "${steps[one]}" = opened ]; then
      grep -a 'Registered tunnel connection' "$at/tunnel.$one" > /dev/null || continue
      names[one]=$(grep -aoE 'https://[a-z0-9-]+\.trycloudflare\.com' "$at/tunnel.$one" | sed -n 1p); names[one]=${names[one]#https://}; steps[one]=registered; says "$one" "(${names[one]}) is registered"
    fi
    there=$(dig +short +time=3 +tries=1 A "${names[one]}" "@${asks:-kevin.ns.cloudflare.com}" 2> /dev/null | sed -nE '/^[0-9.]+$/{p;q;}'); [ -n "$there" ] || continue
    [ "${steps[one]}" = published ] || { steps[one]=published; says "$one" "has its name published ($there)"; }
    code=$(curl -s -m 8 -o /dev/null -w '%{http_code}' --resolve "${names[one]}:443:$there" "https://${names[one]}$path"); [ "$code" = 200 ] || { [ "$code" = "${last:-}" ] || says "$one" "answers $code"; last=$code; continue; }
    says "$one" "is reached"; for other in $(seq $opened); do [ "$other" = "$one" ] || kill "${ways[other]}" 2> /dev/null; done
    echo "https://${names[one]}"; exit 0
  done
done
for one in $(seq $opened); do echo "tunnel $one: ${steps[one]}, ${names[one]:-no name}" >&2; grep -aE 'ERR|WRN' "$at/tunnel.$one" | tail -n 3 | cut -c1-240 >&2; kill "${ways[one]}" 2> /dev/null; done; exit 1
