# Port harness: non-entity `this` (harness3, 2026-11-20)

Branch `fix-harness3` (origin/master merged after testsplit). Design base: research/port-harness-design.md,
research/harness-handover.md. Mechanism (component `this` = host + member path, plain class by value,
path nodes by position): PROBES.md § Vectors and the 2026-11-20 head of this file in git history.

## State (local run, `REMOTE_SLOTS=0`, out/harness3/gate.log)

- Pilots: CCTV 2/2, EngineSwitch 5/5, TryUnlock 3/3, IdleTick 9/10 (#1 known), DoRepair 13/15 (#2, #19
  known; #15/#17 pass now, dropped). The earlier 0.19 s "ok" ran nothing: Bench::boot passed the relative
  DEFAULT_COLLIDERS (cwd = crate dir) and `.ok()?` hid it. Fixed here (path from root, error kept);
  vehicles47 has the same fix: take theirs at merge, keep the fail-on-no-bench part.
- Heli (patrolheli-guns, 161 vectors, 23 fns): pass GetThrottleForDistance 2, GetYawRotationTo 2,
  IsInNoGoZone 1, SetIdealRotation 2; the rest KNOWN by cause in data/vectors/server/known.txt:
  - H1 bench: restored heli save lacks group 2 (global broadcast) and `helicopter.spotlightVec` (54).
  - H2 bench: restored heli pos.y off before the call (MoveToDestination, 14).
  - H3 harness: traced callee with a component `this` records no ent (SetTargetDestination, 10).
  - H4 bench drops colliders (`content.physics = None` in vector/mod.rs; TerrainPushback 4, TurretThink
    behind H1). Decision: keep the colliders in the bench (load_world loads them anyway; free), not
    trace results as callee outcomes.
  - H5 port split: UpdateAnimation tag also runs UpdateLastPosition (8); events1 splits it.
  - 11 events1 heli fns skip "not ported" here (ports live on fix-events1).
- Bradley (bradley-guns, 62 vectors): IsVisible 2/2 pass; IsValid + AStar skip "not ported" (events1).
- Fixes found: probes-gen never wrote `ret = true` (no generated vector had a return value);
  tap couldn't arm nested types (`BradleyAPC.TargetInfo` → `BradleyAPC+TargetInfo`, ProbeArm.TypeOf);
  heli param names now match vanilla's (invoker reads camelCase); restored heli keeps its pose
  (events/heli/mod.rs server_init under LoadingSave); `~AIHelicopterAnimation` part paths; tuning consts;
  `PlayerEyes.EyeOffset` static (bounds::EYE_OFFSET); exclude `BasePlayer::mounted*`.

## Path-node decoders (done, tests/server/unit/vector_path_nodes.rs)

`vector::path_nodes(v)`: positions of `{pos}` args, AStarNode args' pos/parent and by-value `this`
fields, first seen first. `usize` params decode `{pos}` as an index into it (`FromValue for usize`
replaced by `FromProbe for usize`/`Option<usize>`). `RuntimePath` (static fns only) = those nodes,
unlinked; `AStarNode` from an arg `{g,h,pos,parent}` or `this` `{G,H,Node}`, `parent: None`.

## Invokes (coordinator item, done)

rsre packets record `Externals` (callees outside Assembly-CSharp, `Type.Method`, MethodFacts.cs);
probes-gen sets `invokes = true` on `FacepunchBehaviour.Invoke*/CancelInvoke/IsInvoking`
(test `facepunch_invoke_callee_sets_invokes`; GrowableEntity.SetGrowing → true). Regenerated tomls:
invokes changed in quarry (EngineSwitch) and repair (DoRepair); all gained `ret = true`; cctv/doors/
quarry/repair/turrets also picked up drifted state keys. Pilot vectors were captured with the old tomls
(no ret, no invokes): recapture them. `task rsre:test`: 62/63, `PacketTests.ParsesSystemsSubset` fails on
master too (pins moved to data/pins.toml).

## Fail-on-no-bench (coordinator item, done)

tests/vectors.rs fails when vectors exist but the bench didn't boot (message names the missing
path or load error); `RSF_VECTORS_ALLOW_NO_TRUTH=1` opts out; stderr summary
`vectors: N pass, K known, S skip, F fail`. Taskfile `vectors` runs with `REMOTE_SLOTS=0` until
fix-rbuild2 lands.

## events1's 18 Vector-Skips (rf-ev36m, fix-events1)

Captured now: 16 of 17 heli/AStar fns have vectors (AStarNode.Update: no call in bradley-guns).
Coverable once events1 lands: 14 (5 AIHelicopterAnimation, HasTarget, 5 PatrolHelicopterAI,
TargetInfo.IsValid, AStarNode.get_F, AStarPath.Heuristic). Not coverable yet: AStarNodeList.
AStarNodeSort / GetAStarNodeOf (the list `this` records no elements; needs a `*` state over the list
and a hand invoker, since ours takes arena indices); AStarNode.Update (no capture). SendAimDirImmediate
is not heli/AStar.

Gotcha: two fns tagged `AutoTurret.IdleTick` (autoturret/aim.rs, clocks/turret.rs) both registered an
invoker; `ServerPort` keeps one per tag in link order, so IdleTick flipped between 9/10 pass and
"signature: st". clocks/turret.rs now has `vector = skip`. A duplicate-tag check in ServerPort::new
would catch the next one.

## Next

1. Merge fix-events1 when it lands; run `RSF_VECTORS=Heli`, `=Rust.Ai`, `=TargetInfo`; add part fields
   per "pre X: not settable".
2. H4: drop `content.physics = None` in Bench::boot; rerun TurretThink/TerrainPushback.
3. H1/H2: load `helicopter.spotlightVec` on restore; group 2 on restore; find the pos.y move.
4. H3: callee tracer's ent for component-this callees (vector/callees.rs).
5. Recapture the pilots with the regenerated tomls (ret, invokes).
6. Docs: PROBES.md § Vectors (component nodes, `dt`, path nodes, ret).

## Captures

Clone 26139947-harness3 removed. Commands: scratchpad `harness3/cap.sh <system> <frames> <toml> <dir>`
= `SYSTEM=… FRAMES=… PROBES=data/vector-probes/server/<toml>.toml SERVER_DIR=…/26139947-harness3
PORT=29560 TAP_BIN=out/harness3/tap-bin VEC_OUT=data/vectors/server/<dir> tools/locked.sh vanilla sh
tools/vectors-run.sh` (patrolheli-guns 2700 heli heli, ~95 s; bradley-guns 1600 bradley-targets, ~60 s).
