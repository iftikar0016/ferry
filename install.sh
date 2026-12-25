#!/bin/sh
# Installs ferry on a virtax worker, or a newer one over it.
#
#   curl -fsSL https://github.com/iftikar0016/ferry/releases/latest/download/install.sh | sudo sh
#
# It puts one program into /usr/local/bin and its parts into /usr/local/lib/ferry, and starts nothing. `sudo ferry
# uninstall` removes all of it again.
set -eu
from=${FERRY_FROM:-https://github.com/iftikar0016/ferry/releases/latest/download}

fail() { echo "ferry is not installed: $1" >&2; exit 1; }
[ "$(uname -sm)" = "Linux x86_64" ] || fail "it runs on Linux on x86-64 alone so far"
[ "$(id -u)" = 0 ] || fail "run this as root, with sudo"
[ -d /run/virtax/vmm ] || echo "No virtax worker runs on this server. ferry looks at links here, but cannot push or land." >&2

work=$(mktemp -d)
trap 'rm -rf "$work"' EXIT
curl -fsSL -o "$work/ferry.tar.gz" "$from/ferry.tar.gz" || fail "$from has no ferry.tar.gz"
curl -fsSL -o "$work/SHA256SUMS" "$from/SHA256SUMS" || fail "$from has no SHA256SUMS"
(cd "$work" && grep ' ferry.tar.gz$' SHA256SUMS | sha256sum -c --quiet) || fail "what came is not what was given out"
rm -rf /usr/local/lib/ferry
# The folders that are there stay as they are.
tar xzf "$work/ferry.tar.gz" --no-same-owner --no-overwrite-dir -C /usr/local
ferry --version
