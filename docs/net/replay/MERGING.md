# replay — merging and attribution
How main's waves judge a pushed branch. Fix agents need § Declared entries and § Bisect only.
v2 replaces waves with one push at a time once main switches over: FASTGATE.md.

## Merging (`tools/merge-regress.py`, `tools/merge-wave.sh`)

`.gitattributes` sends `data/regress/*.toml` through a merge driver, so these files never stop a
merge. One-time per clone (worktrees share it):
`git config merge.regress.driver 'python3 -I tools/merge-regress.py %O %A %B'`. It keeps ours'
values, adds keys only theirs has, takes the lower of each `max_*` (unless a side raised it above
the merge base with a new `accepted` reason: that raise stays) and the union of `accepted` and
`absent`. The result may be tighter than the merged code meets; the wave script re-measures:

```
tools/merge-wave.sh [--push master] [--test] [-j 2] <branch>…   # from the receiving checkout
```
It merges each branch (origin/<branch> if pushed; a code conflict skips that branch), builds once
(build lock), `regress run --update` once (gate lock), then for failing entries applies the
branches' commit trailers `Regress-Accept: <entry>: <reason>` as `--accept "<reason> [<branch>]"`.
All pass: it commits the ratchet (and pushes with `--push`). Else `out/merge-wave/<stamp>/attribution.md`
lists, per failing entry, each branch's committed ceilings and the failing entries replayed with
each branch worktree's own `target/sim/replay` (and the base's `out/bin/<base>/replay`), so the
branch whose numbers moved is named without a rebuild.

### Retries

Before any blame, `tools/wave-judge.sh` takes quarantined, internal-only (state≠/probes≠) and base-fails-too
entries off the failures, as tracked items (docs/net/replay/WIRE-JUDGE.md). Attribution is `tools/wave-attribution.sh`.

A failure pinned on some but not all merged branches drops those and re-runs the wave (merge, gate,
regress) on the rest from the same base; the failed try's logs move to `<wave>/try<n>/`. Pinned:
a fixgate stage failure on the branches whose diff holds a file its log names (`-->`, `panicked at`);
a regress failure on the branches whose own worktree binary fails an entry the base binary passes
(the attribution above; a one-branch wave is that branch). Each dropped branch gets
`WAVE FAIL <branch> <check>: <detail>`, which merge-batch prints as `NOT LANDED <branch>: …`. Nothing
pinned, or every branch pinned: the wave fails and the rest get `WAVE FAIL <branch> held: …`.

### Docs-only waves

When the merged tree's diff against the base passes `tools/docs-only.sh <base>` (every path is `*.md`
or under `docs/`/`research/`, and none is named by an `include_str!`/`include_bytes!`), the wave skips
build, tests, clippy and regress: the base's binary, outcomes and coverage stand. It copies the base
wave's `coverage.json` (for `porttags progress`), writes `head` and pushes; `tools/merge-batch.sh`
still runs its trailer/lint preflight and verifies ancestry. Anything else runs the full gate.

### Byte ratchet (`tools/wave-hashes.sh`)

After its regress (and retry/accept runs, a later run dir winning) the wave hashes every entry's
outputs (`*.jsonl`/`*.sav`/`*.json`, not `report.json` or `coverage.json`; randlog `at` and det-spawns
`site` without line numbers: the only file:line strings in run dirs) into
`<wave>/hashes/<entry>.sums`, diffs them against the nearest first-parent master that has
`out/wave-hashes/<sha>/` (docs-only waves store none) and prints `bytes: N of M entries changed vs
<sha> (wave: <branches>)` plus up to 8 `changed <entry>: <files>` lines (all in `<wave>/bytes.txt`).
A PASS stores them as `out/wave-hashes/<head>/` (newest 200 kept). A cached verdict has no run dir,
so that entry goes unhashed. Runs are leased (`RSF_REGRESS_LEASE`) until the wave exits.

### Declared entries (`tools/wave-declared.sh`)

The wave judges bytes; agents don't A/B (user, 2026-12-10). A branch lands when regress passes: no det exact
prefix shrinks, no state≠ past a non-det entry's ceiling (`Regress-Accept` only for a deliberate raise).
A green wave's changed entries are then checked against what its branches declared (`<wave>/declared.txt`):
- `AB-Entries: … changed: e1,e2` (`tools/ship.sh --det`) and `Regress-Accept: <e>:` declare their entries; any other
  branch declares none; a truth install (`--install`) declares every entry and the check passes.
- A branch with `Oracle-Proof` and no AB-Entries declares what its `porttags select base..branch` picks (§ Oracle
  proofs); the wave log stamps `oracle-proof <branch> moved: <entries>`.
