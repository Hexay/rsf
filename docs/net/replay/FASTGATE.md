# Fast gate: one push → master

Every pushed branch is gated alone and lands on master by itself when it passes. Nothing else writes master. The nightly
(NIGHTLY.md) replays every entry.

## Steps (`tools/fastgate.sh [--dry] <branch> [<sha>]`)
Under `out/coord/.wave.lock`, in the main checkout on a detached HEAD:
1. origin/master, merge the queued sha (`--no-ff`); a conflict fails it. `emit/generated/` never conflicts
   (`.gitattributes` `merge=emitgen`: master's side); `tools/emit-merge-regen.sh` regenerates it when the branch touched
   it or an input, and a second regen must match. To merge master locally the same way: `git config
   merge.emitgen.driver true`, then `tools/emit-gen.sh`.
2. Trailer check (`tools/prepush.sh --trailers`; MERGING.md § Trailers).
3. Docs-only diff (`tools/docs-only.sh`): straight to step 8.
4. `tools/prepush.sh`: clippy, build and unit/vector tests over the touched packages. Only its seconds-long stages (`--pre`)
   when the branch's own prepush passed at this sha, whatever landed since: step 5 compiles the merge, and the nightly
   runs the suite on it. Else it builds `replay` and `botfarm` only when
   the diff touches one of their inputs (`tools/replay_inputs.py touched`).
5. Replay build, skipped when a proof is accepted (its kept replay does steps 6-8), then `tools/replay_inputs.py outside`:
   a tracked file the compile read that step 4 doesn't count fails the push (add it to the script; prove.sh runs the same
   check on its build). Then the det child (`tools/det-build.sh`).
6. Wire-replay sample: a ready full proof of this tree, or of one with the same replay inputs, stands in for it (§ Proof accepted);
   else every entry when the diff touches a risky path (§ Full set); else `tools/ab-needed.sh --tripwire 10 <base> HEAD` (porttags select's picks plus 10 tripwire
   entries; the targeted set plus tripwire when select says ALL; 5 tripwire when nothing is covered), capped
   (§ Sample cap). Runs as `regress run --update`, with one quiet rerun of timeouts (a +1 rise gets its own rerun:
   WIRE-JUDGE.md § Noise); then the branch's `Regress-Accept` trailers are applied. Every entry a trailer names
   joins the sample past the cap (`accept-forced:` in select.txt; a full-set run holds every entry already, so
   forcing changes nothing there); a trailer not applied (the entry passed, or no
   such entry) is an `ACCEPT-UNUSED <entry>: <why>` line in events.log.
7. `tools/wave-judge.sh` (WIRE-JUDGE.md): quarantined, internal and base-fails-too entries are tracked items. Anything
   else wire-visible fails the push.
8. Ratchet commit (data/regress, data/tracked), `tools/bin-archive.sh`, push `HEAD:master` and `HEAD:ballista`, then
   delete the branch unless it was pushed again meanwhile.
9. Off by default, the nightly does both for its tip (NIGHTLY.md): `FG_VECSTATUS=1` runs `tools/vecstatus-after.sh <landed
   sha>` detached (`tools/vector-check.sh` in `../rf-vecstatus`, idle class → `out/vectors-status/<sha>.json`,
   `<sha>.emit.json`, `out/vectors-baseline/<sha>.json`; tips that land meanwhile collapse to the newest; log
   `out/vectors-status/runs.log`), `FG_BASELINE=1` runs `tools/baseline.sh after <landed sha>` (§ Baseline).

Gate priority: `.merge-building.<pid>` during 4-5 and `.merge-pending.<pid>` during 6-7 (LOCKS.md § Gate priority).
Last line, also appended to `out/fastgate/log`: `FASTGATE PASS|FAIL|DRY <branch> <sha> [<s>s] <detail>`; logs in
`out/fastgate/runs/<stamp>-<branch>/`. A `FAIL … infra: …` is the gate's own trouble (fetch, dirty checkout, archive).

