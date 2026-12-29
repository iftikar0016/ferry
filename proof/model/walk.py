#!/usr/bin/env python3
"""Goes through every state that the model of whose a machine is (model.py) can reach, and says what it finds.

    walk.py             each world as Ferry's code is today, and once more with the changes that WEAK proposes
    walk.py weak        each weak spot by itself: the shortest way to it, and that its change ends it
    walk.py rules       breaks the rules one at a time: each has to be noticed
    walk.py [NAME...]   these worlds only

It ends with an error when something is found that is not listed here, or when something that is listed is not found any more."""

import sys
import time
from array import array

from model import World, Wrong

# What the walk finds in Ferry 0.6.0, and the change to the model that ends it. None of it was seen in a trial before.
WEAK = {
    "shut": "a server loses its power in the moment in which virtax starts a machine for its way home. When the server is back, virtax "
    "starts the machine from its disk as it was before the visit, and it is heard until Ferry stops it. The same with an old copy "
    "that somebody woke after a move. Change: rules that are there before virtax starts anything",
    "started": "a server loses its power right after a machine left for its tab, before the tab's first round. virtax then holds the machine "
    "still, Ferry looks only whether it is stopped, and says that it starts. Change: start it in that case too",
    "ended": "a machine switches itself off in its tab, and Ferry is killed before it has noted that. It goes on at home as if it had not. "
    "Change: note it in the same step as the round",
    "looked": "somebody lets the old one go on in the moment between Ferry's look at it and its stop, on the way home. What it writes stays on "
    "its disk. Change: look once more when it is stopped",
    "onward": "a machine that has just come moves on to a third server, while the program that brought it has not noted yet that it runs. "
    "Started again, that program lets it go on here as well. Change: `ferry move` waits for that note",
    "goes": "Ferry is killed between two records when a machine goes from its tab to another cluster. One of them stays for ever, and the "
    "machine cannot move or visit any more. Change: the other order, and begin what has not begun",
    "command": "`ferry move` or `ferry visit` is ended, as with Ctrl-C, before its service is there. Its record stays for ever, and the machine "
    "cannot move or visit any more. Change: the command cannot be ended in between",
    "flushed": "the new server loses its power seconds after a machine came. What was laid last may not be on its disk yet. virtax itself "
    "promises no more. Change: have the disk finish before the old server hears that all is there",
}
KILL, POWER = dict(kill=True), dict(kill=True, power=True)
# Every world, and which of these it can come upon.
WORLDS = [
    (World("move", "one move; its invitation is used once more after a move that came to nothing", uses=2, **POWER), ""),
    (World("woken", "one move; somebody lets the old one go on at any moment", uses=2, wakes=True, **KILL), ""),
    (World("woken-power", "the same with power cuts", wakes=True, **POWER), "shut"),
    (World("lost", "one move; one of the servers is lost for good, and somebody says so", lost=True, **POWER), ""),
    (World("disk", "one move to a server whose disk is slow to have it all", wet=True, **POWER), "flushed"),
    (World("visit", "a visit to a tab", moves=0, visit=True, cut_short=True, **POWER), "shut started ended command"),
    (World("visit-woken", "a visit; somebody lets the old one go on at any moment", moves=0, visit=True, wakes=True, **KILL), "ended looked"),
    (World("visit-slow", "a visit; Ferry is away for longer than virtax waits", moves=0, visit=True, slow=True, **KILL), "shut ended looked"),
    (World("elsewhere", "a visit, and from the tab to another cluster", visit=True, **POWER), "shut started ended goes"),
    (World("two-moves", "two moves of the same machine, one after the other or side by side", moves=2, **POWER), "onward"),
    (World("front", "one move behind a front", front=True, uses=2, **POWER), ""),
    (World("front-two", "two moves behind a front", moves=2, front=True, **KILL), ""),
    (World("everything", "a visit and two moves, asked for at any moment", moves=2, visit=True, **KILL), "ended goes onward"),
]

