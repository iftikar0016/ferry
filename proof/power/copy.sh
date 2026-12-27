# copy.sh MACHINE NAME: virtax captures the machine, and a copy of it starts beside it from there, runs for a moment and is removed.
. ~/virtax/env; . ~/ids; set -e
point=$(vx --json machine capture "$1" --name "$2"); id=$(jq -r .id <<< "$point"); of=$(vx --json disk list | jq -r --arg m "$1" --arg p "$id" 'empty'); of=$(jq -r '[.. | objects | select(has("disk")) | .disk][0]' <<< "$point")
for _ in $(seq 100); do copy=$(vx --json disk copy "$of" --name "$2" 2> /tmp/copy.says | jq -r .id) && [ -n "$copy" ] && break; sleep .2; done; [ -n "$copy" ] || { echo "no disk: $(tail -2 /tmp/copy.says | tr '\n' ' ') $point" | cut -c1-600; exit; }
vx disk wait "$copy" > /dev/null 2>&1; new=$(vx --json machine create "$copy" --point "$id" --name "$2" --net eth0=$net 2> /tmp/copy.says | jq -r .id); [ -n "$new" ] || { echo "no copy: $(tail -3 /tmp/copy.says | tr '\n' ' ') $point" | cut -c1-600; exit; }
vx machine wait "$new" running > /dev/null 2>&1 && echo ran; sleep 3; vx machine stop "$new" --force --wait > /dev/null 2>&1; vx machine remove "$new" --disks all > /dev/null 2>&1
