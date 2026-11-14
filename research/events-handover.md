# Events handover (fix-events17)

This is the state of the scheduled-events port (research/porting-plan.md system 6).

Docs:
- docs/server/EVENTS.md: cargo ship (+ scientists), CH47.
- docs/server/BRADLEY.md.
- docs/server/HELI.md.
- docs/physics/PHYSICS.md § Load-time destroys, § Sphere sweeps, § Native oracle, § Pruner order.
- research/physx-pruner.md: Unity's scene-query pruners (BVHPruner for statics), status.

## Done

- Cargo ship (`events/cargo/`) and CH47 (`events/ch47/`): see EVENTS.md.
- fix-events10–16: load-time destroys, capsule scene layer, `scene-diff`, the Bradley, its road,
  static capsules / boxes / terrain sweeps bit-exact, the native PhysX oracle, cargo scientists.
- fix-events17:
  - **Static pruner order** (`rsf-physics world/pruner/`, PHYSICS.md § Pruner order): the live
    BVHPruner dumped from vanilla (`PxPruner.cs`, `task physics:pruner`), leaves matched to our
    statics, walked in vanilla's order (native-checked: `rsf-physics pruner-check`, 0 diffs on
    100k queries per tree). The server loads `pruner.<size>.<seed>.txt` beside the colliders;
    event checks take `RSF_WORLD_PRUNER`. The 5 out/events14/hf terrain probes are exact.
  - **Strafe box**: an unconnected dead player's `Invoke(KillMessage, 0)` runs in LateUpdate
    (`Invoke::KillMessage`); the box dies through GroundWatch next frame. Strafe 672/672.
  - Event checks really load the building data (`Content.building`; it was default before).
- fix-events18:
  - **PlayerGrid** (`entity/player_grid.rs`, `Player.grid_cell`): set at ServerInit (new
    player, sleeper load), moved by `BasePlayer.NetworkPositionTick` (`PositionDirty`, before
    ValidBounds) and `MovePosition` (teleport, mount, ServerFall); RespawnAt leaves it. Voice
    relay and heli targets query it. Vanilla probes (repro-ev18 r1, `grid-probes`:
    `Query.EntityTree.MovePlayer/AddPlayer`, `RespawnAt`, `MovePosition`): `teleportpos` DOES
    move the grid (MovePosition → `NetworkPositionTick()` → `TransformChanged`), so the plugins
    agent's "stale after teleport" was a respawn case; voice repro 0 voice diffs, combat-kill-s3
    keeps 75 with fix-plugins14's voice change (76 without the grid).
  - Lead (not fixed): the heli root has a kinematic Rigidbody (mass 1, no interpolation,
    implicit COM/tensor; `rsf-assets-scan --prefab … --fields N` now prints class 54).

## World checks

| Check | Score |
|---|---|
| bradley / guns / road | 2065/2065, 429/429, 880/880 |
| bradley crew | 68/733 (first diff: NPC brain; was 70/726 before the master merge, not the tree) |
| airdrop, cargo, ch47 | 67/67, 19128/19128 (NPC poses to 1 cm), 6081/6081 |
| heli main / guns / strafe3 / flee | 1947/2660, 166/166, 672/672, 482/482 |

## Install at merge

