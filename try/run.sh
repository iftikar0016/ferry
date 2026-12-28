#!/usr/bin/env bash
# One click: a live server on a computer of GitHub's, a link to it, and an end by itself (.github/workflows/try.yml).
#
#   run.sh make       makes this computer a virtax cluster of one server, with a Redis in a machine and Ferry beside it
#   run.sh opens      has clients write to that Redis, starts a visit, and says the link, also in the file LINK
#   run.sh waits      waits until the visit is over or the time is up, calls the machine home, and looks whether anything is lost
#
# For a computer that is thrown away afterwards. BEGAN is when all of it began, in seconds; MINUTES how long it may take.
set -uo pipefail; cd "$(dirname "$0")/.." || exit 1
virtax=0.1.25 vx=b4ef6de687b9ef43fd5be8166d1b77f4efc59cdcb96f19af5be98f923cb58b11
ferry=${FERRY_FROM:-https://github.com/iftikar0016/ferry/releases/download/v0.6.0}
tunnel=2026.12.2 cloudflared=758796d8fdea3c095a6899865e50a7a80b99d12d63a6e0e881ac14dcb1da51c2
clients=8 at=/tmp/try; mkdir -p "$at"; ends=$((${BEGAN:-$(date +%s)} + ${MINUTES:-20} * 60))
[ "${1:-}" != waits ] || ends=$(cat "$at/ends")
id() { jq -r .id; }
as_root() { sudo --preserve-env=VIRTAX_API,VIRTAX_API_KEY "$@"; }
say() { echo "$(date +%T) $*"; }
fail() { echo "::error::$*"; exit 1; }
# fetched URL SHA256 FILE: only what is what it has to be is used
fetched() { curl -fsSL --retry 5 -o "$3" "$1" && echo "$2  $3" | sha256sum -c --quiet || fail "$1 is not what it has to be"; }
over() { [[ $(as_root ferry visits 2>&1) = 'No machine'* ]]; }

case ${1:-} in
make)
  # A virtax worker wants 20 GiB free, and these computers come with less. What nobody needs here goes, beside the rest.
  (sudo rm -rf /usr/local/lib/android /usr/share/dotnet /usr/share/swift /opt/hostedtoolcache/CodeQL /usr/local/.ghcup /opt/microsoft /opt/google/{cloud,earth}*) > /dev/null 2>&1 &
  until [ "$(df --output=avail -B1G /var/lib | tail -1)" -ge 28 ] || ! kill -0 $! 2> /dev/null; do sleep 1; done
  say "a virtax cluster is made"; proof/move/lay.sh; CARD=out0 ADDR=198.51.100.1 proof/cluster.sh $virtax > "$at/cluster" 2>&1 || { tail -20 "$at/cluster"; fail "the virtax cluster was not made"; }; tail -2 "$at/cluster"
  fetched "https://storage.googleapis.com/virtax-releases/releases/$virtax/vx-linux-x86_64.tar.gz" $vx "$at/vx.tar.gz"; tar xzf "$at/vx.tar.gz" -C ~/.local/bin vx; . ~/virtax/env; say "$(vx version | head -1)"
  curl -fsSL --retry 5 -o "$at/install.sh" "$ferry/install.sh" && sudo env FERRY_FROM="$ferry" sh "$at/install.sh" || fail "Ferry was not installed from $ferry"
  net=$(vx --json network create --name try | id); disk=$(vx --json disk from-image docker.io/library/redis:8 --name redis | id); vx disk wait "$disk" > /dev/null || fail "the image of Redis did not come"
  machine=$(vx --json machine create "$disk" --name redis --memory 256M --net eth0="$net" -- docker-entrypoint.sh redis-server | id); vx machine wait "$machine" running > /dev/null || fail "the machine does not run"
  way=$(vx --json port allocate ports tcp); vx port route "$(id <<< "$way")" --to "$machine:eth0:6379" > /dev/null; port=$(jq -r .port <<< "$way"); echo "$port" > "$at/port"
  for _ in $(seq 200); do [[ $(sudo ip netns exec world bash -c "exec 3<> /dev/tcp/198.51.100.1/$port; echo PING >&3; timeout 2 head -c 5 <&3" 2> /dev/null) = *PONG* ]] && { up=1; break; }; sleep .3; done; [ -n "${up:-}" ] || fail "Redis does not answer from outside"; say "Redis answers from outside"
  # What its visitor is likely to use in the shell is read once, so that it is in the machine's memory and comes with it, all in
  # one go. Read in the tab for the first time, each small piece of it would cost the way to this computer and back.
  vx machine exec "$machine" -- bash -c 'cd; bash -ilc "ls -la; redis-cli info; redis-cli dbsize; timeout 1 redis-cli monitor; cat /proc/meminfo; df; uname -a; date" > /dev/null 2>&1
    all=$(for one in bash sh ls cat head tail grep sed awk date df du wc sort sleep timeout uname id env dmesg touch rm mkdir redis-cli; do command -v $one; done); cat $all $(ldd $all 2> /dev/null | grep -oE "/[^ :]+" | sort -u) > /dev/null; echo "read: $(grep -E "^Cached" /proc/meminfo)"' < /dev/null 2>&1 | tail -1;;