# Rules that keep the machine one and its writes there. Each is broken in the model, in the worlds that are named.
RULES = {
    "the new server hears of it before it is written down": "move",
    "what is written down does not outlast a power cut": "move visit",
    "a killed Ferry takes back what it gave away": "move",
    "the old server waits no longer and takes it back": "move",
    "the new server waits no longer and lets it go on": "move",
    "a killed Ferry lets go on what it only holds": "move",
    "a new server that runs it says that it never will": "move",
    "it is not written down before it is held still": "move visit",
    "the old one is not muted before the new one goes on": "woken",
    "the rules of the old one end before it is stopped": "woken",
    "a machine that moves may move": "two-moves",
    "the tab gets it before it is written down": "visit",
    "a killed Ferry lets the old one go on though the tab had it": "visit",
    "answers go out before the round is laid": "visit",
    "answers go out before the round is on the disk": "visit",
    "rounds count after the last one": "visit",
    "what changed while it was laid is left out": "visit",
    "the old one is not muted while the tab has it": "visit-woken",
    "nobody notes that somebody let the old one go on": "visit-woken",
    "what came home is not on the disk yet": "visit-disk",
    "a visit does not note where it goes before it is given away": "elsewhere",
    "any server lets another in at the front": "front-two",
    "the front believes whoever says so": "front-two",
    "a server tells the front before the machine runs there": "front",
    "off without asking the front": "front",
    # The two holes that were found by reading the code of 0.6.0 before its release.
    "a move may begin while a visit waits for its tab": "elsewhere",
    "a visit looks only at the first of several moves": "everything",
}


class Walk:
    """Every state of a world, the shortest way to each, and what is wrong."""

    def __init__(self, world, stops=False):
        self.world, self.wrong, self.edges = world, {}, 0
        first = world.begins()
        seen, states, came, how = {first: 0}, [first], array("i", [-1]), [""]
        kept, froms, tos = {}, array("i"), array("i")
        self.states, self.came, self.how, self.froms, self.tos, self.bad = states, came, how, froms, tos, []
        at = 0
        while at < len(states):
            state = states[at]
            try:
                world.looked_at(state)
                for who, what, after in world.steps(state):
                    self.edges += 1
                    after = world.without_the_unheard(after)
                    n = seen.get(after)
                    if n is None:
                        n = len(states)
                        after = type(after)(*(kept.setdefault(part, part) for part in after))
                        seen[after] = n
                        states.append(after)
                        came.append(at)
                        text = f"{who.lstrip('!?')}: {what}"
                        how.append(kept.setdefault(text, text))
                    if who[0] != "!":
                        froms.append(at)
                        tos.append(-n if who[0] == "?" else n)
            except Wrong as wrong:
                self.wrong.setdefault(str(wrong), at)
                self.bad.append(at)
                if stops:
                    return
            at += 1

    def way(self, n):
        """What happened until state `n`."""
        said = []
        while n > 0:
            said.append(self.how[n])
            n = self.came[n]
        return said[::-1]

    def dead_ends(self, is_end, helped=True):
        """States from which nothing leads to an end: nothing that comes by itself, nor, `helped`, a command that Ferry names."""
        count = len(self.states)
        heads, nexts = array("i", [-1]) * count, array("i", [0]) * len(self.tos)
        for edge, to in enumerate(self.tos):
            if to >= 0 or helped:
                nexts[edge], heads[abs(to)] = heads[abs(to)], edge
        well = bytearray(count)
        todo = [n for n, state in enumerate(self.states) if is_end(state)] + self.bad
        for n in todo:
            well[n] = 1
        while todo:
            edge = heads[todo.pop()]
            while edge >= 0:
                n = self.froms[edge]
                if not well[n]:
                    well[n] = 1
                    todo.append(n)
                edge = nexts[edge]
        return [n for n in range(count) if not well[n]]

    def found(self):
        """All that is wrong, in words, each with the shortest way to it."""
        found = {wrong: self.way(n) for wrong, n in self.wrong.items()}
        for what, is_end in ("the machine goes on nowhere, and no command of Ferry's helps", self.world.goes_on), ("something is left that no command ends", self.world.is_settled):
            ends = self.dead_ends(is_end)
            if ends:
                found[what] = self.way(ends[0])
                break
        return found


