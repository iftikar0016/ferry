"""A small model of who may let a machine go on: old server, new server, front and browser tab.

It holds no bytes and no clocks. It holds what Ferry has written down on each server, how far each of its programs has come, what
the kernel and virtax do with each copy of the machine, and which words are on their way. One step here is one thing after which a
program can be killed: a record that is written, a request to virtax, a word that is sent. `steps` lists everything that can happen
next in a state. `walk.py` goes through all of it.

Servers are 0, 1 and 2, and copy N of the machine is the one on server N. Move 1 brings copy 1, move 2 brings copy 2. A visit is
always from server 0. The names of the steps are those of the code: moving/record.rs, old.rs, new.rs, visiting/stay.rs,
elsewhere.rs, fronting/passage.rs and stand.rs.

What a word means here:
  good     a copy that holds every write that was confirmed to somebody outside. When one place confirms a write, every other copy
           that does not hold it is not good any more.
  heard    a machine that runs and whose packets reach the world. One that is awake, but muted by Ferry, is not heard.
  use      the token of an offer (`who`): the same invitation may be used again after a move that came to nothing.
"""

from collections import namedtuple

# A copy of the machine. phase: '' there is none | making: in Ferry's hands, nobody runs it | asked: virtax was asked to start it, into
# Ferry's hands | alone: the same, but Ferry was killed since | held | runs | off.
# way: '' its own | sent-on: what comes for it goes to its new place | mute: and nothing of its own gets out.
# wet: what Ferry laid on its disk last is not safe from a power cut yet.
Copy = namedtuple("Copy", "phase good way wet")
NONE = Copy("", 0, "", 0)
# A move. old, new: the steps in the records of both servers. at_old, at_new: where their programs are, '-' when there is none.
# by: 'visit' while the visit's program does the old server's part. said: words on their way, or that may come again at any time.
# heard: the answer that the old server waits for. last: whether what it sent last is good.
Move = namedtuple("Move", "src old at_old by use new at_new of said heard last")
NO_MOVE = Move(0, "", "-", "", 0, "", "-", 0, frozenset(), "", 0)
# A visit. rec: the step in its record. at: where its program is. end: 1 it has switched itself off in the tab, 3 that is said by its last
# round alone, which a power cut takes, 2 it starts anew because the server was started again. dist: 1 somebody let the old one go on meanwhile,
# 2 that is supposed until it is stopped. goes: the move that takes it elsewhere. shadow, log: '' not there | old | good. tab: '' | copies | runs | off.
# open: rounds count. round: how far the round that has just come is laid. told: what the tab was heard to say. reads: the program still reads the
# old one's disk logs. spoiled: something else has written to the old one's disk. shut: the server hears nothing for the machine.
Visit = namedtuple("Visit", "rec at end dist goes shadow log tab open round told reads spoiled shut dead")
NO_VISIT = Visit("", "-", 0, 0, 0, "", "", "", 0, "", "", 0, 0, 0, 0)
# The front: where it sends, by which turn, who has a seat, who may be heard, and what each server has said (`Here`, by turns).
Front = namedtuple("Front", "at turn seats may said")
# A server's end of it. by: the move that brings the machine here or takes it away, until that is over.
Passage = namedtuple("Passage", "there turn told by")
State = namedtuple("State", "copies moves visit front passages lost")

GOING = ("copies-new", "copies", "holds", "gone", "runs")


class Wrong(Exception):
    """A rule that does not hold."""


