#!/usr/bin/env bash
# One rule of a visit is broken on purpose (proof/visit/broken), and the test has to notice.
#   broken.sh NAME
set -uo pipefail; cd "$(dirname "$0")/../.."; rule=proof/visit/broken/$1.patch; says() { sed -n "s/^$1: //p" "$rule"; }
git apply "$rule" || exit 2; sudo apt-get install -y -qq musl-tools > /dev/null; rustup target add x86_64-unknown-linux-musl > /dev/null 2>&1
if grep -q '^+++ b/crates' "$rule"; then cargo build -q --release --target x86_64-unknown-linux-musl --bin ferry && sudo install -m 755 target/x86_64-unknown-linux-musl/release/ferry /usr/local/bin/ferry || exit 2; fi
if grep -q '^+++ b/tab' "$rule"; then
  git clone -q --depth 1 https://github.com/emscripten-core/emsdk.git /tmp/emsdk; /tmp/emsdk/emsdk install 7.0.5 > /dev/null && /tmp/emsdk/emsdk activate 7.0.5 > /dev/null; (. /tmp/emsdk/emsdk_env.sh 2> /dev/null && tab/build.sh web out/web > /dev/null) || exit 2
  sudo cp out/web/machine.js /usr/local/lib/ferry/page/; gzip -9n < out/web/machine.wasm | sudo tee /usr/local/lib/ferry/page/machine.z > /dev/null; fi
case $1 in answers-at-once) proof/visit/trials.sh 1 1 "visit-stays run sleep 3; pkill -9 chrome" "visit-stays run sleep 4; pkill -9 chrome" "visit-stays run sleep 5; pkill -9 chrome";; *) MOST=1 proof/visit/trips.sh 2 12 home;; esac > /tmp/said 2>&1
grep -E '^(WRONG|TRIP|OK|TRIALS|TRIPS)' /tmp/said | cut -c1-400
# That something fails is not enough: the machine has to have been in the tab, and what fails has to be what this rule is for.
left=$(sudo journalctl -u 'ferry-visit-*' --no-pager -o cat | grep -c 'runs in the tab, and was held still'); word='NOT NOTICED'
grep -E '^(WRONG|TRIP)' /tmp/said | grep -qE "$(says Sign)" && [ "$left" -gt 0 ] && word=noticed
echo "BROKEN | $1 | $(says Rule) Broken: $(says Broken). | $left visits | $word"; [ "$word" = noticed ]