def with_(world, **to):
    """The same world with something changed."""
    made = World(world.name, world.says)
    made.__dict__.update(world.__dict__, **to)
    return made


def named(name):
    if name == "visit-disk":
        return World(name, "", moves=0, visit=True, wet=True, **POWER), "shut started ended"
    return next((world, needs) for world, needs in WORLDS if world.name == name)


def show(way):
    print("\n".join(f"      {number:2}. {step}" for number, step in enumerate(way, 1)))


def worlds(names):
    """What is found today has to be what is listed, and with those changes nothing may be found."""
    good, count = True, 0
    for world, needs in WORLDS:
        if names and world.name not in names:
            continue
        since = time.time()
        walk = Walk(world)
        found, count = walk.found(), count + len(walk.states)
        print(f"{world.name} | {len(walk.states):,} states, {walk.edges:,} steps, {time.time() - since:.0f} s | {world.says}")
        for wrong, way in found.items():
            print(f"   found after {len(way)} steps: {wrong}")
        if bool(found) != bool(needs):
            good = False
            print("   NOT AS LISTED")
            for way in found.values():
                show(way)
        waits = walk.dead_ends(world.goes_on, helped=False)
        if waits:
            print(f"   {len(waits):,} states in which the machine goes on only when somebody says a command; the first after: {walk.way(waits[0])[-1]}")
        del walk
        if needs:
            mended = Walk(with_(world, mends=frozenset(needs.split()))).found()
            print(f"   with the changes ({needs}): {'nothing is found' if not mended else mended}")
            good &= not mended
        elif not found:
            print("   both rules hold in every state, and from each of them it goes on")
        sys.stdout.flush()
    print(f"{count:,} states in all")
    return good


def weak():
    """Each weak spot by itself, with the changes for all others made."""
    good = True
    for name, says in WEAK.items():
        for world, needs in WORLDS:
            needs = needs.split()
            if name not in needs or world.name == "everything":
                continue
            found = Walk(with_(world, mends=frozenset(needs) - {name})).found()
            print(f"{name}, in the world {world.name}: {says}")
            for wrong, way in found.items():
                print(f"   found after {len(way)} steps: {wrong}")
            if not found:
                good = False
                print("   NOT FOUND")
            else:
                show(min(found.values(), key=len))
            sys.stdout.flush()
            break
        else:
            good = False
            print(f"{name}: NO WORLD COMES UPON IT")
    return good


def rules():
    """Every broken rule has to be noticed, in worlds where nothing is found while it holds."""
    unnoticed = 0
    for rule, names in RULES.items():
        said = ""
        for name in names.split():
            world, needs = named(name)
            walk = Walk(with_(world, mends=frozenset(needs.split()), broken=rule, kill=world.kill and name != "everything"), stops=True)
            found = walk.found() if not walk.wrong else {wrong: walk.way(n) for wrong, n in walk.wrong.items()}
            if found:
                wrong, way = next(iter(found.items()))
                said = f"in the world {name}, after {len(way)} steps: {wrong}"
                break
        unnoticed += not said
        print(f"{'noticed    ' if said else 'NOT NOTICED'} | {rule} | {said}", flush=True)
    print(f"{len(RULES)} rules broken, {unnoticed} not noticed")
    return not unnoticed


if __name__ == "__main__":
    asked = sys.argv[1:]
    sys.exit(0 if (rules() if asked == ["rules"] else weak() if asked == ["weak"] else worlds(asked)) else 1)
