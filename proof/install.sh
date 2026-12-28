#!/usr/bin/env bash
# install.sh [RUN]: installs ferry as anybody does, from the newest release; or, with a run of `check`, what that has built.
set -euo pipefail; root=$(cd "$(dirname "$0")/.." && pwd); [ -n "${1:-}" ] || { curl -fsSL "https://github.com/$GH_REPO/releases/latest/download/install.sh" | sudo sh; exit; }
mkdir -p /tmp/ferry; gh run download "$1" -n ferry -D /tmp/ferry; cd /tmp/ferry; sha256sum ferry.tar.gz > SHA256SUMS; sudo env FERRY_FROM=file:///tmp/ferry sh "$root/install.sh"
