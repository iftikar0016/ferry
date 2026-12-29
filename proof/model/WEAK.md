# The eight weak spots of Ferry 0.6.0, with their places in the code

Found by [`walk.py`](walk.py). "Seen" means on real servers, with the released Ferry 0.6.0 and virtax 0.1.25 ([run](https://github.com/iftikar0016/ferry/actions/runs/52464541920)).

## Mended: the three that were seen

1. **`command`, seen, both commands at the first try.** `ferry move` or `ferry visit` is ended between `record.keep()` (or `visit.keep()`) and the start of its service. The record has no service. `moves_already` and `is_on` refuse for ever, and nobody carries out `--end` or `--home`. **Mended:** from the record to the start of the service no signal ends the command (`Asks`), and none reaches the `systemctl` it calls. An ended `ferry visit` leaves nothing, and a Ctrl-C to `ferry move` asks the machine to stay, as it does later. When the service does not start, its record goes. What a command leaves that was killed outright says itself that it never began, and `ferry visits --home` or `ferry moves --end` takes it away, also what 0.6.0 left. Test: [`begins.sh`](begins.sh).
2. **`started`, seen 2 of 2.** The power goes after `visit.now(Away)` and before the first round, so `Shadow::has_settled` is false. `go_on` in `visiting/stay.rs` writes `Laid`, and `starts` starts only what is `Stopped`. But virtax holds it (`Paused`). Ferry says "It starts anew here", ends the visit, and the machine stays paused. `vx machine resume` helps. **Mended:** `starts` has a paused one stopped first, and then starts it. Test: [`cut.sh left`](cut.sh).
3. **`onward`, the copy woke up 1 of 1.** `move_` in `moving/mod.rs`: `moves_already` looks only at records with `old`. A machine whose new-side record still says `Go` can move on. When that program is started again, `runs` in `moving/new.rs` resumes the copy that has been given away since. The second move's `is_gone` mutes it; after a power cut there it can be heard until `keep_way`. That power cut was not tried. **Mended:** `ferry move` waits up to 30 s until a machine that has just come is noted as running, and refuses after that (`has_come`). Test: [`onward.sh`](onward.sh).

## Not mended: the five that were found in the model only

The changes are proposals: they were tried in the model only (`python3 proof/model/walk.py weak` shows the shortest way to each).

4. **`shut`, not seen in 4 cuts:** Ferry stopped the machine each time before virtax had it running. The power goes between `machine.start()` in `taken` and the pause. virtax wants it running and starts it from its old disk, and the rules of `Shut` and `is_gone` went with the power. The same for an old copy that somebody woke after a move. Change: rules that are laid before virtax's worker starts, as `ferry-front-silent` does it for a front.
5. **`goes`, not tried.** `goes` in `visiting/elsewhere.rs`: Ferry is killed between `record.keep()` and `visit.keep()` with `goes_to`. The same kind of leftover as in 1. Also in `stayed`, between `now(Stays)` and `begin`. Change: note `goes_to` first; and in `goes_on` begin the service of a record at `Stays` that has not been told.
6. **`ended`, not tried.** `round` in `visiting/tab.rs` lays the last round, and `away` in `stay.rs` notes `visit.ended` a moment later. Killed in between, the machine goes on at home as if it had not switched itself off. Change: keep how it ended in the same step as the round.
7. **`looked`, not tried.** `opens` in `stay.rs` looks at the old one, and `taken` stops it a moment later. What it writes when somebody wakes it in between is not undone. Change: look once more when it is stopped.
8. **`flushed`, not tried.** `lay` in `moving/new.rs` calls `written_out` only for the large rounds. A power cut at the new server seconds after a move can take the last changes, as virtax itself does with any write. Change: `written_out` before `Ready`. It costs time while the machine is held still.

One more small thing: after `New::Never` the new server takes its line away at once, while after `Over` it waits two seconds. If that answer is lost, the old one asks until somebody says `ferry moves --end`.

Two checks in the code are not needed for the two rules, says the model: `undisturbed`, which protects how the memory is copied, and that is left out here; and the token `who`. Neither should go for that reason.
