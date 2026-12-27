"""clients.py PROGRAM HOST PORT UNTIL: clients of an unchanged nginx, redis or openssh that are at work while its machine moves.
Every connection is opened before and used until the file UNTIL is there. Whatever breaks, is missing, doubled or not in its order
is said, and this ends with 1.

nginx: 4 connections that ask for a page again and again, 2 slow downloads of 64 MiB whose hash has to be right, and a new
       connection five times a second.
redis: 4 connections that count (every INCR has to answer the next number), 2 subscribers of a client that publishes numbers, one
       that waits in BLPOP for what another pushes, and a new connection five times a second.
openssh: 2 sessions in which a program counts aloud, 2 that send back what they are told, and an upload with scp whose hash has to
       be right. KEY names the file with the key."""
import hashlib, os, socket, subprocess, sys, threading, time

program, host, port, until = sys.argv[1], sys.argv[2], int(sys.argv[3]), sys.argv[4]
patience = float(os.environ.get('PATIENCE', 60))
over, lock = lambda: os.path.exists(until), threading.Lock()
wrong, notes, waits = [], {}, {}

def one(name, what, *more):
    def runs():
        try: notes[name] = what(name, *more)
        except Exception as error: wrong.append(f'{name}: {type(error).__name__} {error}'[:200])
    thread = threading.Thread(target=runs, daemon=True); thread.start(); return thread
def waited(name, began): waits[name] = max(waits.get(name, 0), time.time() - began)
def opened():
    s = socket.create_connection((host, port), patience); s.settimeout(patience); s.setsockopt(socket.IPPROTO_TCP, socket.TCP_NODELAY, 1); return s, s.makefile('rb')
def new_ones(name, asks):
    count = 0
    while not over(): began = time.time(); asks(); waited(name, began); count += 1; time.sleep(.2)
    return f'{count} opened'

# --- nginx
def answer(file):
    status = file.readline(); assert status.startswith(b'HTTP/1.1 200'), status or 'the connection was closed'
    size = 0
    while (line := file.readline().strip()): size = int(line.split(b':')[1]) if line.lower().startswith(b'content-length') else size
    return size
def pages(name):
    s, f = opened(); s.sendall(b'GET /index.html HTTP/1.1\r\nHost: x\r\n\r\n'); first = f.read(answer(f)); count = 1; assert b'Welcome to nginx' in first
    while not over():
        # nginx itself ends a connection after 1000 questions (keepalive_requests). This one is over then, and another begins.
        if count % 900 == 0: s.close(); s, f = opened()
        began = time.time(); s.sendall(b'GET /index.html HTTP/1.1\r\nHost: x\r\n\r\n'); assert f.read(answer(f)) == first, 'another page came'
        waited(name, began); count += 1; time.sleep(.02)
    return f'{count} pages'
def download(name, wanted):
    s, f = opened(); s.sendall(b'GET /large HTTP/1.1\r\nHost: x\r\n\r\n'); left, sha, began = answer(f), hashlib.sha256(), time.time(); size = left; slow = float(os.environ.get('SLOW', 1.2)) * 2**20
    while left:
        t = time.time(); some = f.read(min(left, 65536)); waited(name, t); assert some, 'it was cut off'
        sha.update(some); left -= len(some)
        # Once all is over the rest may come fast.
        if not over(): time.sleep(max(0, (size - left) / slow - (time.time() - began)))
    assert sha.hexdigest() == wanted, 'the hash is wrong'; return f'{size >> 20} MiB whole'

# --- redis
def asks(s, f, *words):
    s.sendall(b'*%d\r\n' % len(words) + b''.join(b'$%d\r\n%s\r\n' % (len(w), w) for w in (str(word).encode() for word in words))); return reply(f)
def reply(f):
    line = f.readline(); assert line, 'the connection was closed'; kind, rest = line[:1], line[1:-2]
    assert kind != b'-', rest
    if kind == b':': return int(rest)
    if kind == b'$': n = int(rest); return None if n < 0 else f.read(n + 2)[:-2]
    if kind == b'*': return [reply(f) for _ in range(int(rest))] if int(rest) >= 0 else None
    return rest
def counts(name):
    s, f = opened(); n = 0
    while not over():
        began = time.time(); n += 1; got = asks(s, f, 'INCR', name); waited(name, began); assert got == n, f'{got} came for {n}'; time.sleep(.01)
    return f'{n} in order'