## Baseline
`out/baseline/<sha>/` is the fresh full regress of one master commit with its archived binary (`tools/replay-at.sh`), so a
branch's A/B replays only the branch (`tools/prove.sh`, `ab-bytes.sh --baseline`): `table.tsv` (every entry's verdict,
differ, payload≠, state≠), `sums/<entry>.sums` (the hashes ab-bytes compares), `regress.txt`, `commit`, `binary`,
`seconds`, `gate`. The landing gate's own verdicts count: `after` first harvests the gate's run (`out/fastgate/runs/*/head`
= the sha; its regress, retry and accept output, the archived binary's, judged on the tree before the ratchet) into
`.gate-<sha>/`: each PASS/FAIL entry's last line and the sums of a reflink copy of its run dir, or the accepted proof's
sums. The build replays only the rest (all 307 after a full-set or proof-accepted landing, so nothing). `gate` says how
many came from the gate. A run dir pruned before the harvest, or an ERROR, is replayed. The rest runs in the detached
worktree `../rf-baseline`, idle lock class, in 40-entry gate holds, so a gate waits one chunk at most; never under the
wave lock. Tips that land while one builds collapse to the newest; a tip whose only change since a built ancestor is docs
copies it (`from`). Built in `.tmp-<sha>-<pid>` and renamed, so a dir that exists is complete and never changes.
`tools/baseline.sh status <sha>` says `ready`, `building … ETA`, `queued` or `missing`; `newest <sha>` gives the ready
baseline of the sha or its newest first-parent ancestor; `get <sha>` waits for the build that runs, or builds the missing
one itself (one build at a time). Log: `out/baseline/runs.log`.
A build drops the caller's `RSF_REGRESS_*` trial vars (a prove under `RSF_REGRESS_FRAME_GRID=1` still trials the branch
only), except `RSF_REGRESS_TRUTH`: master on that staged dump, kept apart in `out/baseline/truth-<key>/<sha>/`.

## Prove before shipping (`tools/prove.sh`)
One background job after committing: merges origin/master (as ship.sh), regenerates `emit/generated/` as the gate will, runs trailers and quickcheck (a failure ends it there, unbuilt), builds replay once
with the gate's profile and copies it (and its `-physx` child) to `<stamp>/bin/`, then replays the branch side only from
that copy, fresh (the gate's sample by default; `--entries`, `--reach`, `--full`; every entry when the diff hits § Full
set; `--capture <dir>` too), with `tools/prepush.sh` running beside the replays (its cargo builds into the same `target/`,
hence the copy; mem-admit arbitrates its rustcs against the replays; `PROVE_PREPUSH_PREFER=remote-only` runs it on
buildbox). It compares with the merge base's baseline, waits
for prepush and names each missing `Regress-Accept`, `Vector-Skip` or `Pin-Add` trailer. `progress.txt` says how long
prepush ran and how long the proof waited for it. `bin/` is dropped unless a manifest keeps it. When
the merge base has no ready baseline it compares with the newest master ancestor's that has one (`baseline.sh newest`)
instead of waiting: the summary's first line names that sha and how many master commits it doesn't cover
(`uncovered.txt`), whose effects then show as the branch's; the gate still judges against tip. `--exact-base` (and
`--base`) waits for the merge base's own. Summary ≤15 lines: better/same/worse, byte DIFF entries, per-capture
before→after, checks, `ready to ship: yes|no`; files in `out/prove/<branch>/<stamp>/`, last line in `out/prove.log`. A
ready full proof also writes `manifest` (§ Proof accepted). `--ship` runs ship.sh when ready.
A capture master crashes on (no report) shows as `master: crashed (exit N)` with the branch's counts and doesn't block: a
crash fix proves itself on its own capture. The branch crashing blocks.