- `out/truth-stage/events17/pruner.1000.12345.txt` → `out/physics/26139947/pruner.1000.12345.txt`
  (m2 save boot's tree; the server and the event checks find it there).

## Next

1. **Heli main gibs (588 of the 713 missing entries)**: vanilla's gibs 5807/5812/5814/5815 land
   at (1.5, 4.5, 84) (terrain 4.516, no ignore volume, no terrain holes in Rust), sink through
   the heightfield (PhysX convex `ServerGib` vs heightfield) and die at y < −500 ("Invalid
   Position") between f3712 and f3808. Ours rests them on the terrain. Needs the gibs as PhysX
   bodies (docs/server/PHYSX.md path) or a model of that fall-through. fix-events18: the same
   four pieces (part00/05/07/08) fall in all 4 vanilla captures, so the outcome is deterministic
   (HELI.md § Physics); 5814/5815 cross the surface in free fall, 5807 rests ~10 frames then
   sinks: consistent with Discrete PCM convex-vs-heightfield tunnelling of thin pieces.
   Real-sim plan: bake the gib source's renderer meshes (`_gibSource` @3:5133; not in
   colliders5.bin, `rsf-physics list --prefix …servergibs` = 0 parts), a `Kind::Gib` in
   `item_physics/physx/kinds.rs` (convex, mass clamp(|bounds|²·20, 10, 2000), damping 0.1/0.1,
   Default layer, gib pairs ignored), then run the heli check with `--features physx`.
2. **Heli main h1 rotation (125 entries)**: per-frame recapture out/events17/heli-pf (scenario
   out/events17/heli-pf.txt, `5537-5631/1`): first diff f5550. Vanilla's rot goes from
   (0, 0x3f6abec5, 0, 0x3ecc42f6) to (−0, …c6, −0, …f6) with targetRotation (0, …c8, 0, …e6),
   rotationSpeed 1, dt 1/32 unchanged; then it creeps toward the target. Native
   `QuaternionScripting::Lerp` (UnityPlayer.so 0x7f7cb0, disassembled: same formula as ours) +
   store leave that rotation fixed, and cannot turn +0 into −0, so another writer touches the
   transform at f5550. Probing `UpdateRotation` changes the trajectory (out/events17/heli-rot*,
   wave timing), and there the chain follows Lerp + store exactly (17.5k frames). Next: probe a
   cheap native-side hook, or watch the transform from the tap's dump only. Only one managed
   writer exists (PatrolHelicopterAI.cs:905); the root's kinematic Rigidbody (implicit inertia
   frame) is the candidate: a physics pose writeback composes body2World with body2Actor⁻¹,
   which can sign zeros. Hook Unity's Rigidbody pose fetch natively at f5550.
3. Cargo NPC poses' last ulps (deck hits on hull shapes); layout colliders may be what vanilla hits.
4. Pruner: b2 insert/remove for entities spawned after the dump; a bigmap tree (regress world).
5. Remaining capsule misses (12 of 3,041): our lossyScale on mirrored chains.
6. `scene-diff` ours-only: vine trees, oil-rig groups, harbor parts, `autoFindMonument` names.

## Gotchas

- Per-frame dumps: a scenario range needs the step (`33-370/1`). A scenario outside data/:
  `SYSTEM=../../out/<dir>/<name> PROBES=… VEC_OUT=out/…` (vectors-run writes data/vectors otherwise).
- Captures need `RSF_DET_RANDLOG=1`, and `RSF_DET_INVOKES=0-<frames>` when invoke order matters.
- The heli trajectory depends on the probe set (sea waves follow wall time); each capture is
  self-consistent because the check pins its own `GetHeight` returns.
- The event world checks replay the scenario lines vanilla's log ran, not data/scenarios: a new
  command needs a new capture. `RSF_HELI_*` paths must be absolute (the test runs in the crate).
- Run one event check without a build: the sim-profile lib test binary under
  /srv/agents/cache/cargo/…/sim/deps/rsf_server-<hash> with `--exact <test> --ignored`, cwd
  crates/rsf-server.
- A tap `ev` dump's lines print before its `scenario fN: rsf.dumpev` line.
- Ship riders appear in the tap dump only once parented (TriggerParent at the next physics step).
- `rsf.call #<netid> Kill` works in both (save entities keep their net ids).
- `rsf.hit … Explosion` on the Bradley deals 35 % (its protection): 600 raw is 210.
- `tools/fixgate.sh` builds the working tree once it gets the build lock, which can be many
  minutes after you start it. Don't edit crates while it waits.
- A body with interpolation (Bradley): `Update` sees the interpolated pose (BRADLEY.md § Pins).
- The native `sweepCapsuleCapsule`'s first capsule is the shape, the second the swept sphere.
- The native box sweep's distance-0 hits are initial overlaps: Unity drops them.
- `tools/physics-oracle.sh` takes `SAVE=<.sav>` to boot vanilla on a save; each oracle run boots
  fresh dive sites (random junkpiles), so answers near them differ between runs.
- PhysX registers the heightfield sweeps at runtime: the static sweep tables hold an
  "unregistered" stub in the heightfield slot; the real function is in the GOT slot the
  registration function copies from.
- World seed: anything seeded by World.Seed (decor, spawns) at boot needs the real map's
  WorldInfo before `Sim::new`, not after.
