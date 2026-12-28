"""meet.py ME NAME: three computers behind address translation, the front, the old server and the new one, open the ways to each
other that a front's test needs, five in all. Each is seen from outside by two STUN servers; they tell each other through the
artifacts of the run (NAME is this try's), and then both ends of each way send at once. Writes /tmp/ways.json: for each way the
port here and where the other end is. Ends with 1 when any of them is not found."""
import json, os, socket, struct, subprocess, sys, threading, time
me, name = sys.argv[1], sys.argv[2]
# `test` is for the test itself, all others are for ferry's own lines: from a server to the front, and from the old to the new.
WAYS = {'test-old': ('front', 'old', 41641), 'test-new': ('front', 'new', 41642), 'line-old': ('front', 'old', 41643), 'line-new': ('front', 'new', 41644), 'move': ('new', 'old', 41645)}
mine = {way: port for way, (a, b, port) in WAYS.items() if me in (a, b)}; other = {way: [who for who in WAYS[way][:2] if who != me][0] for way in mine}
def opened(port): s = socket.socket(socket.AF_INET, socket.SOCK_DGRAM); s.bind(('0.0.0.0', port)); s.settimeout(1); return s
at = {way: opened(port) for way, port in mine.items()}
def seen(s, server, tries=6):
    host, port = server.split(':')
    for _ in range(tries):
        t = os.urandom(12); s.sendto(struct.pack('!HHI', 1, 0, 0x2112A442) + t, (socket.gethostbyname(host), int(port)))
        try: d, _ = s.recvfrom(2048)
        except OSError: continue
        i = 20
        while i < len(d):
            k, n = struct.unpack('!HH', d[i:i + 4])
            if k == 0x20: return socket.inet_ntoa(bytes(x ^ y for x, y in zip(d[i + 8:i + 12], b'\x21\x12\xa4\x42'))), struct.unpack('!H', d[i + 6:i + 8])[0] ^ 0x2112
            i += 4 + n + (-n % 4)
os.makedirs('/tmp/meet', exist_ok=True); says = {'key': os.environ['KEY'], 'cpu': os.environ.get('CPU', ''), 'at': {}}
for way, s in at.items():
    one, two = seen(s, 'stun.l.google.com:19302'), seen(s, 'stun.cloudflare.com:3478'); says['at'][way] = one if one == two else None; print(way, 'is seen as', one, two, '' if one == two else '- different to each: nobody can call it', flush=True)
json.dump(says, open(f'/tmp/meet/{me}.json', 'w')); open('/tmp/ready', 'w').write('1')
there, end = {}, time.time() + 900
while time.time() < end and len(there) < 2:
    for s in at.values(): s.sendto(b'\0', ('8.8.8.8', 9)); seen(s, 'stun.l.google.com:19302', 1) # keeps the translation alive
    for who in {'front', 'old', 'new'} - {me} - set(there):
        subprocess.run(['timeout', '30', 'gh', 'run', 'download', os.environ['GITHUB_RUN_ID'], '-n', f'meet-{who}-{name}', '-D', f'/tmp/from-{who}'], capture_output=True)
        try: there[who] = json.load(open(f'/tmp/from-{who}/{who}.json'))
        except (OSError, ValueError): time.sleep(2)
if len(there) < 2: sys.exit('the others never came')
found = {}
def punch(way):
    if not there[other[way]]['at'][way] or not says['at'][way]: print(way, 'NO WAY: one end is seen differently by everybody', flush=True); return
    s, to = at[way], tuple(there[other[way]]['at'][way]); s.settimeout(.2); got, since, end = False, None, time.time() + 90
    while time.time() < end and not (since and time.time() - since > 4):
        s.sendto(b'ferry ' + (b'heard' if got else b'hello'), to)
        try:
            d, a = s.recvfrom(2048)
            if d.startswith(b'ferry'): got, to = True, a; since = since or (time.time() if d.endswith(b'heard') else None)
        except OSError: pass
    if since: found[way] = {'port': mine[way], 'to': list(to)}
    print(way, 'to', to, 'a way both ways' if since else 'NO WAY', flush=True)
all_ = [threading.Thread(target=punch, args=(way,)) for way in at]; [t.start() for t in all_]; [t.join() for t in all_]
json.dump({'ways': found, 'keys': {who: said['key'] for who, said in there.items()}, 'cpus': {who: said['cpu'] for who, said in there.items()}}, open('/tmp/ways.json', 'w')); sys.exit(0 if len(found) == len(at) else 1)
