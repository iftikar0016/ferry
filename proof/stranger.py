#!/usr/bin/env python3
"""Follows the public README word for word, as someone would who has never seen Ferry: takes the commands out of it, puts
in what the reader has to put in (the key, the link), and runs them in one shell, on a terminal, one after another.

    stranger.py README-ADDRESS        on a worker with a machine called shop, with VIRTAX_API and VIRTAX_API_KEY set
"""
import json, os, pty, re, select, subprocess, sys, time, urllib.request

readme = open(sys.argv[1]).read() if os.path.exists(sys.argv[1]) else urllib.request.urlopen(sys.argv[1]).read().decode()
part = readme[readme.index("## Try it on your own cluster"):]
part = part[: part.index("\n## ", 5)]
commands = [block.strip() for block in re.findall(r"```\n(.*?)```", part, re.S)]
print(f"{len(commands)} commands in the README", flush=True)

pid, fd = pty.fork()
if pid == 0:
    os.environ.update(PS1="", TERM="dumb")
    keys = {name: os.environ.pop(name) for name in ("VIRTAX_API", "VIRTAX_API_KEY")}
    os.execvp("bash", ["bash", "--norc", "--noprofile"])

def run(command, answer=None, most=240, stays=False):
    """Types a command as a person does and gives what it wrote and how it ended."""
    os.write(fd, (command + ("" if stays else "; echo \"[ended $?]\"") + "\n").encode())
    said, end, answered = "", time.time() + most, False
    while time.time() < end:
        if select.select([fd], [], [], 0.2)[0]:
            said += os.read(fd, 65536).decode(errors="replace")
        if answer and not answered and "[y/N]" in said:
            os.write(fd, (answer + "\n").encode()); answered = True
        found = re.search(r"^\[ended (\d+)\]", said, re.M)
        if found: return said, int(found[1])
        if stays and re.search(stays, said): return said, 0
    return said, -1

def shown(text): return re.sub(r"\x1b\[[0-9;?]*[A-Za-z]", "", text).replace("\r", "").replace(os.environ["VIRTAX_API_KEY"], "…")
def out(*words): return subprocess.run(words, capture_output=True, text=True).stdout

run("stty -echo; PS1=")
link, failed = None, []
for command in commands:
    typed = command.replace("10.0.0.1", os.environ["VIRTAX_API"]).replace("your-key", os.environ["VIRTAX_API_KEY"])
    if link: typed = re.sub(r"/home/you/machines#shop\.[\w-]+…", link, typed)
    print(f"\n$ {command}", flush=True)
    if command.startswith("ferry serve"):
        said, code = run(typed, stays=r"http://", most=20)
        page = urllib.request.urlopen("http://localhost:7600/").read().decode()
        answers = subprocess.run(["node", "tab/test/browser.mjs", "chrome", "http://localhost:7600/#" + link.split("#")[1], "1", "/tmp"], capture_output=True, text=True)
        said += answers.stdout
        code = answers.returncode or (0 if "<title>" in page else 1)
        os.write(fd, b"\x03"); time.sleep(1)
    else:
        said, code = run(typed, answer="y")
    print(shown(said).strip(), flush=True)
    if code != 0: failed.append((command, code))
    if command.startswith("ferry push"):
        found = re.findall(r"^(/\S+#shop\.[\w-]{43})\s*$", shown(said), re.M)
        if not found: print("NO LINK"); sys.exit(1)
        link = found[-1]
    if command.startswith("ferry land"):
        names = [m for m in ("shop", "shop-2") if f'"{m}"' in out("vx", "--json", "machine", "list")]
        print("vx machine list shows:", names)
        if len(names) != 2: failed.append(("vx machine list", names))
left = [path for path in ("/usr/local/bin/ferry", "/usr/local/lib/ferry", "/usr/local/lib/ferry-filter.so", "/var/lib/ferry", "/run/ferry.lock") if os.path.exists(path)]
print("\nleft of ferry:", left or "nothing")
print("FAILED:" if failed or left else "every step of the README works", failed or "")
sys.exit(1 if failed or left else 0)