### Reach (`prove.sh --reach`)
The entries that ran a fn the diff changes, uncapped, without tripwire: `tools/ab-needed.sh <base> HEAD`, i.e. `porttags
select` (REGRESS.md § Selective gate) against each entry's `coverage.json`. Every entry when the diff hits § Full set or
select says ALL (a linked crate without port tags, tools/replay code other than judge code, `data/` outside
`data/regress/`, Cargo files, a change the name graph can't resolve, a changed fn at the base that no coverage holds);
none reached (tests, tooling, judge code, unread data) replays 5 entries drawn from HEAD's sha. At least as strict as the
gate, which samples the same picks under a cap and runs targeted + 10 tripwire on ALL. What it can miss, and what to do:
- Calls the name graph can't see: trait dispatch, a closure or fn pointer stored and called elsewhere, derive-generated
  code (a changed field of a serialized struct changes saves wherever it is saved). Such a diff: `--full`.
- Coverage is each entry's newest plain replay, maybe of another branch's binary: an entry that reaches the fn only on
  master's binary is missed. The nightly runs every entry.
- A new fn is reached only through changed callers, which select on their own; a fn whose `#[hit]` is new selects ALL.
Expect every entry for most server changes: a spawn, save, load or dump path, or a non-port helper the graph climbs to
one, is reached at boot by all of them. It narrows a change confined to port fns only gameplay reaches, and tooling.

## Remote (`prove.sh --remote buildbox`)
The branch side is built (cargo -j 6) and replayed (-j 6) on buildbox by `tools/remote-regress.sh` (via `ab-bytes.sh
--remote`); the summary and checks are the same. Its bytes equal this box's on 305 of 307 entries (2026-12-17), so master's
side stays the local baseline; the host-bound two (PhysX follows the CPU vendor: buildbox is Intel, this box AMD) replay
here with the binary built there, which gives this box's bytes. A new host-bound entry shows as a byte DIFF that
`ab-bytes.sh` here doesn't reproduce: add it to `RREGRESS_LOCAL` in remote-regress.sh. It holds buildbox's one
remote-build slot, so `locked.sh build` stays local meanwhile. Not faster: buildbox is shared and slower per replay
(full set 5054 s there under others' load vs ~1750-2800 s here), so use it when the local gate is contended, not by
default. First run syncs ~30 GB of stores (~9 min), later runs only changes. No `--capture`.

## Proof accepted
A ready full proof (`--full` or a full-set diff, every entry) writes `<stamp>/manifest` (head, tree, merge base, compared
baseline, entries, host, remote, trial env, its ab-bytes dir) and `manifest.sha256` over every result file, and keeps the
replay and `-physx` child it ran in `<stamp>/bin/` (reflinks; an older proof's of that branch go). Only when that replay
finds every entry's outcome cached at the proof's end: a keyed input that moved during the proof would miss them all at
the gate, so the summary says `no manifest, … not cached` instead. A full proof that is not ready only for missing
`Regress-Accept` trailers or a failed prepush writes `wire-only` and its hashes and keeps `bin/`: commit the trailers
(`--allow-empty`) or a fix that touches no replay build input, and run `tools/prove-rejudge.sh`, which checks inputs, merge
base, hashes and trailers, runs prepush when it had failed or the tree differs, and writes the manifest. Before step 5 the gate runs
`tools/proof-accept.sh check <tip>` in its checkout after the merge. The proof is the newest manifest of HEAD's tree, else
(master or the branch moved since the proof, ship.sh re-merged) the newest one whose head HEAD contains and the tip
doesn't. It holds when the hashes match, it was a ready full proof of as many entries (and sums) as here, no trial or
truth variable was set, it ran on this host, its replay is here (a `--remote` proof isn't) and reports the proven head's
clean build, and, for another tree, `tools/replay_inputs.py touched <head>` finds no replay build input changed (the list
step 5 checks complete). Which master commit it compared against doesn't matter: the gate judges its outcomes itself.
Then the proof's replay runs `regress run --update --cached-only` over every entry: its outcomes come from the outcome
cache under its own bytes (REGRESS.md § Outcome cache: binary, data and bakes keyed, so any data, entry or truth change
since misses and falls back) and ratchet and are judged exactly as the gate's own replay's would be, in seconds. So what
lands replays as replayed: the same build inputs (same toolchain files, same host) and the same keyed inputs. Accept trailers and wave-judge's accepts are served from the same outcomes; ratchet, archive,
vecstatus and the baseline (the proof's sums) follow as on any landing; the PASS line ends `proof-accepted
<branch>/<stamp>`; `<run>/proof.txt` notes a tree accepted by its inputs. A proof that doesn't hold, or any entry not cached, runs the gate as usual and logs
`PROOF-FALLBACK <branch> <sha>: <why>` (`<run>/proof.txt`). The nightly replays everything.

## Sample cap
`ab-needed.sh --cap S <times>` hands its picks to `tools/sample-cap.py`, which ranks them by directness and keeps what
fits `FG_SAMPLE_S` (240) s of wall alongside the tripwire; changed tomls are always kept (ranking and estimate: its
docstring). Skipped picks go to `<run>/capped.txt` and, as `<landed sha> <branch> <entries>`, to
`out/fastgate/capped.log`: the nightly names those merges as suspects for a failure in a skipped entry.

## Full set
A change to the judge or the regress runner and its outcome cache would hide every other fault, the nightly's included.
Server code that no sample can predict (clocks, RNG order, saves: a clock change once regressed 9 entries outside a
120-entry sample) waits for the nightly's bisect instead; `prove.sh --full` first when such a change is risky. The path list is `FULL_SET` in
`tools/wire-judge.py`, its one home; `git diff --name-only <base> HEAD | tools/wire-judge.py full` decides. A hit
replays every entry, uncapped, and logs `FULLSET <branch> <sha> <n> entries: <reasons>: <path> (+N more)` in
`out/fastgate/events.log`.

## Queue (`tools/fastgate-queue.sh`)
- `enable` / `disable`: main's switch (`out/fastgate/enabled`). While enabled, `tools/ship.sh` queues every push it
  makes (`add <branch>`). A branch already queued keeps its place at the new sha, so a re-push needs no rename.
- `start` / `stop` / `status` / `once` / `ls` / `rm`. The daemon runs a copy from `out/fastgate/bin/` and gates the
  queue's head, one at a time; `stop` waits for the running gate, then logs `STOPPED`. A change to the scripts takes
  effect after a stop and start.
- A PASS or FAIL dequeues that sha; a push that came in during its gate runs next. An infra failure disables the gate
  and keeps the push queued. A push refused because master moved stays queued.
- Events: `out/fastgate/events.log` (QUEUED START PASS FAIL REQUEUED STOP STOPPED ENABLE DISABLE; NOISE, FULLSET and PROOF-FALLBACK from the gate,
  NIGHTLY lines too).

Truth and regress store installs run with the queue stopped: MERGING.md § Installs.
