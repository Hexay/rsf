# Gate line handover (2026-12-13)

Porting is paused for a workflow redesign (user). The memory admission and synth slot below are done, the `emit`
feature goes next (main), the rest is parked.
Design docs: docs/net/replay/{FASTGATE,WIRE-JUDGE,NIGHTLY}.md, docs/net/LOCKS.md.

## Landed or shipped 2026-12-13
- gate-vecdetach @ 169572c61, landed 9e56f0d21: fastgate.sh's vecstatus child kept the gate's stdout, so the daemon
  waited out each vector check.
- gate-mem-admit, landed d7a2fcc80: tools/mem-admit.py, memory-gated heavy/vanilla/gate grants. LOCKS.md § Memory
  admission. out/.heavy2.lock has linked to .heavy.lock since 12:21; .vanilla2.lock follows when its holder ends. A new
  out/ needs both links, made while no hold of either `2` lock is live.
- gate-synth-slot (this branch): the synth slot, 2.5 GiB reserve.

## Parked, committed locally, not pushed
| what | branch @ sha, slot | state |
|---|---|---|
| deterministic settle order | gate-settle-order @ 6a3256d37, rf-slot-gate | `cargo test -p replay remap` passed on buildbox once, 11:18; the two fresh full regress runs, ceiling moves and quarantine closing are not done |
| one agent build beside the gate, sample 300 s | gate-trial-slots @ e5bce7939, rf-slot-gate3 | never passed its tests (below); off until main says so |
| surface.json and mic-chains.toml through OUT_DIR | gate-step0 @ 8cd384ee2, rf-slot-speed | never compiled; toy move test passes |
| test runs outside the build slot | gate-testrun2 @ 3104f8ad2, rf-slot-gate2 | old gate-testrun on newer master; no memory sample under load, TEST_SLOTS unset |

Local gate-vecdetach carries the gate-testrun merge by mistake (a chained command); origin's and master's don't. Never
ship that local branch.

### gate-settle-order
- Cause: `finish()` settled leftover entities, and payload.rs `rewrite` applied pairs, in HashMap order. Also fixed:
  upstream.rs's ours → vanilla map (`Remap::inverse`), where look-alikes share one ours id.
- Next: merge master, build replay, two `regress run --fresh -j 7`, diff their report.json payload lists; then one line
  per moved ceiling in the commit message ("settle order now deterministic").
- Quarantines to close only if the fresh runs support it: thrown-rhib-s2, msgs-holster-s36, dropmove-eggs-s35-rc,
  itemact-consume-s5, clocks3-loot-s30 (it also has state≠ 136→138, which this fix doesn't explain), hurt-chainsaw-s25
  (opened 11:19 by gate-vecdetach's gate, payload≠ 64>62). combat6-bites-s25 had no item on master.
- Not fixed: `rewrite` replaces one pair after another, so A→B then B→C turns an A into C. Deterministic now, still wrong
  for such chains.

### gate-trial-slots
- Caps from out/.wave-slots, re-read each pass; a raised cap counts agent holders (a positional cap alone lets a second
  agent in when the gate turns pending).
- Its only test run was at 11:20, in the stall: 4 wave-cap cases failed, one of them with no wave, and locked.sh line 234
  printed `[: : integer expected` (agent_holds returned nothing). Unknown whether that is the stall or a bug; rerun first.
- It edits the same lines of locked.sh as gate-mem-admit.
- out/gate/trialwatch.py <hours> writes out/fastgate/trial.tsv per gate run: peak anon + shmem and peak memory.pressure
  `full avg60` during it (never memory.events `high`, LOCKS.md § Memory admission). It is not running.

## Findings, not built
- updateitem: the args are `UpdateItem{item}` but payload_uids.rs decodes a bare `Item`, so its field mapping never
  applies (566 rows in the triage).
- updateditemcontainer uid rows: out/gate/uidregion.py rebuilt 2,505 of 6,310 judged pairs (the rest need the replay's
  clock warp). Of those, 1,101 first differ in a uid: 887 have the right pair in idmap.json (`Remap::paired`) but not in
  `Remap::map`, which holds only ids the client had to rewrite; 176 are in neither; 35 differ in a length; 3 pair to
  another id. No codec round-trip check was run. out/gate/paydiag.rs is an uncompiled draft that would get exact counts
  from inside the judge.
- Moved checkout: a build.rs with package-relative `rerun-if-changed` stays fresh after a reflink to a new path, an
  absolute one doesn't (out/gate/bsmove/move-test.sh, result.txt). A file included from outside the package also goes on
  reading the old checkout while that exists. 233 of 238 cache prefixes link to ext4 (no reflinks).
- `emit` feature: cfg sites are emit/mod.rs:38, vector/mod.rs:239, tests/{vectors,emit_vectors,emit_fuzz}.rs; users are
  vector-check.sh:38, oracle/batch.py:134, emit-gen.sh. rsf-io has its own `emit` feature. Nothing changed yet.
- Clippy out of the gate: not started.

## Gotchas
- A worktree runs its own tools/locked.sh, not master's: a lock rule reaches a slot when it merges master.
- worktree-add --slot refuses a slot with unpushed commits or a live process; tools/rbuild-close.sh closes an ssh mux.
- wave-tools-test takes ~20 min; one part: copy its check()/$wt/$d frame. det-repin-test failed 3 cases on master
  0b2b182f7.
