#!/usr/bin/env bash
# The rule that keeps what was confirmed through a power cut is broken on purpose, and the test has to notice.
set -uo pipefail; cd "$(dirname "$0")/../.."; rule=proof/power/broken/$1.patch; git apply "$rule" || exit 2
sudo apt-get install -y -qq musl-tools > /dev/null; rustup target add x86_64-unknown-linux-musl > /dev/null 2>&1; cargo build -q --release --target x86_64-unknown-linux-musl --bin ferry || exit 2
rm -rf /tmp/new; mkdir /tmp/new; tar xzf /tmp/ferry/ferry.tar.gz -C /tmp/new; cp target/x86_64-unknown-linux-musl/release/ferry /tmp/new/bin/ferry; tar czf /tmp/ferry/ferry.tar.gz -C /tmp/new .
proof/power/power.sh away away away 2>&1 | tee /tmp/said; ! grep -q '^NOT TESTED' /tmp/said || exit 1; ! grep -q '^Postgres does not answer at port' /tmp/said || { echo "BROKEN | $1 | nothing is tested: its new machine never answered"; exit 1; }; grep 'rows are lost' /tmp/said | grep -qv 'NEVER LEFT' && { echo "BROKEN | $1 | noticed"; exit 0; }; echo "BROKEN | $1 | NOT NOTICED"; exit 1
