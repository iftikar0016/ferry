"""rows.py write HOST PORT FILE CLIENTS ROUND: clients of a Postgres that write one row after the other, each safe on the disk before
it is confirmed, and note every confirmed one in FILE. They end when the server is gone, or when FILE.enough is there.
rows.py check HOST PORT FILE [LEFT [HOME]]: which of the rows that were noted there are not in the database. LEFT and HOME are when the
machine went into the tab and came home. Ends with 1 when a row is lost that a visit answers for, with 2 when only others are."""
import os, sys, threading, time
import psycopg2

what, host, port, path = sys.argv[1:5]
def connect(patience=5):
    c = psycopg2.connect(host=host, port=port, user='postgres', dbname='bench', connect_timeout=patience, keepalives_idle=20, keepalives_interval=10, keepalives_count=4, tcp_user_timeout=60000, options='-c synchronous_commit=on')
    c.autocommit = True
    return c
if what == 'check':
    # Rows of earlier rounds that were found lost then are not counted again.
    left, home = (float(x or 0) for x in (sys.argv[5:] + ['', ''])[:2]); seen = path + '.lost'
    known = {tuple(map(int, line.split())) for line in open(seen)} if os.path.exists(seen) else set()
    noted = {tuple(map(int, line.split()[:3])): float(line.split()[3]) for line in open(path)}
    c = connect().cursor(); c.execute('select round, client, n from kept'); there = set(c.fetchall())
    lost = {row: at for row, at in noted.items() if row not in there and row not in known}; open(seen, 'a').writelines('%d %d %d\n' % row for row in lost)
    last = max((r for r, _, _ in noted), default=0); tab = [row for row, at in noted.items() if row[0] == last and left and at > left and not (home and at > home)]
    # Once a row was confirmed from the tab, it and all before it are safe. What virtax had alone, before or after, is its own.
    safe = {row for row, at in lost.items() if tab and not (home and at > home)}
    print(f"{sum(r == last for r, _, _ in noted)} rows confirmed, {len(tab)} of them from the tab; lost of what the visit answers for: {len(safe)}{' ' + str(sorted(safe)[:3]) if safe else ''}, of what virtax had alone: {len(lost) - len(safe)}; {len(there - set(noted))} more are there")
    sys.exit(1 if safe else 2 if lost else 0)
clients, number = int(sys.argv[5]), int(sys.argv[6])
connect().cursor().execute('create table if not exists kept (round int, client int, n int, filler text, primary key (round, client, n))')
out, lock = open(path, 'a', buffering=1), threading.Lock()
def write(k):
    try:
        c, n = connect(), 0
        with c.cursor() as q:
            while not os.path.exists(path + '.enough'):
                n += 1; q.execute("insert into kept values (%s, %s, %s, repeat('x', 200))", (number, k, n))
                with lock: out.write(f'{number} {k} {n} {time.time():.3f}\n')
                time.sleep(.005)
    except psycopg2.Error as error: print(f'client {k} ends: {str(error).strip()[:80]}', flush=True)
threads = [threading.Thread(target=write, args=(k,), daemon=True) for k in range(clients)]
[t.start() for t in threads]; [t.join() for t in threads]
