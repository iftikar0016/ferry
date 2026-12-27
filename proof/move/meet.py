"""meet.py ME OTHER PORT: two computers behind address translation open a direct path to each other, and say what it is.
Each asks two STUN servers how it is seen, tells the other through the artifacts of the run, and both send at once."""
import json, os, socket, struct, subprocess, sys, time
me, other, port = sys.argv[1], sys.argv[2], int(sys.argv[3]); s = socket.socket(socket.AF_INET, socket.SOCK_DGRAM); s.bind(('0.0.0.0', port)); s.settimeout(1)
def seen(server):
    host, p = server.split(':'); t = os.urandom(12)
    for _ in range(6):
        s.sendto(struct.pack('!HHI', 1, 0, 0x2112A442) + t, (socket.gethostbyname(host), int(p)))
        try: d, _a = s.recvfrom(2048)
        except OSError: continue
        i = 20
        while i < len(d):
            k, n = struct.unpack('!HH', d[i:i + 4])
            if k == 0x20: q = struct.unpack('!H', d[i + 6:i + 8])[0] ^ 0x2112; a = bytes(x ^ y for x, y in zip(d[i + 8:i + 12], b'\x21\x12\xa4\x42')); return socket.inet_ntoa(a), q
            i += 4 + n + (-n % 4)
    return None
one, two = seen('stun.l.google.com:19302'), seen('stun.cloudflare.com:3478'); print(me, 'is seen as', one, two, 'from port', port, '- the same for both' if one == two else '- different: a path is unlikely', flush=True)
json.dump({'at': one, 'more': json.loads(os.environ.get('MORE', '{}'))}, open(f'/tmp/{me}.json', 'w'))
run = os.environ['GITHUB_RUN_ID']; open(os.environ.get('READY', '/tmp/ready'), 'w').write('1')
end = time.time() + 900; there = None
while time.time() < end and not there:
    s.sendto(b'\0', ('8.8.8.8', 9)) # keeps the translation alive
    seen('stun.l.google.com:19302')
    # A call that hangs is asked again: it must not cost the whole test.
    r = subprocess.run(['timeout', '30', 'gh', 'run', 'download', run, '-n', f'meet-{other}', '-D', f'/tmp/meet-{other}'], capture_output=True, text=True)
    if os.path.exists(f'/tmp/meet-{other}/{other}.json') and r.returncode == 0: there = json.load(open(f'/tmp/meet-{other}/{other}.json'))
    else: time.sleep(4)
if not there: sys.exit('the other never came')
to = tuple(there['at']); print('the other is seen as', to, flush=True); got = False; s.settimeout(.2); end = time.time() + 90; since = None
while time.time() < end:
    s.sendto(b'ferry ' + (b'heard' if got else b'hello'), to)
    try:
        d, a = s.recvfrom(2048)
        if d.startswith(b'ferry'):
            if not got: print('heard the other from', a, flush=True)
            got = True; to = a
            if d.endswith(b'heard'): since = since or time.time()
    except OSError: pass
    if since and time.time() - since > 3: break
print('a path both ways' if since else 'no path', flush=True); json.dump({'to': to, 'port': port, 'more': there['more']}, open(os.environ.get('FOUND', '/tmp/path.json'), 'w')); sys.exit(0 if since else 1)
