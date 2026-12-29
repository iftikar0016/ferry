#!/usr/bin/env bash
# A computer of GitHub's with a virtax cluster and the ferry that this very run has built, for model.yml.
set -uo pipefail; cd "$(dirname "$0")/../.." || exit
grep -m1 'model name' /proc/cpuinfo; proof/move/lay.sh; CARD=out0 ADDR=198.51.100.1 proof/cluster.sh "$VIRTAX" 2>&1 | tail -3
gh run download "$GITHUB_RUN_ID" -n ferry -D /tmp/ferry && (cd /tmp/ferry && sha256sum ferry.tar.gz > SHA256SUMS) && sudo env FERRY_FROM=file:///tmp/ferry sh install.sh && . ~/virtax/env && vx version && ferry --version
