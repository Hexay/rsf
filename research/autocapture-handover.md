# Autoprobe capture line handover (2026-12-13)

Vanilla inputs for the called fns that have none: arm the generated probes, record, convert, install.
Background: research/autoprobe-handover.md, docs/net/PASSIVE-CAPTURE.md. Slot `/srv/agents/work/rf-slot-capture`.
(research/capture-handover.md is the older round-7 capture, still cited by CORPUS.md and EXACT-PASS.md.)

## State

- [ ] trial (arm all, ~20 min), [ ] main's go, [ ] long run, [ ] vectors + bench, [ ] install, [ ] oracle seed list.
- Trial 1 (`cap-trial`, 11:20) never finished booting: the user slice sat at memory.high beside two heavy compiles
  (peak 52.8 GB, server 2.9 GB), then the box rebooted at 11:34. It measured nothing about the arm set.
- Trial 2 (`cap-trial2`, 11:39-11:57, finished): 4923 probes armed in ~8.5 min (5307 methods, 29 refused: Span args or
  invalid IL after patching). 2699 fns recorded, 43,765 records, 1.80 GB, 70 % of the fns within 2 min of the first
  records. Server peak 3.5 GB, user peak 21.4 GB. Its nesting depth drifts 0 → ~87 (see Found), so don't convert it.
- Trial 3 stopped while arming: the first tap fix (92703a94e) wrote a failed call's callees under its caller.
  Trial 4 (`cap-trial4`, from 12:05): the final fix, 4a80a036f. `out/capture/stats.py <arm> <probe-all.jsonl>` = coverage.
- Trial 4 result: 3069 fns, 53,441 records, nesting 0 throughout, 0 damaged, 569 failed calls in 33 fns (prefab attributes:
  `ProbeLocate.Host` on a component with no live engine object; fix left for a later short run), no game exceptions,
  user peak 37.5 GB. Vectors in out/capture/vec-trial4. The call-order condition failed: 210 vectors in 64 fns lack
  accessors Mono inlined (docs/net/PASSIVE-CAPTURE.md § Gotchas). `order_check.py`, `order_why.py`, `inline_order.py`.
- Proof run `cap-inline` (smallest IL first, 244 probes) passed 2026-12-13: 0 misfits, nesting 0, all 64 fns recorded,
  24 of them with a checkable vector (40 only partial), user peak 28.4 GB.
  Raw check (`raw_order.py`, sees partial records too): 63 of the 64 fit; `BaseAIBrain.InitializeAI` misfits only by
  `get_Senses` calls the tap made itself (Found, last item).
- `cap-long` (started 14:13, arm-long.toml) was stopped by us at 14:17 while arming, for the `_busy` fix 045b9edb6.
- Long run `cap-long2`, detached (setsid), 60 min, out/capture/arm-long2.toml: all 5,911 probes (4,923 plus 988 hand
  fns at cap 1 max 6), smallest IL first. Everything again, because trial 4 holds the tap's own calls: don't merge
  trial 4's vectors in. Log out/capture/cap-long2.log, ends with `server left:`; records
  out/botfarm/cap-long2/probe-all.jsonl. It runs scripts from this slot: ship from another worktree until it ends.
- After it: convert to out/capture/vec-long2 (`target/sim/vectors … --cap 24 --per-shape 2`), then leak_audit.py,
  order_check.py and raw_order.py with ilcalls-long2.jsonl (raw_order's SELF set no longer needed: empty it). All of it
  is provisional until those are done; any misfit is untrusted: not installed, and listed for the translator line
  (a0a24657e49cece75). Then the hand and emit bench, yield, install, oracle seeds; skip-only vectors stay in out/ for
  the binds line.
- Audit of committed sets (out/capture/audit-sets.tsv): 17 untrusted vectors in 4 fns (MountEligable,
  PlayerEyes.get_rotation and set_rotation, CargoShipContainer.ShouldInheritNetworkGroup); all armed in cap-long2.
- Main's go for the 60 min run, if trial 4 shows: nesting back to 0 at each window's end, no server exception an untapped
  run lacks, converted callees in IL call order for a few fns, user total under 46 GB. Any failure: stop and tell main.
- The long run's arm file: `out/capture/plan_long.py OUT ARM VEC_DIR` (missing fns in full, single-outcome fns and 988
  hand-probed fns at cap 1 max 6; the hand ones to compare with vectors the old tap recorded).
