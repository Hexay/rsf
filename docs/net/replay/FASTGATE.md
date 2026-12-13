# Fast gate: one push → master

v2's merge path (user, 2026-12-12; research/porting-workflow-v2.md § Lines → gate). Every pushed branch is gated alone
and lands on master by itself when it passes. No batching, no agent A/B. The nightly (NIGHTLY.md) replays everything.

## Steps (`tools/fastgate.sh [--dry] <branch> [<sha>]`)
Under `out/coord/.wave.lock` (so never beside a merge wave), in the main checkout on a detached HEAD:
1. origin/master, merge the queued sha (`--no-ff`); a conflict fails it. `emit/generated/` never conflicts
   (`.gitattributes` `merge=emitgen`, driver `true`: master's side). `tools/emit-merge-regen.sh` then regenerates
   it when the branch touched it or an input, and commits. A second regen must match, or the gate fails. To merge
   master locally the same way, run `git config merge.emitgen.driver true`, then `tools/emit-gen.sh`.
2. Trailer check (`prepush.sh --trailers`).
3. Docs-only diff (`tools/docs-only.sh`): straight to step 8.
4. `tools/prepush.sh`: clippy, build and unit/vector tests over the touched packages. This takes seconds when the
   branch's own prepush passed the same tree (`out/prepush-pass/<key>`), which is the case whenever the branch
   merged the current master before it shipped. It builds `replay` and `botfarm` (so rsf-server) only when the diff
   touches one of their inputs (`tools/replay_inputs.py touched`: their packages' path-dependency closure, cargo
   config, the compile scripts): otherwise the gate that landed the merge base already built and tested them.
5. Replay build (`-p replay`, local, LOCK_PRIO), then `tools/replay_inputs.py outside`: a tracked file the compile
   read that step 4 doesn't count fails the push (add it to the script). Then the det child.
6. Wire-replay sample: `tools/ab-needed.sh --tripwire 10 <base> HEAD` (porttags select's picks plus 10 tripwire
   entries; the targeted set plus tripwire when select says ALL; 5 tripwire when nothing is covered). It runs as
   `regress run --update`, with one quiet rerun of timeouts, and the branch's `Regress-Accept` trailers are applied.
   The picks are capped (§ Sample cap).
7. `tools/wave-judge.sh` (WIRE-JUDGE.md): quarantined, internal and base-fails-too entries are tracked items. Anything
   wire-visible fails the push.
8. Ratchet commit (data/regress, data/tracked), `tools/bin-archive.sh` (for bisects), push `HEAD:master` and
   `HEAD:ballista` (as merge-batch), then delete the branch unless it was pushed again meanwhile.
9. Detached, after the gate is done: `tools/vecstatus-after.sh <landed sha>` (`FG_VECSTATUS=0` skips it) runs
   `VECTOR_CHECK_EMIT=1 tools/vector-check.sh` on the new tip in `../rf-vecstatus`, nice 19, no lock priority →
   `out/vectors-status/<sha>.json` + `<sha>.emit.json`, so `porttags progress` has a status per master sha. Tips that
   land while one runs collapse to the newest. Log: `out/vectors-status/runs.log`.

Gate priority: `.merge-building.<pid>` during 4-5 and `.merge-pending.<pid>` during 6-7 (LOCKS.md § Gate priority).
Last line, also appended to `out/fastgate/log`: `FASTGATE PASS|FAIL|DRY <branch> <sha> [<s>s] <detail>`.
A `FAIL … infra: …` is the gate's own trouble (fetch, dirty checkout, archive).

## Sample cap
A change to a fn every entry runs (children/spawn.rs, vehicle/engine/horse.rs) makes select pick all 306 entries,
about 18 min at -j 7 (dry runs, 2026-12-12). User decision (2026-12-12): a ~10 min sample, with the nightly covering
the rest. `ab-needed.sh --cap S <times>` hands its picks to `tools/sample-cap.py`, which ranks them by directness and
keeps what fits `FG_SAMPLE_S` (600) s of wall alongside the tripwire. The ranking and the time estimate are in its
docstring. The gate writes skipped picks to `<run>/capped.txt` and appends `<landed sha> <branch> <entries>` to
`out/fastgate/capped.log`. The nightly names those merges as suspects for a failure in a skipped entry (NIGHTLY.md).
Measured on fix-markerrot (2026-12-12): 118 of 306 picks kept, estimated 600 s.

## Queue (`tools/fastgate-queue.sh`)
- `enable` / `disable`: main's switch (`out/fastgate/enabled`). While enabled, `tools/ship.sh` queues every push it
  makes (`add <branch>`). A branch already queued keeps its place at the new sha, so a re-push needs no rename.
- `start` / `stop` / `status` / `once` / `ls` / `rm`. The daemon runs a copy from `out/fastgate/bin/` and gates the
  queue's head, one at a time. A PASS or FAIL dequeues that sha. A push that came in during its gate runs next.
  An infra failure disables the gate and keeps the push queued. A push refused because master moved stays queued.
- Events: `out/fastgate/events.log` (QUEUED START PASS FAIL REQUEUED DISABLE …; NIGHTLY lines too).

## Switching over from wave-daemon (main)
1. `tools/wave-daemon.sh stop`, and wait for STOPPED.
2. `tools/fastgate-queue.sh enable "v2"`, then `tools/fastgate-queue.sh start`.
3. Re-add the wave queue's pins: `tools/wave-daemon.sh ls | while read b s; do tools/fastgate-queue.sh add "$b"; done`.
Back: `tools/fastgate-queue.sh stop`, `disable`, then `tools/wave-daemon.sh start`. merge-batch's `--install` waves
stay main's solo waves under the same wave lock.
