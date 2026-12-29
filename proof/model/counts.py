"""A machine's program for these tests. It counts who asks, has each number safe on its disk, and only then says it, with the
name of this start of the machine. And who asks it: counts.py ask ADDRESS PORT writes down when it heard which number."""
import os, socket, sys, time

if sys.argv[1:2] == ["ask"]:
    while True:
        try:
            with socket.create_connection((sys.argv[2], int(sys.argv[3])), 0.5) as line:
                line.settimeout(1.5)
                said = line.makefile().readline().split()
            if len(said) == 2:
                print(f"{time.time():.2f}", *said, flush=True)
        except OSError:
            pass
        time.sleep(0.05)
file = os.open("/count", os.O_RDWR | os.O_CREAT)
count, start = int(os.read(file, 20) or 0), open("/proc/sys/kernel/random/boot_id").read()[:8]
door = socket.create_server(("", 7000))
while True:
    line, _ = door.accept()
    count += 1
    os.pwrite(file, b"%-20d" % count, 0)
    os.fsync(file)
    try:
        line.sendall(b"%d %s\n" % (count, start.encode()))
    except OSError:
        pass
    line.close()
