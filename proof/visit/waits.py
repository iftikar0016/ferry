"""waits.py VISIT.json WAITS: how long the clients of proof/move/db.py waited for each answer, by where the machine was: at home, on
its way into the tab, in it, and on its way home. A way begins when the machine is held still, and half a second after it runs
again it is over. Answers `middle/worst` in milliseconds, and how many there were."""
import json, sys

times = dict(json.load(open(sys.argv[1]))['measured']['times'])
rows = [tuple(map(float, line.split())) for line in open(sys.argv[2])]
held, runs, called, home = times['held'], times['runs'], times['called'], times['home']
parts = {'at home': [], 'way in': [], 'in the tab': [], 'way home': []}
for end, wait in rows:
    began = end - wait
    # An answer that was waited for while the machine went belongs to that way, whenever it was asked for.
    if end >= held and began <= runs + .5: parts['way in'].append(wait)
    elif end >= called and began <= home + .5: parts['way home'].append(wait)
    elif held < began < called: parts['in the tab'].append(wait)
    else: parts['at home'].append(wait)
say = lambda w: f"{sorted(w)[len(w) // 2] * 1000:.0f}/{max(w) * 1000:.0f} ms of {len(w)}" if w else 'none'
print(', '.join(f'{name} {say(w)}' for name, w in parts.items()))
