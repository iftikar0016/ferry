#!/usr/bin/env python3
"""seek.py PLAN: GitHub gives each job whatever computer is free, and many of these tests ask for a certain one. So many jobs look at
what they got, and each takes the first test of the plan that wants such a computer and has not found enough yet. It writes which one
into $GITHUB_OUTPUT (`name`, `run`), or nothing. What is taken is said to the others by an artifact, `took-NAME-JOB`."""
import json, os, random, re, subprocess, sys, time

out = lambda c: subprocess.run(c, shell=True, capture_output=True, text=True).stdout.strip()
model = out("grep -m1 'model name' /proc/cpuinfo | cut -d: -f2"); under = out('systemd-detect-virt')
print(f'{model}, under it: {under}, kernel {os.uname().release}')
time.sleep(random.random() * 12)
took = [a['name'] for a in json.loads(out(f"gh api 'repos/{os.environ['GH_REPO']}/actions/runs/{os.environ['GITHUB_RUN_ID']}/artifacts?per_page=100'") or '{"artifacts": []}')['artifacts']]
for test in json.load(open(sys.argv[1]))['tests']:
    n = sum(bool(re.fullmatch(f"took-{test['name']}-[0-9]+", t)) for t in took)
    if re.search(test['on'], f'{model} {under}', re.I) and n < test['times']:
        print(f"takes {test['name']}, {n} of {test['times']} are taken"); open('/tmp/took', 'w').write(model)
        with open(os.environ['GITHUB_OUTPUT'], 'a') as f: print(f"name={test['name']}\nrun={test['run']}", file=f)
        sys.exit()
print('NOT NEEDED: no test wants this computer, or there are enough of them')
