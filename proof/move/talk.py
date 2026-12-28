# server: talk.py serve [WHERE IT CALLS] | client: talk.py ask HOST SECONDS [PORT PORT]   (every answer is hashed over all before it, so a lost, doubled or swapped byte shows)
import sys,socket,threading,time,hashlib,json,struct,os
def rx(s,n):
    b=b''
    while len(b)<n:
        d=s.recv(n-len(b))
        if not d: raise ConnectionError('closed')
        b+=d
    return b
if sys.argv[1]=='serve':
    def chat(c):
        h=hashlib.sha256()
        try:
            while True:
                n,=struct.unpack('!I',rx(c,4)); d=rx(c,n); h.update(d); c.sendall(struct.pack('!I',n)+h.digest())
        except Exception: pass
    def bulk(c):
        i=0
        try:
            while True:
                c.sendall(struct.pack('!Q',i)*8192); i+=1; time.sleep(float(os.environ.get('PACE','.004')))
        except Exception: pass
    def out():   # a connection the machine opened itself
        while True:   # until somebody listens there
            try: s=socket.create_connection((sys.argv[2] if len(sys.argv)>2 else '10.9.0.2',9000),5); s.settimeout(None); break
            except OSError: time.sleep(.5)
        h=hashlib.sha256(); i=0
        while True:
            d=str(i).encode().zfill(40); s.sendall(d); h.update(d); 
            if rx(s,32)!=h.digest(): raise SystemExit('wrong')
            i+=1; open('/tmp/out','w').write(str(i)); time.sleep(.02)
    for port,f in ((7000,chat),(7001,bulk)):
        l=socket.socket(); l.setsockopt(socket.SOL_SOCKET,socket.SO_REUSEADDR,1); l.bind(('0.0.0.0',port)); l.listen(64)
        def loop(l=l,f=f):
            while True: threading.Thread(target=f,args=(l.accept()[0],),daemon=True).start()
        threading.Thread(target=loop,daemon=True).start()
    time.sleep(1.2); threading.Thread(target=out,daemon=True).start()
    while True: time.sleep(1)
host,secs=sys.argv[2],float(sys.argv[3]); P=[int(p) for p in sys.argv[4:6]] or [7000,7001]; PATIENCE=float(os.environ.get('PATIENCE',12)); end=time.time()+secs; res=[]
def take(l):
    c=l.accept()[0]; h=hashlib.sha256(); r={'kind':'outward','n':0,'gap':0,'why':None}; res.append(r); t=time.time()
    try:
        while time.time()<end:
            c.settimeout(PATIENCE); d=rx(c,40); assert int(d)==r['n'],'wrong'; h.update(d); c.sendall(h.digest()); r['n']+=1; r['gap']=max(r['gap'],time.time()-t); t=time.time()
    except Exception as e: r['why']=repr(e)
l=socket.socket(); l.setsockopt(socket.SOL_SOCKET,socket.SO_REUSEADDR,1); l.bind(('0.0.0.0',9000)); l.listen(4); T=[threading.Thread(target=take,args=(l,),daemon=True)]
def chat(k):
    r={'kind':'chat','n':0,'gap':0,'why':None}; res.append(r)
    try:
        s=socket.create_connection((host,P[0]),5); s.settimeout(PATIENCE); h=hashlib.sha256()
        while time.time()<end:
            d=os.urandom(50+k*37); t=time.time(); s.sendall(struct.pack('!I',len(d))+d); h.update(d); a=rx(s,36); assert a[4:]==h.digest(),'wrong'; r['n']+=1; r['gap']=max(r['gap'],time.time()-t); time.sleep(.02)
    except Exception as e: r['why']=repr(e)
def bulk(k):
    r={'kind':'bulk','n':0,'gap':0,'why':None}; res.append(r)
    try:
        s=socket.create_connection((host,P[1]),5); s.settimeout(PATIENCE); t=time.time()
        while time.time()<end:
            d=rx(s,65536); assert d==struct.pack('!Q',r['n'])*8192,'wrong'; r['n']+=1; r['gap']=max(r['gap'],time.time()-t); t=time.time()
    except Exception as e: r['why']=repr(e)
time.sleep(.2)
T+=[threading.Thread(target=chat,args=(k,),daemon=True) for k in range(20)]+[threading.Thread(target=bulk,args=(k,),daemon=True) for k in range(3)]
[t.start() for t in T]; [t.join(max(0,end+PATIENCE+2-time.time())) for t in T]
late=None
try: s=socket.create_connection((host,P[0]),3); late='ok'
except Exception as e: late=repr(e)
for kind in ('chat','bulk','outward'):
    q=[r for r in res if r['kind']==kind]; print(f"{kind:8} {len(q):2} open, {sum(r['why'] is not None for r in q)} broke, {sum(r['n'] for r in q)} answers, longest wait {max([r['gap'] for r in q] or [0]):.2f} s", {r['why'] for r in q if r['why']} or '')
print('a new connection to the old address:',late); print('patience',PATIENCE)
sys.stdout.flush(); os._exit(0)
