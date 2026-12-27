"""rows.py write HOST PORT FILE CLIENTS ROUND: clients of a Postgres that write one row after the other, each safe on the disk before
it is confirmed, and note every confirmed one in FILE. They end when the server is gone, or when FILE.enough is there.
rows.py check HOST PORT FILE: every row that was ever noted there has to be in the database. Says how many, and how many are not."""
import os, sys, threading, time
import psycopg2

what, host, port, path = sys.argv[1:5]
def connect(patience=5):
    c = psycopg2.connect(host=host, port=port, user='postgres', dbname='bench', connect_timeout=patience, keepalives_idle=2, keepalives_interval=1, keepalives_count=4, tcp_user_timeout=5000, options='-c synchronous_commit=on')
    c.autocommit = True
    return c
if what == 'check':
    noted = [tuple(map(int, line.split()[:3])) for line in open(path)]
    c = connect().cursor(); c.execute('select round, client, n from kept'); there = set(c.fetchall())
    lost = [row for row in noted if row not in there]
    more = len(there) - len(set(noted) & there); last = max((r for r, _, _ in noted), default=0)
    print(f"{len(noted)} rows were confirmed, {sum(r == last for r, _, _ in noted)} of them in this round; {len(lost)} are lost{': ' + str(lost[:3]) if lost else ''}; {more} more are there")
    sys.exit(bool(lost))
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
