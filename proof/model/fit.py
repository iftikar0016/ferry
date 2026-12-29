#!/usr/bin/env python3
"""Whether what Ferry really did in the kill trials is something that the model allows.

    fit.py                all recordings in the folder `recordings`
    fit.py OLD [NEW]      two journals of the servers of the trials, as record.sh makes them: one line `unit TAB message` each
    fit.py ... --shows    says each step as it is read, too
    fit.py ... --spoils   leaves out each step of each recording once, doubles it, and has it change places with the next, and says how many of
                          these spoiled recordings are noticed
    fit.py --ends [--front] LOG...  only how each trial of proof/move/trials.sh or proof/front/trials.sh ended, from the output of older runs: where the
                          journal was not kept, this is all that can be compared

Ferry and systemd say in their journal nearly every step that the model has. For each trial this looks for one way through the
model on which exactly these steps come, in the order in which each server said them, with a kill where it was killed. What the
journal does not say (a word that got lost, a pause that virtax was asked for) may happen in between; what it would have said may not.
So a step that is missing, that comes twice or too early is noticed. The lines `OK | trial | where |` of the trials' own output, in the
file OLD.said, say how each has to end."""

import glob
import os
import re
import sys

from model import World, Wrong

# What the journal says, and the step of the model that it is. The first that fits counts.
STEPS = [
    # systemd
    (r"^Started ferry-visit", "visit: started"),
    (r"^Started ferry-move", "{side}: started"),
    (r"^ferry-visit-\w+\.service: Main process exited|^Stopping ferry-visit", "visit: ended"),
    (r"^ferry-move-\w+\.service: Main process exited|^Stopping ferry-move", "{side}: ended"),
    # the old server
    (r" is held still for a moment, to see what it needs$", "old: writes: holds, to look at it"),
    (r"s  it was held still for [\d.]+ s to look at it$", "old: lets it go on after the look"),
    (r" runs, and the new server is asked whether it can go on there$", "old: writes: copies"),
    (r" is copied while it runs$| is sent to the new server while it runs in the tab$", "old: copies it while it runs"),
    (r"s  it is paused$", "old: holds it still"),
    (r"s  the new server has all of it$", "old: hears that all of it is there"),
    (r" is given to the new server$", "old: writes: GONE"),
    (r" runs on the new server(,|\.)", "old: writes: runs there"),
    (r" goes on here again$", "old: writes: holds, it goes on here again"),
    (r" runs on here, and nowhere else: | did not go there: ", "old: writes: stays"),
    (r"^Nothing of .* goes through this server any more", "old: says that it is over, and writes: over"),
    # the new server
    (r" comes from its old server$", "new: writes: copies"),
    (r" is here, held still$", "new: writes: ready"),
    (r" is this server's now(: somebody here said so)?$", "new: writes: GO"),
    (r" has nothing at its old place any more$", "new: writes: over"),
    # a visit
    (r"^A tab is there, and ", "tab: comes"),
    (r" is held still for its last changes, [\d.]+ s after the tab came$", "visit: writes: holds"),
    (r" is held still for its last changes$", "old: writes: holds"),
    (r" is the tab's$", "visit: writes: AWAY"),
    (r"^Somebody let .* go on here, though it is away", "visit: sees the old one run, and holds it still"),
    (r"s  the tab has all of it$", "visit: gives it to the tab"),
    (r"s  the old one is stopped$", "visit: has virtax stop the old one"),
    (r"s  ferry has its place$", "visit: has its empty place"),
    (r"s  its port leads to the tab again$", "visit: leads its packets to the tab again"),
    (r"s  its place is filled$", "visit: lays all that it knows"),
    (r"s  virtax has it$", "visit: gives it to virtax, held still"),
    (r" is home, held still$", "visit: writes: HOME"),
    (r" runs here again, and was held still for ", "visit: writes: over"),
    (r" went from the tab to another cluster", "visit: writes: over"),
    (r" and its disks are as (it|they) ", "visit: writes: LAID"),
    (r"(started itself|It starts) anew here, from its disks|and is stopped here$| stayed here$", "visit: writes: over"),
    (r" runs on here: ", "visit: writes: waits"),
    (r" runs here$", "new: writes: runs"),
]
# What it says besides, which is no step of the model.
BESIDES = (
    r"^(Starting|Stopped|Finished) |Deactivated successfully|Consumed |Scheduled restart|Failed with result|^Reloading|^ferry: |^Error: |^Caused by:|^    |^\s*$|^trial: "
    r"|s  (round |its state is taken|its last changes are there|its disks are|virtax |a look at|its last round is here|it runs already|round|\d+ rounds)"
    r"| can move as it is, to | writes faster than | does not answer| says nothing| does not go on yet| still needs this server| runs in the tab, and was held| comes home"
    r"| has switched itself off in the tab$| did not go to the other cluster| goes on from the last whole round|^This server was started again| waits for its tab$|^proved: | cannot come as it is| runs on the new server as well| could not come back| would not take it back from that tab"
)
# Where the program stands when a trial strikes: what the model has done last by then.
PLACES = {
    "old-begun": "look", "old-looks": "look-resume", "old-asked": "offer", "old-offered": "offered", "old-copied": "copies", "old-holds": "pause",
    "old-paused": "gather", "old-sent": "last", "old-given": "ready?", "old-gone": "mute", "old-told": "runs?", "old-runs": "sends",
    "new-offered": "fill", "new-made": "made", "new-placed": "last?", "new-came": "came", "new-settled": "settled", "new-ready": "is-ready",
    "new-told": "listens", "new-resumed": "resumed", "new-runs": "is-running",
    "visit-came": "copies", "visit-copied": "copies", "visit-sent": "copies", "visit-paused": "save", "visit-away": "opens-tab", "visit-runs": "stay",
    "visit-stays": "stay", "home-stopped": "ask e-ask", "home-held": "has e-has", "home-filled": "calls settle e-laid", "home-last": "follow",
    "home-settled": "home", "home-home": "lets", "home-resumed": "over", "home-laid": "starts",
    "old-led": "offer", "new-reaches": "listens", "else-offered": "offered", "else-last": "last", "else-ready": "check", "else-gone": "go",
    "else-kept": "goes-too", "else-stays": "stayed-begins", "home-looked": "shut e-stop", "home-let-go": "look-again e-look-again",
}
ENDS = {"stays at the old server": 0, "home": 0, "runs at the new server": 1, "the new server": 1, "both awake, on purpose": 1}


