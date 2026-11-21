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
3. T5 timers (probe limit): the turret's `targetTrigger.entityContents` is absent from pre. Add
   `graph += ["targetTrigger.entityContents"]`, `state += totalAmmo` (T4) to turret-target.toml, recapture,
   re-key known.txt (seq ids may shift).
4. T11/T12 SetTarget: kill-tick SetTarget(null) nextVisCheck; new target's lastTargetAimOffset pose source.
5. T8 `NPCAutoTurret.Ignore` (vanilla true, ours false for that target type); T9 map ElevatorLiftStatic save
   (vanilla has no elevatorLift).
6. NPC corpse launch physics: `npc/corpse.rs` `corpse_launch` draws only (TODO); vanilla
   `BaseCorpse.SetupRigidBody` + item_physics settle not simulated.
7. Smaller: map-sentry rcEntity.password (#10092); T3 empty PlayerNameID.username in an authed NPC save;
   duplicate port tags in clocks/sentry (one invoker per tag wins: mark replay stand-ins `vector = skip`).

## Gotchas

- Any `data/` change outside data/regress selects ALL in the selective gate, so a known.txt edit never runs
  VECTORS alone.
- Scenario-made RPCMessages (`rsf.call lk TryUnlock pl`) record `read: null` (no stream): decode as empty.
- Callee recording depends on what ran before: a filtered `RSF_VECTORS=` run can pass entries the full run
  fails (T1). Check both.
- The tap's snapshot walks invoke probed getters; the extractor drops those records
  (crates/rsf-vectors/src/extract.rs `take_kids`, tests/nesting.rs). A tap-side fix would make it moot.
- `corpse_launch` draws under a lockstep `Shared` stream: player/animal corpses in lockstep replays depend on it.