- An undeclared mover's suspects: the branches whose select picks it, else those whose select says ALL, else
  every branch of the wave. Non-det movers rerun once `--fresh` (`declared-rerun.txt`); one whose rerun doesn't
  repeat its bytes is nondeterminism and names nobody. Det movers skip it (lockstep). Over `WAVE_RERUN_ALL` (40)
  non-det movers, only `tools/wave-rerun-sample.sh`'s 30 rerun (20 flakiest by past reruns, 10 seeded by the wave id;
  stamped); the rest count as repeating. A wrong blame there costs a review note, never a verdict.
- Movers land. Each suspect branch gets `<wave>/moved-<branch>.txt` (entry, files moved, state≠ before→after, why
  it's theirs) and `WAVE MOVED <branch>: N entries (<report>)` (daemon event `MOVED`; `out/merge-wave/moved.log`).
  The owner reviews it after landing, then follows up or reverts. A mover no select picks also prints
  `WAVE WARN select-miss <entries>` (`out/merge-wave/select-miss.log`, `tools/select-audit.sh`).
  Read run dirs with `statediff --ab`.

### Oracle proofs

A fn-level fix proven bit-exact against vanilla by the mono-oracle may carry, instead of an agent A/B:
`Oracle-Proof: <Type.Method>: <N> inputs, 0 mismatches (tools/mono-oracle <cmd>)` (one line per proven method,
N ≥ 1; user-approved 2026-12-08).
- `prepush.sh` (and merge-batch's `--trailers` preflight) accepts it only when the branch's diff, under
  `porttags select --strict`, is port fn bodies alone and every changed port tag is a proven method; otherwise drop
  the line and let the wave judge. A branch that also has AB-Entries is judged by the A/B.
- The wave's full regress is the safety net: the entries the proof's select picks count as declared (§ Declared
  entries), so a move there doesn't hold the branch, and the wave log lists what it moved.
- Malformed (no `Type.Method`, 0 inputs, any mismatch, no `(tools/mono-oracle <cmd>)`) fails the trailer check.

### Truth installs (`tools/truth-install.sh`)

Staged truth goes into `out/truth/26139947/` only inside a wave: `merge-batch.sh --install PIN=STAGE_REL`
(new files) or `--install-changed` (also replaces one, keeping `<f>.bak-<stamp>`) passes it to `merge-wave.sh`.
The wave installs it in its own gate hold just before its regress, so the `ab-bytes.sh --seed` that follows keys
the wave binary's outputs on the installed state and A/Bs against that master skip their A side (the key hashes
bake paths, sizes and mtimes; an install after the wave would leave master with no seed). A dropped branch's files
come back out before the retry, and everything comes out if the wave doesn't land (old file and mtime restored).
Never cp into `out/truth` by hand.

### Regress installs (`tools/regress-install.sh`)

A re-pin changes an entry's inputs with its toml, so it is made off the shared store: `regress pin-det` (or `pin`)
run with a staging root as cwd, whose `out/` links every shared child but a real `out/regress`, and
`RSF_REGRESS_SET` at the branch's `data/regress` (the store path is cwd-relative). Right before the branch's wave,
main runs `tools/locked.sh gate tools/regress-install.sh apply <stage root> <entry>…` from its checkout: it refuses
unless each current store still matches master's toml, then swaps the staged stores in (old ones to
`out/regress-backup/`). `revert <stage root>` puts them back if the branch doesn't land. Never write a pinned
entry's store in `out/regress` from a branch.

The day's combined det re-pin is one command: `tools/det-repin.sh <list>` (list format and steps in its header;
`--dry` first). It stages every det entry in `out/det/repin-<date>`, with a private `out/physics` for any listed
physics file, and ships `fix-repin-<date>`. Its last lines are the `repin-wave.sh` command for main.

### Wave daemon (`tools/wave-daemon.sh`)

Waves run back to back from main's queue (user-approved 2026-12-09, review § 4 T2). Main alone queues a pin
(`wave-daemon.sh add <branch>[@sha]`), after judging its accepts and declared entries; installs stay main's solo
`merge-batch.sh --install` waves (`add --install` is refused). `start` runs a copy from `out/wave-daemon/bin/`
(merge-batch resets the main checkout); `stop` ends it after the running wave; `pause`/`resume`; `status`;
`once --dry` prints the plan. State and events: `out/wave-daemon/` (`queue.txt`, `events.log`, `waves/<stamp>.log`).
- Before a wave: an agent's waiting gate request goes first (`GATE-FIRST`, until its `got gate`, ≤1 h). Then
  `tools/wave-checks.sh`: the `out/coord/merge-batch.sh` copy matches origin/master's, `git status --porcelain` is
  clean, ≥100 GB free; a failure pauses (`PAUSE <why>`). Per pin: a tip pushed since main queued it doesn't run
  (`STALE`); `git merge-tree` exit status against master and against each earlier pin (`CONFLICT <a> <b>`: the
  earlier-queued pin runs, the other stays queued).