def said_by(who, what):
    """The step's name as `STEPS` has it, or None when the journal says nothing of it."""
    if who == "!kill":
        return "visit: ended" if what.startswith("the visit") else "old: ended" if what.startswith("the old") else "new: ended"
    who = who.lstrip("!?").split()[0]
    if what.startswith("is started"):
        return f"{who}: started"
    name = f"{who}: {what}"
    return name if name in NAMES else None


NAMES = {name for _, name in STEPS}


def reads(path, side, notes):
    """The trials of one server: for each its unit's number, its machine and its steps."""
    trials, now = [], None
    of = {}
    for line in open(path, errors="replace"):
        unit, _, says = line.rstrip("\n").partition("\t")
        found = re.search(r"ferry-(move|visit)-([0-9a-f]{8})", unit)
        if not found:
            continue
        kind, number = found.groups()
        if number not in of:
            # A move that a visit began belongs to it.
            if side == "old" and kind == "move" and now and now["visit"] and not now["move"]:
                now["move"] = number
            else:
                now = {"visit": number if kind == "visit" else None, "move": number if kind == "move" else None, "steps": [], "name": None, "trial": None}
                trials.append(now)
            of[number] = now
        one = of[number]
        struck = re.match(r"trial: (\S+) (kill|cut|run)", says)
        if struck:
            one["steps"].append(f"at {struck[1]}")
            one["trial"] = says[7:]
            continue
        for pattern, name in STEPS:
            if re.search(pattern, says):
                one["steps"].append(name.format(side=side))
                break
        else:
            if re.search(BESIDES, says):
                continue
            if side == "new":
                # Why it does not come is said in other words each time.
                one["steps"].append("new: writes: stays")
                notes.append(f"read as `stays`: {says}")
            else:
                notes.append(f"NOT READ: {says}")
    return trials


