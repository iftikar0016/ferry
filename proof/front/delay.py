"""delay.py HOST PORT [TIMES]: how long one short question to a Postgres takes over a connection that is open, in milliseconds."""
import os, sys, time
sys.argv = sys.argv[:3] + ['none'] + sys.argv[3:]; times = int(sys.argv[4]) if len(sys.argv) > 4 else 400
code = open(os.path.join(os.path.dirname(os.path.abspath(__file__)), '../move/db.py')).read().split("if sys.argv[3] == 'wait'")[0]; exec(code)
c, took = Postgres(), []
for _ in range(times): t = time.perf_counter(); c.ask('select 1'); took.append((time.perf_counter() - t) * 1000)
took.sort(); print(f'{took[len(took) // 2]:.2f} ms the middle one, {took[int(len(took) * .95)]:.2f} ms the slowest twentieth')
