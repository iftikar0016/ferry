#!/usr/bin/env bash
# All that Ferry's services and systemd have said of them on this computer, for fit.py: one line `unit TAB message` each.
sudo journalctl -u 'ferry-*' -o json --no-pager | jq -r 'select(.MESSAGE | type == "string") | (.UNIT // ._SYSTEMD_UNIT) + "\t" + (.MESSAGE | gsub("\n"; " "))'
