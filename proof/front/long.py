"""long.py HOST PORT SECONDS: one question to a Postgres that is answered only after so many seconds, in which nothing is said on the
connection. So it is the machine that speaks first, after it has moved and its old server is off."""
import os, sys, time
seconds = float(sys.argv[3]); sys.argv = sys.argv[:3] + ['none']; os.environ['PATIENCE'] = str(seconds + 30)
code = open(os.path.join(os.path.dirname(os.path.abspath(__file__)), '../move/db.py')).read().split("if sys.argv[3] == 'wait'")[0]; exec(code)
try: c, t = Postgres(), time.time(); said = c.ask(f"select 'answered' from pg_sleep({seconds})")[0][0]; print(f'long: {said} after {time.time() - t:.1f} s of silence')
except Exception as error: sys.exit(f'long: broken, {error!r}')
