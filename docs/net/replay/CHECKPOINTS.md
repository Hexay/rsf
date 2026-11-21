# replay — checkpoints
Reference for docs/net/REPLAY.md (read its § Which tool first).

## Checkpoints (`regress checkpoint`, `tools/retry.sh`)

```
botfarm repro run <script> --segment 10            # vanilla saves seg-<k>.sav every 10 s in the window
replay regress pin out/botfarm/<run>/r<n> <entry>  # keeps segments.json + every seg-<k>.sav
replay regress checkpoint <entry> (--before <secs | #action> [--user U] | --at-firstdiv) [--span S]
replay regress compare <entry>@<k>                 # its newest run vs the parent's over the same span
tools/retry.sh <entry>@<k> [--watch SPEC] [--no-build]
```
A fix loop replays only the part after the divergence. `checkpoint` (`regress/checkpoint.rs`)
picks the last vanilla checkpoint at least 1 s before the target. The target is seconds after the
window's start, action `#N` of the parent's newest run, or `--at-firstdiv`: the earliest of that
run's first differing action/ForcePosition and its first in-window pinned-draw mismatch
(firstdiv's draws stream). It writes the derived entry `<entry>@<k>` (`@<k>-<j>` with `--span`,
which ends at the first boundary `S` s on, with `--save-end seg-<j>.sav`). The entry opens at
`seg-<n>-<k>` from `seg-<k>.sav` and its store holds reflinks of the parent's files. Its toml is
`out/regress/<entry>@<k>/entry.toml`, outside the gate set until copied into `data/regress/`. Its
ceilings come from its first run, which `checkpoint` prints beside the parent's same span:
`part-only` = actions differing only (or differently) in the part, and how many fall in its first
second. Run it like any entry. `tools/retry.sh` does an incremental locked build of `replay`
(ours runs in-process), `regress run --fresh`, then prints the verdict, `firstdiv` against
vanilla, and `statediff --ab` against the previous retry. Runs are kept as `retry-<worktree>`/`retry-prev-<worktree>`
in the entry's store, outside the prune.

Re-sync (a window opening mid-game, the same path as botfarm's segments, BOTFARM-RUN.md
§ Segments):
- `populate::rejoin`: a preconnected player rejoins while the pins' clock is held. Its
  EnterGame team update and its first re-hold's deploy cooldown are skipped, because vanilla's
  never left.
- `gather::standing` (pins `standing`, tools/replay `standing.rs`): vanilla saves no ore
  hotspots or tree markers. Those alive at the window's start come back with their uids and are
  linked to their nodes, together with the ore streak, the tree's level, last hit, pending
  `StopBonusGame` and bird cycle, read off the client's stream before the window.

Cost (`--fast`, replay only): a 102 s gather window replays whole in 12–16 s, a late part in 3–5 s; ~5 s of
each run is boot and save load. The locked build waits behind the build queue (a retry once took 790 s with a merge queued).
A part's end-state diff is smaller than the whole's: differences made before its
checkpoint are re-synced away. Compare entities with `statediff --ab` of both runs, not counts.
Not re-synced yet: projectiles fired before the checkpoint (`firedProjectiles`), AntiHack state
(the tick path end and its pauses; ours rejects a rejoined client's first ticks as `too_far`), pending invokes other than `StopBonusGame`, live animal
brains (pinned animals re-sync), and clans changed inside the window (the clans db is the
window start's). `firstdiv`'s wire stream sets ours' rejoin against vanilla's in-game traffic at
f0: read past it.
