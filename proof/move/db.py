"""db.py HOST PORT SECONDS CLIENTS: clients of a Postgres that stay connected while its machine moves. Each writes one row after
the other over one connection and notes a row only once Postgres has confirmed it. At the end every confirmed row has to be
there, once, and nothing else but at most the one row that each had under way when it ended. PATIENCE is how long one waits.
With UNTIL they write until a file of that name is there, and SECONDS at the most. WAITS names a file that gets every answer: when it came, and how long it was waited for.
It fails when a row is lost or doubled, or a connection broke.

db.py HOST PORT wait: waits until this Postgres answers a query from here, and says how long it did not."""
import os, socket, struct, sys, threading, time

host, port = sys.argv[1], int(sys.argv[2])
patience = float(os.environ.get('PATIENCE', 60))

class Postgres:
    """As much of Postgres's protocol as it takes."""
    def __init__(self, patience=patience):
        self.s = socket.create_connection((host, port), 10); self.s.settimeout(patience); self.s.setsockopt(socket.IPPROTO_TCP, socket.TCP_NODELAY, 1)
        words = b'user\0postgres\0database\0bench\0\0'; self.s.sendall(struct.pack('!II', 8 + len(words), 196608) + words); self.rows()
    def take(self, n):
        b = b''
        while len(b) < n:
            d = self.s.recv(n - len(b))
            if not d: raise ConnectionError('closed')
            b += d
        return b
    def rows(self):
        found, failed = [], None
        while True:
            kind = self.take(1); body = self.take(struct.unpack('!I', self.take(4))[0] - 4)
            if kind == b'D':
                row, at = [], 2
                for _ in range(struct.unpack('!H', body[:2])[0]): n, = struct.unpack('!i', body[at:at + 4]); at += 4; row.append(body[at:at + n].decode() if n >= 0 else None); at += max(n, 0)
                found.append(row)
            if kind == b'E': failed = body.replace(b'\0', b' ').decode(errors='replace')
            if kind == b'Z':
                if failed: raise RuntimeError(failed)
                return found
    def ask(self, words):
        b = words.encode() + b'\0'; self.s.sendall(b'Q' + struct.pack('!I', len(b) + 4) + b); return self.rows()

if sys.argv[3] == 'wait':
    began, refused, why = time.time(), 0, None
    while time.time() - began < 60:
        try: Postgres(5).ask('select 1'); break
        except (OSError, RuntimeError) as error: refused, why = refused + 1, repr(error); time.sleep(.05)
    else: sys.exit(f'port | never answered from outside in 60 s: {why}')
    if refused: print(f'port | answered from outside only after {time.time() - began:.2f} s and {refused} tries ({why}), though Postgres had said inside that it is ready')
    sys.exit(0)
seconds, clients = float(sys.argv[3]), int(sys.argv[4])
first = Postgres(); first.ask('drop table if exists written'); first.ask('create table written (client int, n int, filler text, primary key (client, n))')
end = time.time() + seconds; until = os.environ.get('UNTIL'); over = lambda: time.time() >= end or (until and os.path.exists(until)); state = [dict(confirmed=0, longest=0.0, why=None, pid=None, now=None) for _ in range(clients)]
waits = []
def write(k):
    mine = state[k]
    try:
        c = Postgres(); mine['pid'] = c.ask('select pg_backend_pid()')[0][0]
        while not over():
            began = time.time(); c.ask(f"insert into written values ({k}, {mine['confirmed'] + 1}, repeat('x', 200))"); mine['confirmed'] += 1; mine['longest'] = max(mine['longest'], time.time() - began); waits.append((time.time(), time.time() - began)); time.sleep(.005)
        mine['now'] = c.ask('select pg_backend_pid()')[0][0]
    except Exception as error: mine['why'] = repr(error)
threads = [threading.Thread(target=write, args=(k,), daemon=True) for k in range(clients)]
[t.start() for t in threads]
while not over(): time.sleep(.1)
end = min(end, time.time()); [t.join(max(0, end + patience + 5 - time.time())) for t in threads]
lost = doubled = more = 0
found = {int(k): (int(n), int(most)) for k, n, most in Postgres(30).ask('select client, count(*), max(n) from written group by client')}
for k, mine in enumerate(state):
    count, most = found.get(k, (0, 0)); lost += max(0, mine['confirmed'] - count); more += max(0, most - mine['confirmed'] - 1); doubled += max(0, count - most)
broke = sum(m['why'] is not None for m in state); same = sum(m['pid'] is not None and m['pid'] == m['now'] for m in state)
print(f"db: {clients} connections, {broke} broke, {same} still the same; {sum(m['confirmed'] for m in state)} writes confirmed, {lost} lost, {doubled + more} that nobody wrote; longest wait {max(m['longest'] for m in state):.2f} s", {m['why'] for m in state if m['why']} or '')
if os.environ.get('WAITS'): open(os.environ['WAITS'], 'w').writelines(f'{at:.4f} {wait:.4f}\n' for at, wait in waits)
sys.stdout.flush(); os._exit(0 if not (lost or doubled or more or broke) and same == clients else 1)