def publishes(name):
    s, f = opened(); n = 0
    while not over(): n += 1; assert asks(s, f, 'PUBLISH', 'news', n) == 2, 'a subscriber is gone'; asks(s, f, 'RPUSH', 'jobs', n); time.sleep(.02)
    asks(s, f, 'PUBLISH', 'news', 'end'); asks(s, f, 'RPUSH', 'jobs', 'end'); return f'{n} told'
def hears(name, first):
    s, f = opened(); asks(s, f, 'SUBSCRIBE', 'news') if first else asks(s, f, 'PING'); n, began = 0, time.time(); ready.release()
    while True:
        got = reply(f)[2] if first else asks(s, f, 'BLPOP', 'jobs', 0)[1]; waited(name, began); began = time.time()
        if got == b'end': return f'{n} heard'
        n += 1; assert int(got) == n, f'{got} came for {n}'

# --- openssh
ssh = ['-i', os.environ.get('KEY', ''), '-o', 'StrictHostKeyChecking=no', '-o', 'UserKnownHostsFile=/dev/null', '-o', 'LogLevel=ERROR', '-o', 'BatchMode=yes']
def session(command, **more): return subprocess.Popen(['ssh', *ssh, '-p', str(port), f'root@{host}', command], stdin=subprocess.PIPE, stdout=subprocess.PIPE, stderr=subprocess.PIPE, **more)
def aloud(name):
    p, n, began = session("i=0; while :; do echo $i; i=$((i+1)); sleep .03; done"), 0, time.time()
    while not over():
        line = p.stdout.readline(); assert line, 'the session ended: ' + p.stderr.read().decode()[:100]
        waited(name, began); began = time.time(); assert int(line) == n, f'{line} came for {n}'; n += 1
    p.kill(); return f'{n} lines in order'
def echoes(name):
    p, n = session('cat'), 0
    while not over():
        n += 1; began = time.time(); p.stdin.write(b'%d\n' % n); p.stdin.flush(); line = p.stdout.readline(); waited(name, began)
        assert line == b'%d\n' % n, f'{line} came for {n}' if line else 'the session ended'; time.sleep(.02)
    p.stdin.close(); assert p.wait(patience) == 0; return f'{n} sent back'
def upload(name):
    path = until + '.up'; data = os.urandom(48 << 20); open(path, 'wb').write(data); wanted = hashlib.sha256(data).hexdigest()
    p = subprocess.run(['scp', *ssh, '-l', str(int(float(os.environ.get('SLOW', 1.2)) * 8192)), '-P', str(port), path, f'root@{host}:/tmp/up'], capture_output=True); assert p.returncode == 0, p.stderr.decode()[:150]
    got = session('sha256sum < /tmp/up').communicate(timeout=patience)[0].split()[0].decode(); assert got == wanted, 'the hash is wrong'; return '48 MiB whole'

ready = threading.Semaphore(0)
if program == 'nginx':
    s, f = opened(); s.sendall(b'GET /large.sha HTTP/1.1\r\nHost: x\r\n\r\n'); wanted = f.read(answer(f)).split()[0].decode()
    def fresh(): s, f = opened(); s.sendall(b'GET /index.html HTTP/1.1\r\nHost: x\r\nConnection: close\r\n\r\n'); assert b'Welcome' in f.read(answer(f)); s.close()
    all_ = [one(f'page{k}', pages) for k in range(4)] + [one(f'download{k}', download, wanted) for k in range(2)] + [one('new', new_ones, fresh)]
elif program == 'redis':
    s, f = opened(); asks(s, f, 'FLUSHALL')
    def fresh(): s, f = opened(); assert asks(s, f, 'PING') == b'PONG'; s.close()
    all_ = [one(f'count{k}', counts) for k in range(4)] + [one(f'news{k}', hears, True) for k in range(2)] + [one('waits', hears, False)]
    [ready.acquire(timeout=20) for _ in range(3)]; time.sleep(.5); all_ += [one('tells', publishes), one('new', new_ones, fresh)]
else:
    all_ = [one(f'aloud{k}', aloud) for k in range(2)] + [one(f'echo{k}', echoes) for k in range(2)] + [one('upload', upload)]
while not over() and not wrong: time.sleep(.2)
for thread in all_: thread.join(patience + 60)
lasting = len(all_) - (program != 'openssh'); stuck = lasting + (program != 'openssh') - len(notes) - len(wrong)
print(f"{program}: {lasting} lasting clients, {len(wrong)} broke, {stuck} never ended; longest wait {max(waits.values(), default=0):.2f} s ({max(waits, key=waits.get, default='')}) | " + ', '.join(f'{k} {v}' for k, v in sorted(notes.items())), *wrong, sep=' | ' if wrong else '')
sys.stdout.flush(); os._exit(1 if wrong or stuck else 0)