NAMES.add("new: writes: stays")


def fits(world, first, streams, ends):
    """A way through the model with exactly these steps. Answers whether there is one, how far it got and what came then."""
    todo, seen, far = [(first, 0, 0)], {(first, 0, 0)}, (0, 0)
    while todo:
        state, a, b = todo.pop()
        if a + b > sum(far):
            far = (a, b)
        if a == len(streams[0]) and b == len(streams[1]) and ends(state):
            return True, far
        # Where a trial struck is no step: the program only has to stand there.
        for side, at in ((0, a), (1, b)):
            if at < len(streams[side]) and streams[side][at].startswith("at "):
                step = streams[side][at][3:]
                stands = {state.visit.at} | {m.at_new if side else m.at_old for m in state.moves}
                if stands & set(PLACES[step].split()):
                    node = (state, a + (side == 0), b + (side == 1))
                    if node not in seen:
                        seen.add(node)
                        todo.append(node)
        for who, what, after in world.steps(state):
            name = said_by(who, what)
            x, y = a, b
            if name:
                if name.startswith("new"):
                    if b == len(streams[1]) or streams[1][b] != name:
                        continue
                    y += 1
                else:
                    if a == len(streams[0]) or streams[0][a] != name:
                        continue
                    x += 1
            node = (world.without_the_unheard(after), x, y)
            if node not in seen:
                seen.add(node)
                todo.append(node)
    return False, far


def world_of(trial, visit, move):
    """What can happen in this trial: only what its script does."""
    return World("fit", "", moves=1 if move else 0, visit=visit, kill=True, wakes="resumed" in trial, false_word="taken" in trial)


def ends_of(trial, front):
    """Where the machine can be in the end when Ferry is killed or its line is cut at this step, and nothing else happens."""
    step, how = trial.split()[:2] if " " in trial else (trial, "")
    world = World("ends", "", front=front, false_word="taken" in trial, wakes="resumed" in trial)
    place, side = PLACES.get(step), step.split("-")[0]
    first = (world.begins(), place is None)
    todo, seen, found = [first], {first}, set()
    while todo:
        state, struck = todo.pop()
        m = state.moves[0]
        if struck and world.is_settled(state) and m.old:
            found.add("new" if state.copies[1].phase == "runs" else "old")
        nexts = []
        try:
            for who, what, after in world.steps(state):
                if who[0] != "!" or "ferry move" in what and not m.old or "lets the old" in what:
                    nexts.append((after, struck))
        except Wrong:
            pass  # somebody's word was wrong, as that trial wants it
        if not struck and (m.at_new if side == "new" else m.at_old) in place.split():
            nexts.append((state if how == "cut" else world.new_ends(state, 1) if side == "new" else world.old_ends(state, 1), True))
        for after, now in nexts:
            node = (world.without_the_unheard(after), now)
            if node not in seen:
                seen.add(node)
                todo.append(node)
    return found


def older(paths, front):
    """Compares how the trials ended with how they may end."""
    count = only = wrong = 0
    known = {}
    for path in paths:
        for line in open(path, errors="replace"):
            words = line.rstrip("\n").split(" | ")
            if words[0] not in ("OK", "WRONG") or len(words) < 3 or not re.search("(old|new) server|both awake", words[2]):
                continue
            trial, where = words[1], "old" if words[2].startswith("stays") else "new"
            may = known.setdefault(trial, None) or ends_of(trial, front)
            known[trial] = may
            count, only, wrong = count + 1, only + (may == {where}), wrong + (where not in may)
            if where not in may:
                print(f"DOES NOT FIT | {trial} | {words[2]} | the model allows: {', '.join(sorted(may))}")
    print(f"{count} trials ended as the model allows, {wrong} did not; for {only} of them it allows no other end")
    return not wrong and count


