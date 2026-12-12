# Port harness (vector checks) handover

Consolidates harness1–9 + capture (2026-11-19/20, all merged; `git log -p -- research/harness*-handover.md`).
Design: research/port-harness-design.md (§ 6 = user decisions). Format, probes, extraction: docs/net/PROBES.md
§ Vectors. Cause codes: data/vectors/server/turret-target/known.txt header (sentry-target uses the same codes).

Work comes from `task port:queue` (callees first, `--ready`); ai, vehicles, electricity first. Hunt only for a
merge-blocking regression. Branch each fix from origin/master (never from the previous fix-harnessN), keep
branches big, land in batched merge waves. Measure with `porttags progress --merges`.

## Start here

Every harness item below is a turret/sentry port gap the vectors expose (AI system). Run the one fn's vectors,
read the first differing leaf, port the missing callee, re-key known.txt.

## Tools

- All vectors: `task vectors` (locked sim build, `--test vectors`, ~seconds after the build). One fn, every
  outcome: `RSF_VECTORS=<Type.Method> RSF_VECTORS_ALL=1 task vectors`. Order check:
  `RSF_VECTORS_SHUFFLE=7` (must agree with plain). Ours' draw log per vector: `RSF_VECTORS_RANDLOG=<dir>`.
  Env list: crates/rsf-server/tests/vectors.rs header.
- Recapture (vanilla, background it): `SYSTEM=<x> PROBES=data/vector-probes/server/<x>.toml SERVER_DIR=<clone>
  PORT=<own> VEC_OUT=out/vectors/server-<x> tools/locked.sh vanilla sh tools/vectors-run.sh` (`task vectors:capture`).
  Use an own install clone (e.g. /srv/agents/work/rust-builds/26139947-harnesscap, port 29440) and own TAP_BIN.
- Extract: `vectors out/vectors/server-<x>/probe.jsonl --out data/vectors/server/<x> --cap 24 --per-shape 2`
  (crates/rsf-vectors). Raw turret/sentry captures: out/harness6/{sentry-target,cap-turret-target}/probe.jsonl.
- Probe tomls: `replay probes-gen --vectors <system> [--fns A.B,…]` (needs `rsre packet <build> A.B,…` first).
- Harness9 logs and gates: out/harness9/ (last gate: vectors 770 pass / 181 known / 492 skip / 0 fail).

## Live queue

1. T14 (#68714, #68720, #68726, #68733): port `AutoTurret.AimOffset`'s `TryGetActiveShield`
   (BasePlayer.cs:6250, GetHeldEntity → EntityRef.Get) with its IsValid callees; ours' `aim_offset` skips the
   shield check. TargetScan's leading IsValid(null) (#68714) is unexplained.
2. T15 (#70242): ours' TargetTick (no weapon) makes a second direct TryGetAttachedWeapon callee; vanilla one.
3. T5 timers: probes now record `targetTrigger.entityContents` + `totalAmmo` (include.txt); the recapture
   (out/bench/vec/{sentry-target,cap-turret-target}) isn't seq-stable vs data/, so it isn't promoted:
   TargetScan there is 11 pass / 13 fail vs data's 5/19. Promote it with a fresh known.txt re-key (§ Exact pass).
4. T11/T12 SetTarget: kill-tick SetTarget(null) nextVisCheck; new target's lastTargetAimOffset pose source.
5. T8 `NPCAutoTurret.Ignore` (vanilla true, ours false for that target type); T9 map ElevatorLiftStatic save
   (vanilla has no elevatorLift).
6. NPC corpse launch physics: `npc/corpse.rs` `corpse_launch` draws only (TODO); vanilla
   `BaseCorpse.SetupRigidBody` + item_physics settle not simulated.
7. Smaller: map-sentry rcEntity.password (#10092); T3 empty PlayerNameID.username in an authed NPC save;
   duplicate port tags in clocks/sentry (one invoker per tag wins: mark replay stand-ins `vector = skip`).

## Exact pass (fix-bench, round 5)

Verified (pass>0, 0 skip, 0 known) 159 → 170; known lines 238 → 202. Keys rsre's read set misses go in
data/vector-probes/server/include.txt (`<fn glob> state|graph|statics <path>`), not hand-edited tomls.
Triage of the 238 known lines at start (cause: lines):

| cause | lines | state |
|---|---|---|
| V1 module lacks its car (`<Vehicle>` not graphed) | 32 | fixed (recapture) |
| T5 turret timers, entityContents absent | 25 | probes fixed; promote recapture (Live queue 3) |
| V2 rigidBody.linearVelocity (ours from pinned Track) | 20 | open, 1 tag |
| V3 bike seat bone | 15 | open, divergence |
| sam E 14 / D 5 / V 2 | 21 | open |
| V11/V12 train spline 13, V5 overlaps 12 | 25 | open |
| hasChanged at ServerInit (deepsea, supply, train) | 8 | open |
| horse-loot ServerInit order 8 + AnyMounted/HasMountPoints 4 | 12 | open |
| cargo-crane 7, stickbones S1/S3 8, repair 4, fridge 4, airdrop 3, elevator 2 | 28 | open |
| turrets IdleTick interferers 4 (+ #1 2 ulps) | 5 | 4 fixed |
| turret T1–T15 rest 24, heli H9 4, V4–V10 12, trains 1, untriaged 6 | 47 | open |

Heli aggregates (Update, AIThink, UpdateTargetList, AddNewTargetsToList; raw out/bench/vec/patrolheli-guns)
skip on unregistered fields one at a time (timeBetweenRockets, timeSinceRefreshed, static WaterSystem.oceanLevel,
__sync_FleeMarkerId, …): register the PatrolHelicopterAI field list in heli/vector.rs before recapturing.

## Gotchas

- Staging a recapture next to data/ with the same `src` collides: the old known line "passes" on the new vector.
  Prefix staged srcs (`new-`) or run from a scratch dir.

- Any `data/` change outside data/regress selects ALL in the selective gate, so a known.txt edit never runs
  VECTORS alone.
- Scenario-made RPCMessages (`rsf.call lk TryUnlock pl`) record `read: null` (no stream): decode as empty.
- Callee recording depends on what ran before: a filtered `RSF_VECTORS=` run can pass entries the full run
  fails (T1). Check both.
- The tap's snapshot walks invoke probed getters; the extractor drops those records
  (crates/rsf-vectors/src/extract.rs `take_kids`, tests/nesting.rs). A tap-side fix would make it moot.
- `corpse_launch` draws under a lockstep `Shared` stream: player/animal corpses in lockstep replays depend on it.
