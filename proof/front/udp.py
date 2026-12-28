"""udp.py serve | ask HOST PORT SECONDS: questions and answers over UDP, 50 a second from one port. Says how many got no answer
and the longest time without one."""
import socket, sys, time
s = socket.socket(socket.AF_INET, socket.SOCK_DGRAM)
if sys.argv[1] == 'serve':
    s.bind(('0.0.0.0', 7002))
    while True: d, a = s.recvfrom(2048); s.sendto(d[::-1], a)
to, end, s_ = (sys.argv[2], int(sys.argv[3])), time.time() + float(sys.argv[4]), s; s.setblocking(False); asked, got, last, longest, n = 0, set(), None, 0, 0
while time.time() < end:
    s.sendto(str(n).zfill(200).encode(), to); n += 1; until = time.time() + .02
    while time.time() < until:
        try: d = s.recv(2048); got.add(int(d[::-1])); t = time.time(); longest = max(longest, t - last) if last else 0; last = t
        except (BlockingIOError, ConnectionError): time.sleep(.001)
print(f'udp      {n} asked, {n - len(got)} not answered, longest time without one {longest:.2f} s, the last answer {time.time() - last if last else -1:.2f} s ago')