def main():
    if "--ends" in sys.argv:
        return older([one for one in sys.argv[1:] if not one.startswith("--")], "--front" in sys.argv)
    paths = [one for one in sys.argv[1:] if not one.startswith("--")]
    if paths:
        return compares(paths, "--shows" in sys.argv)
    good = True
    for old in sorted(glob.glob(os.path.join(os.path.dirname(os.path.abspath(__file__)), "recordings", "*.old"))):
        print(f"== {os.path.basename(old)[:-4]}")
        new = old[:-4] + ".new"
        good &= compares([old, new] if os.path.exists(new) else [old], "--shows" in sys.argv)
    return good


def compares(paths, shows):
    """Compares the journal of one server, or of two, with the model."""
    notes, wrong = [], 0
    old = reads(paths[0], "old", notes)
    new = {one["move"]: one for one in reads(paths[1], "new", notes)} if len(paths) > 1 else {}
    try:
        results = [line.split(" | ") for line in open(paths[0] + ".said", errors="replace") if re.match(r"(OK|WRONG) \| ", line)]
    except FileNotFoundError:
        results = []
    if results and len(results) != len(old):
        print(f"NOTE: {len(old)} trials in the journal and {len(results)} results: they are not joined")
        results = []
    count = 0
    spoiled = noticed = 0
    for n, one in enumerate(old):
        there = new.get(one["move"], {"steps": [], "trial": None})
        # The new server's service begins with `ferry receive`, before anything of the model.
        beyond = there["steps"][1:] if there["steps"][:1] == ["new: started"] else there["steps"]
        result = results[n] if results else None
        trial = result[1] if result else one["trial"] or there["trial"] or "none"
        where = ENDS.get(result[2]) if result else None
        world = world_of(trial, bool(one["visit"]), bool(one["move"]) or bool(beyond))
        ends = lambda s: where is None or (s.copies[1].phase == "runs") == bool(where) and (where == 1 or s.copies[0].phase == "runs")
        if one["move"] and not beyond:
            print(f"NOT COMPARED | {trial} | the new server's journal says nothing of move {one['move']}")
            wrong += 1
            continue
        good, (a, b) = fits(world, world.begins(), (one["steps"], beyond), ends)
        count += len(one["steps"]) + len(beyond)
        print(f"{'FITS' if good else 'DOES NOT FIT'} | {trial} | {len(one['steps'])} + {len(beyond)} steps" + (f" | {result[2]}" if result else ""))
        if shows or not good:
            for side, steps, at in (("old", one["steps"], a), ("new", beyond, b)):
                print("\n".join(f"      {side} {'>' if k == at and not good else ' '} {step}" for k, step in enumerate(steps)))
        wrong += not good
        if "--spoils" in sys.argv:
            for side, steps in enumerate((one["steps"], beyond)):
                for at in range(len(steps)):
                    ways = [steps[:at] + steps[at + 1 :], steps[: at + 1] + steps[at:]]
                    if at + 1 < len(steps) and steps[at] != steps[at + 1]:
                        ways.append(steps[:at] + [steps[at + 1], steps[at]] + steps[at + 2 :])
                    for way in ways:
                        spoiled += 1
                        noticed += not fits(world, world.begins(), (way, beyond) if side == 0 else (one["steps"], way), ends)[0]
    if spoiled:
        print(f"{spoiled} spoiled recordings, {noticed} of them noticed")
    for note in sorted(set(re.sub(r"\d+", "N", note) for note in notes)):
        print("NOTE:", note[:200])
    unread = sum(note.startswith("NOT READ") for note in notes)
    print(f"{len(old)} trials, {count} steps compared, {wrong} do not fit, {unread} lines not read")
    return not wrong and not unread and bool(old)


if __name__ == "__main__":
    sys.exit(0 if main() else 1)
