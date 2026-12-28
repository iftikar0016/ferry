#!/usr/bin/env bash
# A machine that is on a visit, or only waits for its tab, is not put behind a front, and does not move. (That one behind a front does not go on a
# visit is tried in proof/front/front.sh, where there is a front.) Afterwards everything is as it was.
set -uo pipefail; cd "$(dirname "$0")"; . ./one.sh; fails=0; must() { "$@" > /dev/null 2>&1 || { fails=$((fails + 1)); echo "WRONG | not so: $*"; }; }
postgres shop; key() { head -c 32 /dev/urandom | base64 | tr '+/' '-_' | tr -d '='; }; boot() { timeout 20 vx machine exec "$machine" -- cat /proc/sys/kernel/random/boot_id < /dev/null; }; first=$(boot)
# The invitation of a front that does not exist: it is never asked, as the visit is seen before.
front="192.0.2.7:7700#00000001.$(key).$(key)"; as_root ferry visit shop > /tmp/link; as_root ferry visits
if as_root ferry behind shop "$front" --open 5432 > /tmp/behind 2>&1; then fails=1; echo "WRONG | it was put behind a front"; fi; cat /tmp/behind; must grep -q 'is on a visit, or waits for its tab' /tmp/behind; must grep -q '^No machine stands behind a front here' <<< "$(as_root ferry fronts)"
# Nor does it move then: its tab could open in the middle of that.
if as_root ferry move shop "192.0.2.7:7600#00000001.$(key).$(key)" > /tmp/moved 2>&1; then fails=1; echo "WRONG | it moved"; fi; cat /tmp/moved; must grep -q 'waits for its tab' /tmp/moved; must grep -q '^No machine' <<< "$(as_root ferry moves)"
as_root ferry visits --home shop; must grep -q '^No machine is on a visit' <<< "$(as_root ferry visits)"
# Now it may, but this front is not reached: nothing of it is left then either.
if as_root ferry behind shop "$front" --open 5432 > /tmp/behind 2>&1; then fails=1; echo "WRONG | a front that is not there was reached"; fi; cat /tmp/behind; must [ "$(grep -c 'on a visit' /tmp/behind)" = 0 ]; must grep -q '^No machine stands behind a front here' <<< "$(as_root ferry fronts)"; must [ -z "$(ip -br link | grep -oE '^ferry[a-z]?[0-9a-f]{8}')" ]
must [ "$(phase shop)" = running ]; must [ "$(boot)" = "$first" ]; world python3 "$moving/db.py" 198.51.100.1 "$p" wait || fails=1
echo "BEHIND done, $fails wrong"; [ $fails = 0 ]
