#!/usr/bin/env bash
# After trials on two computers (proof/move/both.sh): compares what both journals say with the model.
#   compare.sh old|new      the old one has the trials' own output in /tmp/old.tsv.said
set -uo pipefail; cd "$(dirname "$0")/../move" || exit; role=$1; . ./both.sh
../model/record.sh > "/tmp/$role.tsv"; wc -l "/tmp/$role.tsv"
if [ "$role" = new ]; then cp /tmp/new.tsv $share/journal; tell journal-there; heard 10.99.0.1 compared > /dev/null
else heard 10.99.0.2 journal-there > /dev/null; curl -fsS http://10.99.0.2:8000/journal > /tmp/new.tsv; python3 ../model/fit.py /tmp/old.tsv /tmp/new.tsv; good=$?; tell compared; exit $good; fi