class World:
    """Which things can happen, and which rule is broken on purpose."""

    def __init__(self, name, says, broken="", **can):
        self.name, self.says, self.broken = name, says, broken
        self.moves = can.pop("moves", 1)  # how many
        self.uses = can.pop("uses", 1)  # how often one invitation is used
        self.mends = frozenset(can.pop("mends", ()))  # what Ferry could do better, see walk.py
        for one in ("visit", "front", "kill", "power", "lost", "wakes", "wet", "slow", "false_word", "cut_short"):
            setattr(self, one, can.pop(one, False))
        assert not can, can

    def begins(self):
        front = Front(0, 1, 1, 1, (0, 0, 0)) if self.front else Front(0, 0, 0, 0, (0, 0, 0))
        passages = (Passage(int(self.front), int(self.front), int(self.front), 0), Passage(0, 0, 0, 0), Passage(0, 0, 0, 0))
        return State((Copy("runs", 1, "", 0), NONE, NONE), (NO_MOVE, NO_MOVE), NO_VISIT, front, passages, 0)

    # ---------------------------------------------------------------- what is changed

    @staticmethod
    def copy(s, n, **to):
        copies = list(s.copies)
        copies[n] = copies[n]._replace(**to)
        return s._replace(copies=tuple(copies))

    @staticmethod
    def move(s, j, **to):
        moves = list(s.moves)
        moves[j - 1] = moves[j - 1]._replace(**to)
        return s._replace(moves=tuple(moves))

    @staticmethod
    def of(s, **to):
        return s._replace(visit=s.visit._replace(**to))

    @staticmethod
    def passage(s, n, **to):
        passages = list(s.passages)
        passages[n] = passages[n]._replace(**to)
        return s._replace(passages=tuple(passages))

    def confirmed(self, s, by):
        """Somebody outside hears that a write is safe. `by` is the copy that says so, or 'tab'."""
        copies = tuple(c if n == by or not c.good else c._replace(good=0) for n, c in enumerate(s.copies))
        moves = tuple(m._replace(last=0) if m.last else m for m in s.moves)
        v = s.visit
        if by != "tab":
            v = v._replace(shadow="old" if v.shadow else "", log="old" if v.log else "")
        return s._replace(copies=copies, moves=moves, visit=v)

    # ---------------------------------------------------------------- what has to hold

    def is_heard(self, s, n):
        c = s.copies[n]
        return c.phase == "runs" and c.way != "mute" and not (s.lost >> n & 1) and not (n == 0 and s.visit.shut)

    def tab_is_heard(self, s):
        return s.visit.tab == "runs" and s.visit.open == 1

    def looked_at(self, s):
        """The two rules, in every state."""
        heard = [n for n in range(3) if self.is_heard(s, n)]
        if len(heard) + self.tab_is_heard(s) > 1:
            raise Wrong("two of the machine are heard: " + " and ".join([f"on server {n}" for n in heard] + ["in the tab"] * self.tab_is_heard(s)))
        for n in heard:
            if not s.copies[n].good:
                raise Wrong(f"the machine goes on, on server {n}, without a write that was confirmed")
            if s.visit.dead and n == 0:
                raise Wrong("a machine that had switched itself off is let go on as if it had not")

    def goes_on(self, s):
        """The machine runs and is heard, or has switched itself off and is stopped at home."""
        if s.lost and not any(c.phase in ("held", "runs") for n, c in enumerate(s.copies) if not s.lost >> n & 1):
            return True  # it is lost with its server
        return self.tab_is_heard(s) or any(self.is_heard(s, n) for n in range(3)) or (s.visit.end == 1 and s.copies[0].phase == "off")

    def is_settled(self, s):
        """Nothing is left to do: the machine goes on in one place, or has switched itself off, and nobody holds anything for nothing."""
        v, heard = s.visit, sum(self.is_heard(s, n) for n in range(3))
        if s.lost and self.goes_on(s) and not heard:
            return True
        if v.rec not in ("", "over") and not (v.rec == "waits" and v.at == "waits"):
            return False
        for j, m in enumerate(s.moves, 1):
            if not s.lost >> m.src & 1 and m.old not in ("", "runs", "told", "over"):
                return False
            if not s.lost >> j & 1 and m.new not in ("", "waits", "runs", "told", "over"):
                return False
        if self.front and heard and not s.lost and not self.is_heard(s, s.front.at):
            return False
        return heard == 1 or (s.lost and self.goes_on(s)) or (v.end == 1 and s.copies[0].phase == "off")

    def without_the_unheard(self, s):
        """The same state without words that nobody can hear or would do anything about: it goes on in the same way."""
        for j, m in enumerate(s.moves, 1):
            if m.new in ("told", "over") and m.at_new in ("-", "ends") or s.lost >> j & 1:
                said = frozenset()
            elif m.new in ("", "waits", "copies"):
                continue
            else:
                said = frozenset(one for one in m.said if one[0] not in ("offer", "last"))
            if said != m.said or m.last:
                s = self.move(s, j, said=said, last=0)
        f = s.front
        if any(f.said):
            hears = lambda n: 0 if not f.seats >> n & 1 else f.said[n] & ~((2 << f.turn) - 1) | (f.said[n] & 1 << s.passages[n].turn if not s.passages[n].told else 0)
            said = tuple(hears(n) for n in range(3))
            if said != f.said:
                s = s._replace(front=f._replace(said=said))
        return s

    # ---------------------------------------------------------------- everything that can happen next

    def steps(self, s):
        """All (who, what, the state after it). `who` begins with ! when it is a fault or something that somebody begins,
        and with ? when somebody helps with a command that Ferry names."""
        for j in range(1, self.moves + 1):
            m = s.moves[j - 1]
            if not s.lost >> m.src & 1:
                yield from self.old(s, j, m)
            if not s.lost >> j & 1:
                yield from self.new(s, j, m)
        if self.visit and not s.lost & 1:
            yield from self.visiting(s, s.visit)
            yield from self.tab(s, s.visit)
        if self.front:
            yield from self.fronting(s)
        yield from self.virtax(s)
        yield from self.somebody(s)
        yield from self.faults(s)

    # ---- the old server of a move (moving/old.rs)

    def old(self, s, j, m):
        i, at, me = m.src, m.at_old, f"old {j}"
        c, broken, move, copy = s.copies[i], self.broken, self.move, self.copy
        if at == "-":
            return
        gives_up = m._replace(at_old="stayed" if m.by else "stays", heard="")
        fails = lambda why: (me, why, s._replace(moves=s.moves[: j - 1] + (gives_up,) + s.moves[j:]))
        if at == "start":
            to = {"copies-new": "begin", "copies": "stays", "holds": "stays", "gone": "given", "runs": "sends", "stays": "tells"}.get(m.old, "-")
            if broken == "a killed Ferry takes back what it gave away" and m.old == "gone":
                to = "stays"
            yield me, "is started and reads its record", move(s, j, at_old=to)
        elif at == "begin":
            yield me, "writes: begun", move(s, j, old="copies", at_old="look")
        elif at == "look":
            to = {} if broken == "it is not written down before it is held still" else {"old": "holds"}
            yield me, "writes: holds, to look at it", move(s, j, at_old="look-pause", **to)
        elif at == "look-pause":
            if c.phase == "runs":
                yield me, "holds it still for the look", move(copy(s, i, phase="held"), j, at_old="look-resume")
            else:
                yield fails("cannot hold it still")
        elif at == "look-resume":
            if c.phase == "held":
                yield me, "lets it go on after the look", move(copy(s, i, phase="runs"), j, at_old="look-done")
            else:
                yield fails("somebody else let it go on")
        elif at == "look-done":
            yield me, "writes: copies", move(s, j, old="copies", at_old="lead" if s.passages[i].there else "offer")
        elif at == "lead":
            if m.new == "waits" and m.at_new == "listens" and not s.lost >> j & 1:
                made = self.passage(self.passage(s, i, by=j), j, there=1, turn=s.passages[i].turn + 1, told=0, by=j)
                yield me, "has the new server make its end of the front", move(made, j, at_old="lets")
            yield fails("does not reach the new server")
        elif at == "lets":
            f = s.front
            if f.at == i or broken == "any server lets another in at the front":
                seats = f.seats & 1 << i | 1 << j
                yield "front", f"lets server {j} in", move(s._replace(front=f._replace(seats=seats, may=f.may & 1 << i | 1 << j)), j, at_old="offer")
            yield fails("the front does not let the new server in")
        elif at == "goes":
            yield me, "writes: the visit goes to another cluster", self.of(move(s, j, at_old="offer" if m.old else "goes-too"), goes=j)
        elif at == "goes-too":
            # The journal says nothing of it.
            yield me, "writes: copies, from the tab", move(s, j, old="copies", at_old="offer")
        elif at == "offer":
            yield me, "offers the machine", move(s, j, said=m.said | {("offer", m.use)}, at_old="take?", heard="")
        elif at == "take?":
            if m.heard == "take":
                yield me, "hears that there is a place", move(s, j, heard="", at_old="offered")
            yield fails("hears nothing of the new server")
        elif at == "offered":
            yield me, "copies it while it runs", move(s, j, at_old="copies")
            yield fails("the line is lost before it copies")
        elif at == "copies":
            to = {} if broken == "it is not written down before it is held still" else {"old": "holds"}
            yield me, "writes: holds", move(s, j, at_old="last-round" if m.by else "pause", **to)
            yield fails("the line is lost while it copies")
        elif at == "pause":
            if c.phase == "runs":
                yield me, "holds it still", move(copy(s, i, phase="held"), j, at_old="gather")
            else:
                yield fails("cannot hold it still")
        elif at == "gather":
            yield me, "has what comes for it wait", move(copy(s, i, way="sent-on"), j, at_old="last")
        elif at == "last-round":
            yield from self.last_round(s, me, lambda now: move(now, j, at_old="last"), lambda now: move(now, j, at_old="stayed"))
        elif at == "last":
            good = int(s.visit.shadow == "good") if m.by else c.good
            yield me, "sends the last changes and its state", move(s, j, said=m.said | {("last", m.use)}, last=good, heard="", at_old="ready?")
        elif at == "ready?":
            if m.heard == "ready":
                # The journal says nothing of it when it comes from a tab.
                yield me, "hears that all of it is there" + " from the tab" * bool(m.by), move(s, j, heard="", at_old="check")
            yield fails("hears nothing of the new server")
        elif at == "check":
            if c.phase == "held":
                to = "go" if broken == "the new server hears of it before it is written down" else "give"
                yield me, "asks virtax: nobody touched it", move(s, j, at_old=to)
            else:
                yield fails("somebody else let it go on")
        elif at == "give":
            to = "go" if m.by or broken == "the old one is not muted before the new one goes on" else "mute"
            yield me, "writes: GONE", move(s, j, old="gone", at_old=to)
        elif at == "mute":
            yield me, "mutes the old one", move(copy(s, i, way="mute"), j, at_old="go")
        elif at == "go":
            yield me, "says: it is yours", move(s, j, said=m.said | {("go", m.use)}, heard="", at_old="runs?")
        elif at == "runs?":
            if m.old != "gone":  # only when that rule is broken
                yield me, "writes: GONE", move(s, j, old="gone")
                return
            if m.heard == "runs":
                yield me, "writes: runs there", move(s, j, old="runs", heard="", at_old="left" if m.by else "sends")
            elif m.heard == "never":
                yield me, "hears that it never ran there", move(s, j, heard="", at_old="back")
            yield me, "hears nothing", move(s, j, heard="", at_old="given")
        elif at == "given":
            way = {} if broken == "the old one is not muted before the new one goes on" else {"way": "mute"}
            yield me, "mutes the old one again, and says once more that it is yours", move(copy(s, i, **way), j, at_old="go")
            if broken == "the old server waits no longer and takes it back":
                yield me, "is tired of waiting", move(s, j, at_old="back")
        elif at == "back":
            # A visit goes on from what it kept, and its old one stays muted.
            if m.by:
                yield me, "takes it back", move(s, j, at_old="stayed")
            else:
                yield me, "writes: holds, it goes on here again", move(s, j, old="holds", at_old="stays")
        elif at == "stays":
            now = copy(s, i, way="")
            if s.passages[i].by == j:
                now = self.passage(now, i, turn=s.passages[i].turn + 2, told=0, by=0)
            yield me, "takes its rules away", move(now, j, at_old="stays-resume")
        elif at == "stays-resume":
            if m.old != "holds" and m.old != "gone":
                yield me, "has nothing to let go on", move(s, j, at_old="stays-write")
            elif c.phase in ("held", "runs"):
                yield me, "lets it go on here", move(copy(s, i, phase="runs"), j, at_old="stays-write")
        elif at == "stays-write":
            yield me, "writes: stays", move(s, j, old="stays", at_old="tells")
        elif at == "tells":
            yield me, "says: it stays", move(s, j, said=m.said | {("stay", m.use)}, heard="", at_old="never?")
        elif at == "never?":
            if m.heard:
                yield me, "writes: the other one knows", move(s, j, old="told", heard="", at_old="-")
            yield me, "hears nothing", move(s, j, heard="", at_old="tells")
        elif at == "sends":
            if c.way != "mute" and c.phase in ("held", "runs"):
                yield me, "leads its packets again", copy(s, i, way="mute")
        elif at == "ends":
            phase = c.phase if broken == "the rules of the old one end before it is stopped" else "off"
            yield me, "stops the old one", move(copy(s, i, phase=phase, way=""), j, at_old="over")
        elif at == "over":
            if s.front.at == i and self.front:
                raise Wrong("the old server may be switched off, it says, and the front still sends there")
            now = move(s, j, old="over", said=m.said | {("over", m.use)}, at_old="-")
            if s.passages[i].there:
                f = s.front
                now = self.passage(now, i, there=0, turn=0, told=0, by=0)._replace(front=f._replace(seats=f.seats & ~(1 << i), may=f.may & ~(1 << i)))
            yield me, "says that it is over, and writes: over", now
        # What a visit's program does with the move that takes the machine elsewhere (visiting/elsewhere.rs).
        elif at == "stayed":
            yield me, "writes: stays", move(s, j, old="stays", at_old="stayed-begins", heard="")
        elif at == "stayed-begins":
            yield me, "has the move's own service tell the new server", self.of(move(s, j, by="", at_old="start"), at="stayed")
        elif at == "left":
            yield me, "has the move's own service send on", self.of(move(s, j, by="", at_old="start"), at="left")

    # ---- the new server of a move (moving/new.rs)

    def new(self, s, j, m):
        at, me, c = m.at_new, f"new {j}", s.copies[j]
        broken, move, copy = self.broken, self.move, self.copy
        if at == "-":
            return
        answer = lambda now, waits, word: move(now, j, heard=word) if m.at_old == waits else now
        if at == "start":
            to = {"copies": "gives-up", "go": "resume", "told": "-", "over": "-"}.get(m.new, "listens")
            if broken == "a killed Ferry lets go on what it only holds" and m.new == "ready":
                to = "resume"
            yield me, "is started and reads its record", move(s, j, at_new=to)
        elif at == "listens":
            if broken == "the new server waits no longer and lets it go on" and m.new == "ready":
                yield me, "is tired of waiting", move(s, j, new="go", at_new="resume")
            for word, use in sorted(m.said):
                if word == "offer" and m.new == "waits":
                    yield me, "writes: copies", move(s, j, new="copies", of=use, at_new="fill")
                elif word == "stay" and m.new == "waits":
                    now = answer(s, "never?", "never")
                    if now != s:
                        yield me, "answers: nothing has come yet", now
                elif word in ("go", "stay", "over") and use != m.of:
                    now = answer(s, {"go": "runs?", "stay": "never?"}.get(word, "."), "never")
                    if now != s:
                        yield me, "answers: another one came by this", now
                elif word == "go":
                    if m.new == "ready":
                        yield me, "writes: GO", move(s, j, new="go", at_new="resume")
                    elif m.new in ("runs", "over") and broken == "a new server that runs it says that it never will":
                        yield me, "answers: never", answer(s, "runs?", "never")
                    elif m.new in ("runs", "over"):
                        now = answer(s, "runs?", "runs")
                        if now != s:
                            yield me, "answers: it runs", now
                    else:
                        yield me, "answers: never", answer(move(s, j, new="told", at_new="ends"), "runs?", "never")
                elif word == "stay":
                    if m.new == "ready":
                        yield me, "hears that it stays there", move(s, j, at_new="gives-up")
                    elif m.new in ("runs", "over"):
                        now = answer(s, "never?", "runs")
                        if now != s:
                            yield me, "answers: it runs here as well", now
                    else:
                        yield me, "answers: never", answer(move(s, j, new="told", at_new="ends"), "never?", "never")
                elif word == "over" and m.new == "runs":
                    yield me, "writes: over", move(s, j, new="over", at_new="ends")
        elif at == "ends":
            yield me, "takes its line away", move(s, j, at_new="-")
        elif at == "fill":
            yield me, "makes an empty place", move(copy(s, j, phase="making", good=0, way="", wet=0), j, at_new="made")
        elif at == "made":
            yield me, "says that there is a place", answer(move(s, j, at_new="last?"), "take?", "take")
        elif at == "last?":
            if ("last", m.of) in m.said:
                yield me, "has all of it", move(copy(s, j, good=m.last, wet=int(self.wet)), j, at_new="came")
            yield me, "hears nothing of the old server", move(s, j, at_new="gives-up")
        elif at == "came":
            yield me, "gives it to virtax, held still", move(copy(s, j, phase="held"), j, at_new="settled")
            yield me, "cannot give it to virtax", move(s, j, at_new="gives-up")
        elif at == "settled":
            now = s if broken == "the new server's disk is not safe before the old one hears that all is there" else copy(s, j, wet=0)
            yield me, "writes: ready", move(now, j, new="ready", at_new="is-ready")
        elif at == "is-ready":
            yield me, "says: all of it is here", answer(move(s, j, at_new="listens"), "ready?", "ready")
        elif at == "gives-up":
            now = s._replace(copies=tuple(NONE if n == j else c for n, c in enumerate(s.copies)))
            if s.passages[j].there:
                f = s.front
                now = self.passage(now, j, there=0, turn=0, told=0, by=0)._replace(front=f if f.at == j else f._replace(seats=f.seats & ~(1 << j), may=f.may & ~(1 << j)))
            yield me, "removes what was made for it", move(now, j, at_new="gave-up")
        elif at == "gave-up":
            yield me, "writes: stays", move(s, j, new="stays", at_new="listens")
        elif at == "resume":
            if c.phase in ("held", "runs"):
                yield me, "lets it go on", move(copy(s, j, phase="runs"), j, at_new="resumed")
        elif at == "resumed":
            yield me, "writes: runs", move(s, j, new="runs", at_new="is-running")
        elif at == "is-running":
            yield me, "says: it runs", answer(move(s, j, at_new="listens"), "runs?", "runs")

    # ---- a visit (visiting/stay.rs)

    def last_round(self, s, me, goes_on, ended):
        """The tab holds the machine still and tells its last round, or says no more. After this no round counts."""
        v = s.visit
        if v.round:
            return
        if v.told == "off":
            yield me, "hears that it has switched itself off", ended(self.of(s, open=0, end=1))
        elif self.broken == "rounds count after the last one":
            yield me, "has had the last round", goes_on(s)
        else:
            yield me, "has had the last round, or gives the tab up", goes_on(self.of(s, open=0))

    def visiting(self, s, v):
        at, me, c = v.at, "visit", s.copies[0]
        of, copy, broken = self.of, self.copy, self.broken
        fails = lambda why: (me, why, of(s, at="stays", open=0))
        if at == "-":
            return
        if at in ("start", "again"):
            # It goes by its record when it is started, and again after a move that came to nothing.
            what = "is started" if at == "start" else "goes by its record"
            if v.rec in ("copies", "holds"):
                yield me, f"{what}", of(s, at="stays")
            elif v.rec == "away" and broken == "a killed Ferry lets the old one go on though the tab had it":
                yield me, f"{what} and lets the old one go on", of(copy(s, 0, phase="runs", way=""), rec="over", at="-", shadow="", log="")
            elif v.rec == "away" and v.goes:
                j, m = v.goes, s.moves[v.goes - 1]
                if m.old in ("copies", "holds"):
                    yield me, f"{what}: the move came to nothing", self.move(of(s, at="else"), j, at_old="stayed", by="visit")
                elif m.old in ("gone", "runs", "over"):
                    yield me, f"{what}: it was given away", self.move(of(s, at="else"), j, at_old="given" if m.old == "gone" else "left", by="visit")
                elif m.old == "stays" and m.at_old == "-" and broken != "nobody begins what tells the new server that it stays":
                    yield me, f"{what}: the new server has not heard yet that it stays", self.move(of(s, at="else"), j, at_old="stayed-begins", by="visit")
                else:
                    yield me, f"{what}: the move came to nothing, and that is written", of(s, goes=0)
            elif v.rec == "away" and not v.shadow:
                if v.log:
                    yield me, f"{what}, and the server was too: it takes the disks from the log", of(s, at="e-opens", end=v.end or 2, dist=1)
                else:
                    yield me, f"{what}, and the server was too: nobody had heard anything of it", of(s, rec="laid", end=2, at="starts")
            elif v.rec == "away":
                # Its last round says how it ended, also when nobody has noted that.
                yield me, f"{what} and brings it home", of(s, at="e-opens" if v.end else "opens", end=int(v.end > 0))
            else:
                yield me, f"{what}", of(s, at={"waits": "waits", "home": "lets", "laid": "starts"}.get(v.rec, "-"))
        elif at == "waits":
            yield "tab", "comes", of(s, rec="copies", at="copies", tab="copies")
            yield "?visit", "writes: over", of(s, rec="over", at="-")
        elif at == "copies":
            to = {} if broken == "it is not written down before it is held still" else {"rec": "holds"}
            if v.tab:
                yield me, "writes: holds", of(s, at="pause", **to)
            yield fails("the tab is gone")
        elif at == "pause":
            if c.phase == "runs":
                yield me, "holds it still", of(copy(s, 0, phase="held"), at="save")
            else:
                yield fails("cannot hold it still")
        elif at == "save":
            yield me, "keeps its state and last changes", of(copy(s, 0, way="sent-on"), shadow="good" if c.good else "old", at="check")
        elif at == "check":
            if c.phase == "held":
                yield me, "asks virtax: nobody touched it", of(s, at="mute")
            else:
                yield fails("somebody else let it go on")
        elif at == "mute":
            to = "tab-first" if broken == "the tab gets it before it is written down" else "away"
            way = "sent-on" if broken == "the old one is not muted while the tab has it" else "mute"
            yield me, "mutes the old one", of(copy(s, 0, way=way), at=to)
        elif at == "tab-first":
            yield me, "gives it to the tab", of(s, open=1, tab="runs" if v.tab else "", at="tab-late")
        elif at == "tab-late":
            yield me, "writes: AWAY", of(s, rec="away", reads=1, at="stay")
        elif at == "away":
            yield me, "writes: AWAY", of(s, rec="away", reads=1, at="opens-tab")
        elif at == "opens-tab":
            yield me, "gives it to the tab", of(s, open=1, tab="runs" if v.tab else "", at="stay")
        elif at == "stay":
            if v.told == "refused":
                yield me, "writes: holds, as it could not come back from there", of(s, rec="holds", at="stays", told="")
            elif v.told == "off":
                yield me, "writes: it has switched itself off", of(s, end=1, open=0, at="e-opens")
            else:
                yield "?somebody", "calls it home", of(s, at="opens")
                if not v.tab and not v.round:
                    yield me, "hears that the tab is gone", of(s, open=0, at="opens")
                if c.phase == "runs":
                    yield me, "sees the old one run, and holds it still", of(copy(s, 0, phase="held"), dist=1)
                for j in range(1, self.moves + 1):
                    m = s.moves[j - 1]
                    if not m.old and m.at_old == "-" and v.tab and m.new in ("", "waits"):
                        made = m._replace(src=0, old="copies" if broken == "a move from the tab is written down before the visit says so" else "", at_old="goes", by="visit", use=1, new="waits", at_new="listens" if m.at_new == "-" else m.at_new)
                        if broken == "a visit does not note where it goes before it is given away":
                            made = made._replace(at_old="offer")
                        yield "!somebody", f"sends it on to server {j}", of(s._replace(moves=s.moves[: j - 1] + (made,) + s.moves[j:]), at="else")
        elif at == "stayed":
            yield me, "forgets the move", of(s, goes=0, at="stay" if v.open and not v.end else "again")
        elif at == "left":
            yield me, "writes: over", of(s, rec="over", at="-", goes=0, shadow="", log="", end=0, dist=0, spoiled=0, reads=0, told="", tab="")
        # It comes home.
        elif at in ("opens", "e-opens"):
            if "shut" in self.mends and at == "e-opens":
                of = lambda *all_, **to: self.of(*all_, shut=1, **to)
            to = "shut" if at == "opens" else "e-stop"
            ignores = broken == "nobody notes that somebody let the old one go on"
            # A ferry that comes after one that was killed reads the disks' logs from here on. What was written before that it cannot tell.
            reads = int(v.reads or not v.spoiled)
            if c.phase == "runs":
                yield me, "holds the old one still, which somebody let go on", of(copy(s, 0, phase="held"), dist=int(not ignores), at=to)
            else:
                yield me, "looks at the old one", of(s, dist=int(bool(v.dist or (v.reads and v.spoiled)) and not ignores), reads=reads, at=to)
        elif at == "shut":
            yield me, "has the server hear nothing for it", of(s, shut=1, at="stop")
        elif at in ("stop", "e-stop"):
            supposed = v.dist if v.dist or broken == "that it may go on until it is stopped is not written down first" else 2
            yield me, "supposes that somebody lets it go on until it is stopped", of(s, dist=supposed, at="stops" if at == "stop" else "e-stops")
        elif at in ("stops", "e-stops"):
            yield me, "asks virtax to stop the old one", of(copy(s, 0, phase="off", way=""), at="look-again" if at == "stops" else "e-look-again")
        elif at in ("look-again", "e-look-again"):
            dist = int(v.dist == 1 or bool(v.spoiled and v.reads) and broken != "nobody looks at the old one again once it is stopped")
            yield me, "has virtax stop the old one", of(s, dist=dist, reads=0, at="ask" if at == "look-again" else "e-ask")
        elif at in ("ask", "e-ask"):
            yield me, "has virtax start it, into its own hands", of(copy(s, 0, phase="asked"), at="has" if at == "ask" else "e-has")
        elif at in ("has", "e-has"):
            if c.phase == "asked":
                yield me, "has its empty place", of(copy(s, 0, phase="making"), at="lead" if at == "has" else "e-fill")
        elif at == "lead":
            yield me, "leads its packets to the tab again", of(copy(s, 0, way="mute"), shut=0, at="fill")
        elif at in ("fill", "e-fill"):
            holds = v.shadow or v.log
            good = int(holds == "good" and (v.dist or not v.spoiled))
            to = "e-laid" if at == "e-fill" else "settle" if not v.open else "calls"
            yield me, "lays all that it knows" if at == "fill" else "lays what it knows of its disks", of(copy(s, 0, good=good, wet=int(self.wet and v.log != "")), spoiled=0 if v.dist or not v.spoiled else 1, at=to)
        elif at == "calls":
            yield from self.last_round(s, me, lambda now: of(now, at="follow"), lambda now: of(now, at="e-opens"))
        elif at == "follow":
            if broken == "what changed while it was laid is left out":
                yield me, "leaves out what has changed since", of(s, at="settle")
            else:
                yield me, "lays what has changed since", of(copy(s, 0, good=int(v.shadow == "good" and not v.spoiled)), at="settle")
        elif at == "settle":
            wet = int(self.wet and broken == "what came home is not on the disk yet")
            yield me, "gives it to virtax, held still", of(copy(s, 0, phase="held", wet=wet), at="home")
        elif at == "home":
            yield me, "writes: HOME", of(s, rec="home", at="lets")
        elif at == "lets":
            yield me, "lets it be heard and go on", of(copy(s, 0, phase="runs" if c.phase == "held" else c.phase, way=""), at="over")
        elif at == "over":
            yield me, "writes: over", of(s, rec="over", at="-", goes=0, shadow="", log="", end=0, dist=0, spoiled=0, reads=0, told="", tab="", dead=0, shut=0)
        # It has switched itself off in the tab, or the server was started again: it starts from its disks.
        elif at == "e-laid":
            yield me, "has virtax let go of it, with its disks as they have to be", of(copy(s, 0, phase="off", way="", wet=0), at="laid", shut=0)
        elif at == "laid":
            yield me, "writes: LAID", of(s, rec="laid", at="starts", dead=0)
        elif at == "starts":
            # After a power cut virtax may hold it still, as it held it before. Then it is stopped first.
            if v.end == 2 and (c.phase == "off" or c.phase == "held" and broken != "what a power cut left held still is taken for started"):
                yield me, "starts it anew", of(copy(s, 0, phase="runs", way=""), shut=0)
            else:
                yield me, "writes: over", of(s, rec="over", at="-", goes=0, shadow="", log="", end=int(v.end == 1), dist=0, spoiled=0, reads=0, told="", tab="", dead=0, shut=0)
        # Nobody came, or it cannot go: it stays.
        elif at == "stays":
            if v.rec == "holds":
                if c.phase in ("held", "runs"):
                    yield me, "lets it go on here", of(copy(s, 0, phase="runs", way=""), at="stays-write")
            else:
                yield me, "has nothing to let go on", of(copy(s, 0, way=""), at="stays-write")
        elif at == "stays-write":
            yield me, "writes: waits", of(s, rec="waits", at="waits", shadow="", log="", tab="", told="", spoiled=0, dist=0, reads=0)

    def tab(self, s, v):
        """Rounds that come from the tab, each laid by a thread of the visit's program, and the tab's own end."""
        of, broken = self.of, self.broken
        if v.tab == "runs" and v.open and not v.round and v.told != "off":
            first = not v.log
            if broken == "answers go out before the round is laid":
                yield "tab", "tells a round, and its answers go out", of(self.confirmed(of(s, log="old" if v.log else "", shadow="old"), "tab"), round="")
            to = {} if broken == "answers go out before the round is on the disk" else {"log": "good" if v.log != "old" else "old"}
            yield "tab", "tells a round, and it is on the server's disk", of(s, round="first" if first else "logged", **to)
            yield "tab", "tells its last round, and it is on the server's disk: it switches itself off", of(s, round="ends", **to)
        if v.round in ("first", "logged"):
            yield "rounds", "lays the round", of(s, round="laid")
            if v.round == "first" and not v.told:
                yield "rounds", "sees that it could not come back from there", of(s, round="", open=0, told="refused")
        elif v.round == "ends":
            yield "rounds", "lays the last round", of(s, round="ends-laid", dead=1, end=v.end if broken == "how it ended is not known with its last round" else 3)
        elif v.round in ("laid", "ends-laid"):
            now = self.confirmed(s, "tab")
            log = "old" if broken == "answers go out before the round is on the disk" else v.log
            if v.round == "laid":
                yield "rounds", "lets its answers out", of(now, round="", told=v.told or "runs", log=log)
            else:
                yield "rounds", "lets its last answers out", of(now, round="", told="off", tab="off", log=log)
        if v.tab:
            yield "!tab", "is closed, or its line is cut", of(s, tab="")

    # ---- the front (fronting/passage.rs, stand.rs)

    def fronting(self, s):
        f, broken = s.front, self.broken
        for n in range(3):
            p = s.passages[n]
            if s.lost >> n & 1:
                continue
            if p.there and not p.told:
                m = s.moves[n - 1] if n else None
                leaves = p.by and s.moves[p.by - 1].src == n and s.moves[p.by - 1].old in ("holds", "gone", "runs")
                early = broken == "a server tells the front before the machine runs there" and n and m.new == "ready"
                if (not n or m.new in ("runs", "over") or early) and not leaves:
                    said = f.said[n] | 1 << p.turn
                    if said != f.said[n]:
                        yield f"server {n}", f"tells the front: it is here, turn {p.turn}", s._replace(front=f._replace(said=tuple(said if k == n else f.said[k] for k in range(3))))
        for n in range(3):
            for turn in range(1, 16):
                if not f.said[n] >> turn & 1 or not f.seats >> n & 1:
                    continue
                p, now = s.passages[n], s
                if turn > f.turn or (broken == "the front believes whoever says so" and f.at != n):
                    now = s._replace(front=f._replace(at=n, turn=max(turn, f.turn), may=1 << n))
                    for k in range(3):
                        if f.at != n and k != n and self.is_heard(s, k) and not self.is_heard(s, n):
                            raise Wrong(f"the front is turned back to server {n}, and the machine runs on server {k}")
                elif f.at != n:
                    continue
                if p.there and p.turn == turn and not p.told:
                    now = self.passage(now, n, told=1)
                if now != s:
                    yield "front", f"hears server {n}, turn {turn}", now

    # ---- virtax, and what somebody does

    def virtax(self, s):
        for n, c in enumerate(s.copies):
            if s.lost >> n & 1:
                continue
            if c.phase == "alone" and self.slow:
                yield "virtax", f"starts the machine of server {n} itself, from its old disk", self.of(self.copy(s, n, phase="runs"), spoiled=1)
            if c.wet:
                yield "virtax", f"has the disk of server {n} safe", self.copy(s, n, wet=0)
            if c.phase == "runs" and not c.way and self.is_heard(s, n):
                now = self.confirmed(s, n)
                if now != s:
                    yield f"machine on server {n}", "confirms a write", now

    def somebody(self, s):
        """What is asked for on a server, at any moment, and what Ferry refuses."""
        broken, move = self.broken, self.move
        for j in range(1, self.moves + 1):
            m = s.moves[j - 1]
            for i in range(j):
                if s.lost >> i & 1 or s.copies[i].phase != "runs" or m.at_old != "-" or m.by:
                    continue
                again = m.old == "told" and m.src == i and m.use < self.uses
                if m.old and not again:
                    continue
                # `ferry move` (moving/mod.rs, move_): what is under way for this very machine.
                if any(one.src == i and one.old in GOING for one in s.moves) and broken != "a machine that moves may move":
                    continue
                if i == 0 and s.visit.rec not in ("", "over") and broken != "a move may begin while a visit waits for its tab":
                    continue
                if i and s.moves[i - 1].new not in ("runs", "over") and broken != "a machine moves on before it is noted that it runs":
                    continue
                new = {"new": "waits", "at_new": "listens"} if not m.new else {}
                now = move(s, j, src=i, old="copies-new", at_old="start", use=m.use + 1, heard="", **new)
                yield "!somebody", f"ferry move, from server {i} to server {j}", now
                if self.cut_short:
                    yield "!kill", f"ferry move, from server {i} to server {j}, before its service is there", move(now, j, at_old="-")
            if m.old == "copies-new" and m.at_old == "-" and not s.lost >> m.src & 1 and broken != "nobody takes away what never began":
                yield "?somebody", "takes away a move that never began", move(s, j, old="told")
            if m.old == "runs" and m.at_old == "sends" and (not self.front or s.front.at != m.src or broken == "off without asking the front") and not s.lost >> m.src & 1:
                yield "?somebody", "ends the forwarding", move(s, j, at_old="ends")
            if m.old == "stays" and m.at_old == "tells" and (m.new == "told" or s.lost >> j & 1):
                yield "?somebody", "says that the new server need not hear it", move(s, j, old="told", at_old="-")
            if m.new == "stays" and m.at_new == "listens" and (m.old == "told" or s.lost >> m.src & 1) and not s.lost >> j & 1:
                yield "?somebody", "says that the old server need not know it", move(s, j, new="told", at_new="-")
            # Words of somebody who knows that the other server is lost for good. What it did since is lost with it.
            if m.old == "gone" and m.at_old == "given" and (s.lost >> j & 1 or self.false_word) and not s.lost >> m.src & 1:
                yield "?somebody", "takes it back: the new server is lost for good", self.given_back(move(s, j, at_old="back"), m.src)
            if m.new == "ready" and m.at_new == "listens" and s.copies[j].phase and (s.lost >> m.src & 1 or self.false_word) and not s.lost >> j & 1:
                yield f"?new {j} (somebody says that the old server is lost for good)", "writes: GO", self.given_back(move(s, j, new="go", at_new="resume"), j)
        v = s.visit
        if v.rec == "waits" and v.at == "-" and not s.lost & 1 and broken != "nobody takes away what never began":
            yield "?somebody", "calls home a visit that never began", self.of(s, at="start")
        if self.visit and not s.lost & 1 and v.rec in ("", "over") and s.copies[0].phase == "runs" and v.at == "-":
            # `ferry visit` (visiting/mod.rs): no move of this machine may be under way, however many there were before.
            its = [m.old for m in s.moves if m.src == 0 and m.old]
            if broken == "a visit looks only at the first of several moves":
                its = its[:1]
            if not any(old in GOING + ("stays",) for old in its):
                yield "!somebody", "ferry visit", self.of(s, rec="waits", at="start", end=0)
                if self.cut_short:
                    yield "!kill", "ferry visit, before its service is there", self.of(s, rec="waits", end=0)
        if self.wakes:
            for n, c in enumerate(s.copies):
                leaves = any(m.src == n and m.old in ("holds", "gone", "runs") for m in s.moves) or (n == 0 and v.rec in ("holds", "away"))
                if c.phase == "held" and leaves and not s.lost >> n & 1:
                    now = self.copy(s, n, phase="runs")
                    yield "!somebody", f"lets the old one go on, on server {n}", self.of(now, spoiled=1) if n == 0 and c.way and v.rec in ("holds", "away") else now

    @staticmethod
    def given_back(s, n):
        """Somebody has said so: what is there counts as all that there is."""
        copies = tuple(c._replace(good=int(k == n)) if c.phase else c for k, c in enumerate(s.copies))
        v = s.visit
        return s._replace(copies=copies, visit=v._replace(shadow="good" if v.shadow else "", log="good" if v.log else ""))

    # ---- faults

    def faults(self, s):
        if self.kill:
            for j in range(1, self.moves + 1):
                m = s.moves[j - 1]
                if m.at_old not in ("-", "start") and not m.by and not s.lost >> m.src & 1:
                    yield "!kill", f"the old server's program of move {j}", self.old_ends(s, j)
                if m.at_new not in ("-", "start") and not s.lost >> j & 1:
                    yield "!kill", f"the new server's program of move {j}", self.new_ends(s, j)
            if s.visit.at not in ("-", "start") and not s.lost & 1:
                yield "!kill", "the visit's program", self.visit_ends(s)
        if self.power:
            for n in range(3):
                if not s.lost >> n & 1 and (s.copies[n].phase or (n and s.moves[n - 1].new)):
                    now = self.power_cut(s, n)
                    if now != s:
                        yield "!power", f"server {n} loses its power and is started again", now
        if self.lost and not s.lost:
            for n in range(self.moves + 1):
                if s.copies[n].phase:
                    yield "!lost", f"server {n} is lost for good", s._replace(lost=1 << n)

    def old_ends(self, s, j):
        return self.move(s, j, at_old="start", heard="")

    def new_ends(self, s, j):
        now = self.move(s, j, at_new="start")
        # Its connections end with it.
        if s.moves[j - 1].at_old in ("take?", "ready?", "runs?", "never?"):
            now = self.move(now, j, heard="")
        return self.copy(now, j, phase="off") if s.copies[j].phase == "making" else now

    def visit_ends(self, s):
        v, c = s.visit, s.copies[0]
        now = self.of(s, at="start", tab="", open=0, round="", told="", reads=0)
        for j, m in enumerate(s.moves, 1):
            if m.by:
                now = self.move(now, j, by="", at_old="-", heard="")
        if c.phase in ("making", "asked"):
            # A monitor that ends while virtax only waits for it is started again, and else the machine is stopped.
            now = self.copy(now, 0, phase="off" if c.phase == "making" else "alone")
        return now

    def power_cut(self, s, n):
        c = s.copies[n]
        if self.broken == "what is written down does not outlast a power cut":
            for j, m in enumerate(s.moves, 1):
                if m.src == n and m.old == "gone":
                    s = self.move(s, j, old="holds")
            if n == 0 and s.visit.rec == "away":
                s = self.of(s, rec="holds")
        for j, m in enumerate(s.moves, 1):
            if m.src == n and m.at_old != "-" and not m.by:
                s = self.old_ends(s, j)
            if j == n and m.at_new != "-":
                s = self.new_ends(s, j)
        if n == 0 and self.visit:
            if s.visit.end == 3:
                s = self.of(s, end=0)
            if s.visit.at != "-":
                s = self.visit_ends(s)
            # virtax starts what it wants to run or to hold from its disks, and holds it again.
            s = self.of(s, shadow="", shut=int("shut" in self.mends and s.visit.rec == "away"), spoiled=int(s.visit.rec == "away"))
        good = 0 if c.wet else c.good
        if c.phase == "making" and n:
            good = 0  # half of it is there
        phase = {"making": "held", "asked": "runs", "alone": "runs"}.get(c.phase, c.phase)
        given = any(m.src == n and m.old in ("gone", "runs") for m in s.moves)
        return self.copy(s, n, phase=phase, good=good, way="mute" if given and "shut" in self.mends else "", wet=0)
