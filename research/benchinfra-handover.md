# Bench and regress tooling handover (fix-benchinfra, round 8, 2026-11-23)

Three tooling gaps from round 7, one push each.

## 1. Gen2 brains in the vector bench (pushed ca7258624)

- `crates/rsf-server/src/vector/gen2.rs`: at boot, rsf.ai's `data/ai/prefabs-26139947.jsonl` and the
  m2 save's navmesh (`out/m2-26139947/proceduralmap.1000.12345.289.sav.navmesh`, `RSF_RUSTNATIVE`
  else the install's lib) load into `BenchAi`. They are lent as `Ai` only to a vector that records a
  SenseComponent, RustNavMeshAgent or NPCNetworking node, or that calls a `Rust.Ai.Gen2.` fn. Other
  vectors see no `Ai`, so their outcomes can't move. `scope::restore` takes it back.
- `animal/brain/vector.rs`: `attach` gives each pre animal of a covered class a brain through
  `give_brain` (split out of `attach`; the live path is unchanged). Field set/read go by
  (component type, field), not by `_components.<i>` (which differs per prefab). Fields:
  SenseComponent Target, lastTargetTime; RustNavMeshAgent currentSpeed, sprintSpeed (speeds[4]),
  overrideDirectionWS; NPCNetworking `_agent.desiredSwimDepth.currentValue`. Reads are a snapshot
  taken after the call (`gen2::observe`), because `Excl<Parts>` allows no `&` access.
- `animal/brain/sense_component.rs`: `find_target(world, e) -> Option<bool>` and
  `get_eye_transform(world, e) -> Option<[f32;4]>` are `#[hit]` wrappers with hand invokers. A host
  without a Brain skips the vector instead of answering false. `desired_swim_depth` is untraced.
  GetEyeTransform calls the traced FindTarget first (FindTargetLKP), then `Sight::find_lkp`. Parts
  are lent through `brain::with_parts`; call these outside the brain's tick.
- `Host::find_target` (host.rs) keeps the same tag for the FSM guards: it is a different path
  (clears via the tick's cached facts).
- Statics: `SenseComponent.lookBehindDotThreshold` / `lookDistanceThresholdSq` (rsf-ai sight.rs
  constants), `PlayerEyes.DuckOffset`. Excluded: `SenseComponent::observer*` (a cached cast).
- Limits:
  - A vector with a Target and GetEyeTransform on its path skips. The tap writes SenseComponent
    `players`/`attackers` as null, so FindLKP's memory can't be rebuilt. The fix is a tap encoder
    for the memory dicts plus a bench loader into `Sight.memory`.
  - Classes outside data/ai (Wolf2: its FSM isn't ported; ScientistNPC2; Jellyfish) get no brain.
  - Jellyfish's host `currentSpeed` (SwimmingNPC) has no setter.
- Proof:
  - Bench, master a08ae153e vs 813ee8d74, 2490 vectors: FindTarget 7 went skip→pass, GetEyeTransform
    2 went skip→pass, and 4 stayed skip with a new reason. Nothing else moved
    (out/benchinfra/logs/o-{base1,mine1}.txt). Shuffle seed 7 clean.
  - Byte A/B over 204 entries:
    - Control master vs master: identical.
    - master vs 813ee8d74: only coverage.json differs. hits are identical; `instrumented` goes
      5442→5443 (out/benchinfra/logs/ab-{control,push1}.*).
- fix-livestock wires NPCNetworking.Tick on these fns (Inputs in vanilla order: eye, depth, target).

## 2. ab-bytes ERROR causes

- `tools/ab-bytes.sh`:
  - A missing binary exits 2 up front.
  - Run dirs are collected from non-ERROR lines only. An ERROR line's `(see …log)` used to be taken
    as a dir.
  - An entry with no dir prints each side's verdict. For ERROR it adds `cause`: `timeout: …` when
    the log has `regress: timeout`, `panic: <panicked at line> <message>`, else the verdict plus the
    log's last line. A spawn failure (no log) prints the verdict text.
- Proof: a replay wrapper with `--timeout 1` gives two `b ERROR: timeout: replay timed out after 1 s`
  lines (out/benchinfra/logs/ab-err.log). The panic and other-error paths were checked on synthetic
  logs. A master-vs-master control on two entries is identical.

## 3. Prune leases

(in progress: `tools/replay/src/regress/lease.rs`, prune.rs, run.rs, ab-bytes/det-twice/regress-keep)

## Files read

- crates/rsf-server/src/vector/{mod,scope,fields,part,callees}.rs: the bench build/observe loop; part
  fields are exact path strings (`_components.<i>.<f>`).
- crates/rsf-vectors/src/check.rs:130-254: compare; call args compare only on keys vanilla
  recorded, and a null ret is not compared.
- crates/rsf-port/src/lib.rs: `#[hit]` trace `ent` = the first Entity param; `vector = path` = a hand
  invoker.
- crates/rsf-server/src/animal/brain/{mod,host,sight}.rs; rsf-ai sense/query.rs, vision/sight.rs.
- out/decomp/…/Rust.Ai.Gen2/SenseComponent.cs:576 FindTargetLKP, :704 GetEyeTransform, :1358 FindTarget.
- tools/replay/src/regress/{prune,run,rundir,child}.rs: prune keeps newest `keep` pids + live pids;
  timeouts append `regress: timeout` to the per-entry log.
