# Events handover (fix-events21)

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
- fix-events19:
  - **Heli gibs as PhysX bodies** (`item_physics::gib`, `Kind::Gib`, PHYSX.md): the gib source's
    renderer meshes baked into worldmodels.bin (`rsf-physics bake --gib-sources "/servergibs_"`,
    in `task physics:worldmodels`; 4 servergibs prefabs, the heli's 10 pieces in heli.json order),
    convex, Discrete, one `CreateGibs` call's pieces in one ignore group (shim filter word0 >> 5),
    the `Vector3Ex.Range` spin applied, a `syncPosition` tick so `ValidBounds` kills them below
    −500. PhysX mode no longer adds sphere bodies' (`ItemBody`: crates, fireballs) colliders as
    statics: the wreck's crate knocked 5812 and held 5807 up. With `--features physx` all four
    vanilla gibs (5807/5812/5814/5815) fall through and die; the heli check is 1947/2072 (all
    125 left are h1's rotation). The physx feature build was broken on fix-events18
    (`TrackPin.parent`); fixed.
- fix-events20:
  - The gate lints `rsf-server --features physx` (`clippy-physx` stage, ~27 s per gate); its 4
    old lints are fixed.
  - **h1 rotation = parenting**: h1 flies through the harbor swing bridge's `TriggerParent`
    (f5550–f5576) and vanilla parents it; while parented, every pose write round-trips through
    the bridge (x/z −0, y/w ulps). Found with `RSF_TAP_HELIROT=1` (tools/tap `HeliRotTap`).
    Ported: `events/heli/parent.rs` (HELI.md § Parenting). Main 1947 → 1955/2072.
  - **Mirrored chains**: Unity's world rotation applies `scaleMulQuat` per level; all 400
    `lossy_scale` oracle rows exact (PHYSICS.md). None of the 12 capsule distance misses is
    mirrored, so they did not move (3,029/3,041).
  - The physx heli check no longer needs `RSF_PX_WORLDMODELS` (absolute colliders path).
- fix-events21:
  - **Dive sites** (HELI.md § Physics): the "missing seabed collider" at f6676 is divesite_d 5136,
    one of 8 dive sites vanilla's `SpawnTick` places at f1932 (not in the save: `DiveSite` is not
    saved). Not a bake gap. `populate::collider_pins` places vanilla's (tap `rsf.dumptype <Type>`
    + `RSF_DET_SPAWNS`) as colliders in the event checks. Main recaptured (out/ev21/heli-main):
    2072/2072 physx. Diag captures out/ev21/heli-p3, heli-p4 (p4: per-frame f6593–6800, 3095/3095).
  - Heli parenting: snapshots carry the local pose + `ParentInfo`; a moved host carries the heli; a
    dying host kills it; `reparent_scale` (Unity's `SetParent` localScale, general 3×3 inverse,
    fitted on h1) gives the 1-ulp localScale.

## World checks

| Check | Score |
|---|---|
| bradley / guns / road | 2065/2065, 429/429, 880/880 |
| bradley crew | 68/733 (first diff: NPC brain; was 70/726 before the master merge, not the tree) |
| airdrop, cargo, ch47 | 67/67, 19128/19128 (NPC poses to 1 cm), 6081/6081 |
| heli main / guns / strafe3 / flee | 2072/2072 physx (out/ev21/heli-main), 166/166, 672/672, 482/482 |

## Install at merge

- Nothing to install (fix-events21: out/ev21/heli-main is already under the shared out/).

## Next

1. **Capsule distance misses = re-rooted monument entities** (out/events13/caps). The 5 ulp-level
   misses on the same capsule are all `sentry.bandit.static` in fishing_village_a: vanilla
   re-roots map-nested entities (caps name = the GameObject's own, no prefab path), so its
   lossyScale is `lossy_scale([(q, old_lossy)], q)` (1+4 ulp x/z) where ours keeps the monument
   chain's (1+2). Applying that to every static capsule fixes all 5 but breaks 216 other probes
   (experiment: out/ev21/reroot-exp.patch, not committed), so it must apply only below an
   entity GameObject: the bake has to mark, per part, the chain level whose GameObject carries a
   BaseEntity script (walk_prefab's MonoBehaviour branch, `script()`; entity class names from
   truth prefabs.json type chains), store it in a new trailing section, and `place` collapse the
   chain there (root = world pos/rot, scale = old lossy). Meshes/boxes under such entities likely
   move too (mesh-ray exactness). The other capsule-list diffs are vanilla hitting something
   else (fresh-boot junkpiles, powerline_io): not capsule maths. Compare: out/ev21/capcmp.py
   (`probe --batch` output, answers.bin, probes.bin).
2. Main's wreck fireballs: ours keeps 1–2 more than vanilla from f~6700 (counted only).
3. Cargo NPC poses' last ulps (deck hits on hull shapes); layout colliders may be what vanilla hits.
4. Pruner: b2 insert/remove for entities spawned after the dump; a bigmap tree (regress world).
   Dive site pins are dynamic colliders; ties with them are not pruner-ordered.
5. `scene-diff` ours-only: vine trees, oil-rig groups, harbor parts, `autoFindMonument` names.
6. `task physics:worldmodels` must be re-run on a new build (it bakes the gib sources too).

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