- Audit (`out/capture/leak_audit.py <probe.jsonl>… --vectors DIR`): auto-emit-ready and auto-emit-near 0 of 173 vectors
  damaged. Raw captures of most other sets are gone.
- TimeSince/TimeUntil fields are recorded as their raw float (clock: Time.time, `pre.clk[0]`), under the runtime type:
  LivestockAnimal's are on `Cow` and `Sheep` nodes. `@Type` skips arrays, so the follow-up run must name
  `shieldSlotClaimed` and `acquaintances.*.{userId,seconds,sinceCredited}` in the probes of the fns that read them.
- Later, not this run: out/binds/record-members-effects.tsv (binds line a4bdf6ad64cda18a7): 2,058 callee members whose
  calls must be recorded with args, return, out/ref values and order, plus a per-capture list of probed members. Open:
  out/ref values after the call, generic types, methods without IL, realtimeSinceStartup per call.
- Clone `/srv/agents/work/rust-builds/26139947-autoprobe` checked 2026-12-13 against the base install: same
  BUILD.txt, Assembly-CSharp.dll and UnityPlayer.so.
- `out/capture/arm-all.toml`: 4923 probes (4617 at cap 4 max 24, 306 hot at cap 1 max 8); 560 fns left out because
  out/autoprobe/vec-er and vec-near already hold them.

## Commands (from the slot, in the background)

- `out/capture/run.sh <run name> <arm.toml> <minutes>`: refuses a leftover server, mod or busy port; waits until the
  user's anon+shmem is under 35 GB; runs census-run under the vanilla lock on port 29380 with a private `TAP_BIN`.
  Its watchdog stops this clone's server after 30 s over 46 GB and writes why to `out/capture/<run>.stop`.
- Outputs: memory every 5 s in `out/capture/<run>.mem`, every record in `out/botfarm/<run>/probe-all.jsonl`, windows
  in `r*/`, per-window logs in `run-<i>.log`.
- The steps after a run: research/autoprobe-handover.md § Next capture, with probe-all.jsonl as the input.

## Found

- census-run.sh passed `PROBES` on to tap-run through the environment, so the emit-ready and emit-near captures armed
  at boot as well as in window 0 (both server.log files show two arms). Fixed: it unsets PROBES before `repro up`.
- Those runs also replayed every window; emit-ready lost two 900 s hung replays. `repro run --no-replay` skips it, and
  census-run uses it whenever PROBES is set.
- Records made between arming and a window's start mark used up a fn's `max`, were in no `r<n>` slice, and `repro down`
  deleted them. census-run now keeps the whole file.
- `repro run --probes` waited 900 s for the arm reply; about 4.9k probes at the measured 130 ms each is 640 s or more.
  Now 2400 s.
- The tap drops records past `RSF_PROBE_MAX_MB` (default 1024) per arm, whatever census-run's `MAX_MB` says;
  run.sh sets 8192 (hard limit `RSF_PROBE_HARD_MB` 12288).
- When the tap's prefix threw while serialising a call, no record was written, the call still counted toward `max`,
  `_depth` leaked one level (the converter pairs callees by it) and Harmony skipped the game's method. In the tap since
  its first probes (caf21ac6b, 2026-11-03). Fixed in ProbeTap.cs: docs/net/PROBES.md § Caps, `task tap:test`.
- The tap reads game state through getters that may be probed (IsDestroyed, EntityRealm.Find, any property on a state or
  graph path), and recorded its own calls as the fn's callees: in trial 4, 19,360 of 53,442 records were partial only
  from IsDestroyed and Find. Fixed by the `_busy` guard (045b9edb6, `ProbeSelfCallTests`).
- Both runs spent most probe calls past `max` (87 M and 511 M calls `maxed`, 100 s and 339 s in the tap): a fn that
  is done still costs a prefix per call until it is re-armed away.