- One `merge-batch.sh --no-wait` with every runnable pin. `VERIFIED`/`LANDED` → `LANDED`; a blamed pin → `HELD`;
  a regress (ceiling) or bytes failure → `NEEDS-MAIN` (main judges accepts); `held: … re-queue` stays queued;
  `WAVE MOVED`/`WARN` lines are copied. Each leaves the queue except the stayers; main re-adds after a fix.
- An unattributed failure in any stage but regress (`no single branch named`) bisects: the next wave runs the first
  half of those pins (`BISECT <first> | <rest>`), the rest stay queued; a single pin's failure names it.

## Bisect (`tools/regress-bisect.sh`)

```
tools/regress-bisect.sh <entry> <good-sha> <bad-sha>
```
Walks the first-parent chain good..bad, groups commits that leave the binary's inputs (`crates`,
`tools/replay`, `tools/capdiff`, `Cargo.*`) alone into one step, and bisects the steps with the
archived binaries `out/bin/<sha>/replay` (`merge-wave --push` archives each pushed
master binary through tools/bin-archive.sh, then its physx build as `out/bin/<sha>/replay-physx` through
tools/bin-archive-physx.sh, detached (it queues for a build slot; log `<wave>/physx-archive.txt`); tools/bin-prune.sh keeps the newest 15 plus every one still
referenced: the last 48 wave heads, any a live process names, any a queued A/B hardlinked). Only when no archived binary is left in the
range does it build the middle step (build lock, worktree `../rf-bisect`) and archive it. One
replay at a time, so no gate lock. Every binary is judged by this checkout's `data/regress/<entry>.toml` (outcomes cached per binary); an
ERROR (an old binary on a newer bake or toml) skips that step. Output: `FIRST BAD <sha> <subject>`
and the entry's `report.txt` diff, last good vs first bad (`DIFF_LINES`, 80).

## Wave attribution (`tools/wave-attrib.sh`)

```
tools/wave-attrib.sh out/merge-wave/<stamp> [--merged SHA] [--entries "a b"] [--no-bisect]
```
For a failed merge wave: the merged sha is build.txt's `gate <sha>` (else `--merged`), the base
and pin shas come from its first-parent merges named by the wave's `merge-*.txt`, the entries are
regress.txt's FAIL/ERROR/MISSING less trailer-accepted ones. It builds base, merged and base + each
pin (fixed-date merges in worktree `../rf-attrib`, `git reset -q --hard` before every checkout;
build lock, `nice -n 10`, `-j 4`, one at a time) and caches binaries by their inputs' tree ids
(BIN_PATHS above) in `out/attrib/bin/<key>/replay` (`out/bin/<sha>` is used when there). Runs
serialize on `out/attrib/.wave-attrib.lock` (both worktrees are shared), and a build whose worktree
is no longer clean at its sha afterwards is not cached (a concurrent run's tree makes pins read as flakes). Every
binary runs the entries with `regress run -j 2` (no gate lock, no `--update`) in worktree
`../rf-attrib-judge` at the merged tree, so all are judged by the failing tree's tomls; an entry
that timed out is re-run once alone. A pin moves an entry when its numbers differ from base's.
A pin that alone moves some entries is bisected over its first-parent commits (base..pin, steps
grouped like regress-bisect, each built as base + the step's first commit, or, when that merge
conflicts (a pin whose later commit merged master), as base + the pin's tip with its own later
non-merge commits reverted (`revert_onto_base`); bad = any of those
entries FAILs; numbers off base's are no test: earlier commits move entries the other way). Output: `<wave>/attribution-auto.md` (table of the fields that
differ from base, verdict per entry, bisect steps), runs and logs in `out/attrib/<stamp>/`; each
entry's replay run dir (report, watch, draw logs) for base, merged and every pin in
`out/attrib/<stamp>/runs/<label>/<entry>/` (~50 MB each, `RUNS=0` keeps none; bisect steps' aren't
kept; a label whose binary another label already ran has a cached outcome and no run dir), ready for `replay firstdiv`/`statediff --ab` between labels.
Background it: a 3-pin wave with a bisect is ~1 h when nothing is cached.
