#!/usr/bin/env python3
"""counted.py PLAN FOLDER: what the jobs of one run of power.yml have really tested. FOLDER has a folder `out-JOB` for each, with
what it said and how it ended. Ends with 1 when anything went wrong, when a job has no result, or when less was tested than
`least` in the plan asks for: a cut during a visit counts only when the machine was really away or had been."""
import collections, json, os, re, sys

plan, folder = json.load(open(sys.argv[1])), sys.argv[2]
wrong, idle, count, cuts = [], [], collections.Counter(), collections.Counter()
for job in plan['all']:
    name, at = job['name'], os.path.join(folder, 'out-' + job['name'])
    try: said, code = open(at + '/said').read(), int(open(at + '/code').read())
    except (OSError, ValueError): wrong.append(f'{name}: it has no result'); continue
    if code and re.search('^NOT TESTED', said, re.M): idle.append(name); continue
    if code: wrong.append(f'{name}: it ended with {code}')
    before = sum(count.values())
    for line in said.splitlines():
        part = [x.strip() for x in line.split('|')]
        if name.startswith('broken'):
            if part[0] == 'BROKEN' and part[-1] == 'noticed': count['broken rule noticed'] += 1
        elif part[0] == 'OK' and len(part) > 5 and part[2] in ('away', 'left', 'home', 'came', 'alone'):
            count['cut, alone' if part[2] == 'alone' else 'cut, visit'] += 1; cuts[part[2]] += 1
        elif part[0] == 'OK' and len(part) > 3: count['new machine, ' + part[2]] += 1
        elif part[0] == 'OK' and part[-1].startswith('it refuses'): count['visit refused'] += 1
        elif len(part) > 5 and part[1] in ('plain', 'copied', 'ferry'): count['whose, ' + part[1]] += 1
    if sum(count.values()) == before and not code: wrong.append(f'{name}: it ended well and tested nothing')
for kind, least in plan.get('least', {}).items():
    if count[kind] < least: wrong.append(f'{kind}: {count[kind]} tested, and at least {least} are asked for')
for kind, n in sorted(count.items()): print(f'- {kind}: {n}' + (' (' + ', '.join(f'{k} {v}' for k, v in cuts.items() if k != 'alone') + ')' if kind == 'cut, visit' else ''))
print(f'- {len(idle)} of {len(plan["all"])} jobs tested nothing, for want of a processor of Intel\'s: {", ".join(idle) or "none"}')
for x in wrong: print('- WRONG:', x)
sys.exit(1 if wrong else 0)