opens)
  . ~/virtax/env; port=$(cat "$at/port"); rm -f "$at/until"
  # They are behind a card of their own, as somebody outside is. They end when the file `until` is there.
  sudo ip netns exec world "$(command -v node)" try/clients.mjs 198.51.100.1 "$port" $clients "$at/clients.json" "$at/until" > "$at/clients.end" 2> "$at/clients.says" &
  key=$(as_root ferry visit redis 2> "$at/visit") || { cat "$at/visit"; fail "the visit does not begin"; }; key=${key#*#}
  echo $ends > "$at/ends"; token=$(head -c 24 /dev/urandom | base64 | tr '+/' '-_')
  TOKEN=$token CLIENTS=$at/clients.json STATE=$at/gate.json ENDS=$at/ends nohup node try/gate.mjs 7700 7602 > "$at/gate" 2>&1 &
  fetched "https://github.com/cloudflare/cloudflared/releases/download/$tunnel/cloudflared-linux-amd64" $cloudflared "$at/cloudflared"; chmod +x "$at/cloudflared"
  command -v dig > /dev/null || { sudo apt-get update -qq; sudo apt-get install -y -qq bind9-dnsutils; } > /dev/null 2>&1
  names=$(dig +short NS trycloudflare.com | head -1); names=${names:-kevin.ns.cloudflare.com}
  # A tunnel has its name at once, but Cloudflare publishes that after a few seconds or after three minutes, as it happens. Now and then
  # one is not given out at all. So a few are opened one after the other, and the first that is reached is taken. Whoever asks for a
  # name too soon hears that there is none, and a name server that others share remembers that for a minute, for everybody. So the
  # one is asked that has the names itself.
  address= opened=0 ways=() since=$(date +%s)
  while [ -z "$address" ] && [ $(($(date +%s) - since)) -lt 360 ]; do
    if [ $opened -lt 4 ] && [ $(($(date +%s) - since)) -ge $((opened * 30)) ]; then
      opened=$((opened + 1)); nohup "$at/cloudflared" tunnel --no-autoupdate --url http://127.0.0.1:7700 > "$at/tunnel.$opened" 2>&1 & ways+=($!)
    fi
    sleep 2
    for try in $(seq $opened); do
      grep -aq 'Registered tunnel connection' "$at/tunnel.$try" || continue
      name=$(grep -aoE 'https://[a-z0-9-]+\.trycloudflare\.com' "$at/tunnel.$try" | head -1); name=${name#https://}
      there=$(dig +short +time=3 +tries=1 A "$name" @"$names" 2> /dev/null | grep -m1 -E '^[0-9.]+$') || continue
      [ "$(curl -s -m 8 --resolve "$name:443:$there" "https://$name/numbers" | jq -r '.clients // 0' 2> /dev/null)" = $clients ] || continue
      address=https://$name; say "tunnel $try is reached, $(($(date +%s) - since)) s after the first was opened"; break
    done
  done
  [ -n "$address" ] || { for try in $(seq $opened); do echo "tunnel $try:"; tail -n 4 "$at/tunnel.$try" | cut -c1-220; done; fail "no tunnel was reached in six minutes. Start the workflow again"; }
  for one in "${!ways[@]}"; do [ $((one + 1)) = "$try" ] || kill "${ways[one]}" 2> /dev/null; done
  # However long that took, its visitor has time.
  [ $((ends - $(date +%s))) -ge 720 ] || ends=$(($(date +%s) + 720)); echo $ends > "$at/ends"
  link="$address/$token#$key"; echo "$link" > "$at/link"
  printf '\n\n  Open this in your browser. It works once, and until %s UTC:\n\n  %s\n\n' "$(date -u -d "@$ends" +%H:%M)" "$link";;
waits)
  . ~/virtax/env; said=
  while [ "$(date +%s)" -lt $((ends - 60)) ]; do
    now=$(as_root ferry visits 2>&1 | head -1 | cut -c1-120); [ "$now" = "$said" ] || { say "$now | $(jq -c '{connected, writes, lost}' "$at/clients.json")"; said=$now; }
    # Once it is home, its visitor sees for two minutes how it goes on.
    ! over || { left=$((ends - 60 - $(date +%s))); sleep $((left > 120 ? 120 : left > 0 ? left : 0)); break; }; sleep 1
  done
  over || { say "the time is up: it is called home"; timeout 90 sudo --preserve-env=VIRTAX_API,VIRTAX_API_KEY ferry visits --home redis 2>&1 | tail -1; }
  sleep 5; touch "$at/until"; for _ in $(seq 70); do [ "$(jq -r .over "$at/clients.json")" = true ] && break; sleep 1; done
  end=$(cat "$at/clients.json"); visit=$(as_root ferry visits 2>&1 | sed -n 's/^  the last, //p' | head -1); came=$(jq .came "$at/gate.json")
  good=$(jq '.over and .connected == .clients and .lost == 0 and .doubled == 0 and .writes > 0' <<< "$end"); over || good=false
  [ "$came" != null ] || visit=
  { [ "$came" != null ] && echo "### The server was in your browser, and is home again" || echo "### Nobody came for the server"
    echo; echo "| | |"; echo "|---|---|"; [ -z "$visit" ] || echo "| The visit | $visit |"
    jq -r '"| Clients that stayed connected | \(.connected) of \(.clients) |", "| Writes confirmed to them | \(.writes) |", "| Of these lost | \(.lost) |", "| The longest wait of any | \(.longest / 1000) s |"' <<< "$end"; } | tee -a "${GITHUB_STEP_SUMMARY:-/dev/null}"
  sudo pkill -f "$at/cloudflared"; pkill -f try/gate.mjs
  [ "$good" = true ] || { jq -c .why <<< "$end"; sudo journalctl -u 'ferry-visit-*' --no-pager -o cat | tail -40; fail "something was lost, or a client was cut off"; };;
*) sed -n 2,8p "$0"; exit 2;;
esac
