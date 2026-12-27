"""comers.py run HOST PORTFILE NOTES: clients of a Postgres that come and go. As long as PORTFILE holds a port, about seven are there
at once. Each connects, writes one row after the other for 3 to 45 seconds over its one connection, and goes. NOTES.now always says how
many are connected. It ends when NOTES.enough is there. A client whose connection breaks, or that is not let in, is a failure.
comers.py check HOST PORT NOTES...: every row that was confirmed to any of them has to be there, once, and no more than the one each had under way."""
import json, os, random, sys, threading, time, uuid
import psycopg2

def connect(host, port): 
    c = psycopg2.connect(host=host, port=port, user='postgres', dbname='bench', connect_timeout=20, tcp_user_timeout=60000); c.autocommit = True; return c
if sys.argv[1] == 'check':
    c = connect(sys.argv[2], int(sys.argv[3])).cursor(); c.execute('select who, count(*), max(n) from came group by who'); there = {str(w): (k, m) for w, k, m in c.fetchall()}
    said = [json.loads(line) for name in sys.argv[4:] for line in open(name)]; lost = more = 0
    for one in said:
        k, m = there.get(one['who'], (0, 0)); lost += max(0, one['rows'] - k); more += (k != m) or k > one['rows'] + 1
    broke = [one['why'] for one in said if one['why']]; longest = max((one['longest'] for one in said), default=0)
    print(f"{len(said)} clients came and went, {len(broke)} broke; {sum(o['rows'] for o in said)} rows confirmed, {lost} lost, {more} wrong; longest wait {longest:.2f} s", *sorted(set(broke))[:5], sep=' | ' if broke else '')
    sys.exit(bool(lost or more or broke or not said))
_, _, host, portfile, notes = sys.argv
lock, now, out = threading.Lock(), [0], open(notes, 'a', buffering=1)
def said(by):
    with lock: now[0] += by; open(notes + '.t', 'w').write(str(now[0])); os.replace(notes + '.t', notes + '.now')
def client(port):
    who, rows, longest, why = str(uuid.uuid4()), 0, 0.0, None
    try:
        began = time.time(); c = connect(host, port); longest = time.time() - began; q = c.cursor(); end = time.time() + random.uniform(3, 45)
        while time.time() < end:
            began = time.time(); q.execute("insert into came values (%s, %s, repeat('x', 100))", (who, rows + 1)); rows += 1; longest = max(longest, time.time() - began); time.sleep(random.uniform(.005, .05))
        c.close()
    except Exception as error: why = f'{type(error).__name__} {str(error).strip()[:80]} at {time.strftime("%T")}'
    with lock: out.write(json.dumps(dict(who=who, rows=rows, longest=round(longest, 3), why=why)) + '\n')
    said(-1)
said(0)
while not os.path.exists(notes + '.enough'):
    try: port = int(open(portfile).read())
    except (OSError, ValueError): port = None
    if port and now[0] < 7: said(1); threading.Thread(target=client, args=(port,), daemon=True).start(); time.sleep(random.uniform(.05, 2))
    else: time.sleep(.1)
while now[0]: time.sleep(.2)
