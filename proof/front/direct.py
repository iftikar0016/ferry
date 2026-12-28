"""direct.py HOST PORT FILE: two connections that need a machine's old server and not the front, as seen from the old server's own
world. One comes to the machine at its old address, says one thing and is silent from then on. The other one the machine opened
itself (talk.py serve). They end when FILE.end is there. FILE says how each of them went."""
import hashlib, os, socket, sys, threading, time
host, port, notes = sys.argv[1], int(sys.argv[2]), sys.argv[3]; state = {'came': 'none', 'opened': 'none'}; ends = lambda: os.path.exists(notes + '.end')
def said(): open(notes + '.t', 'w').write(' '.join(f'{k}={v}' for k, v in state.items())); os.replace(notes + '.t', notes)
def came():
    s = socket.create_connection((host, port), 5); s.sendall((4).to_bytes(4, 'big') + b'here'); assert len(s.recv(64)) == 36; state['came'] = 'open'; said()
    while not ends(): time.sleep(.1)
    s.sendall((4).to_bytes(4, 'big') + b'more'); state['came'] = 'whole' if len(s.recv(64)) == 36 else 'broken'; s.close(); said()
def opened():
    l = socket.socket(); l.setsockopt(socket.SOL_SOCKET, socket.SO_REUSEADDR, 1); l.bind(('0.0.0.0', 9000)); l.listen(4); c, _ = l.accept(); l.close(); h, n = hashlib.sha256(), 0; c.settimeout(20); state['opened'] = 'open'; said()
    try:
        while not ends():
            d = b''
            while len(d) < 40: d += c.recv(40 - len(d)) or (_ for _ in ()).throw(ConnectionError('closed'))
            assert int(d) == n; h.update(d); c.sendall(h.digest()); n += 1
        state['opened'] = f'whole:{n}'
    except Exception as error: state['opened'] = f'broken:{error!r}'.replace(' ', '_')
    c.close(); said()
all_ = [threading.Thread(target=one) for one in (came, opened)]; [t.start() for t in all_]; [t.join() for t in all_]
