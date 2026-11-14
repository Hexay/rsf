# Events handover (fix-events20)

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

## World checks

| Check | Score |
|---|---|
| bradley / guns / road | 2065/2065, 429/429, 880/880 |
| bradley crew | 68/733 (first diff: NPC brain; was 70/726 before the master merge, not the tree) |
| airdrop, cargo, ch47 | 67/67, 19128/19128 (NPC poses to 1 cm), 6081/6081 |
| heli main / guns / strafe3 / flee | 1955/2072 physx (1955/2660 without), 166/166, 672/672, 482/482 |

## Install at merge

- Nothing (fix-events20).

## Next

1. **Heli main (117 entries left, all h1 from dump 135)**: the seabed sweep of
   `GetAppropriatePosition` at f6676 (HELI.md § Known gaps). Ours hits flat terrain at
   y −49.99; vanilla's point is 0.7 m higher and off in x/z, so a seabed collider ours lacks
   (dive site? junk? the f2401 break-orbit point (415, −50, −303) is nearby). `rsf-physics probe
   --cast "43ededda 4315fd48 c39a4c24 0 bf800000 0 40a00000 43430000 00a10010"` shows ours;
   next: the physics oracle on the m2 save at that cast, or list vanilla's colliders there.
   Parenting not ported for the wire (parent id in position updates) or for a moving/dying host.
2. Cargo NPC poses' last ulps (deck hits on hull shapes); layout colliders may be what vanilla hits.
3. Pruner: b2 insert/remove for entities spawned after the dump; a bigmap tree (regress world).
4. Remaining capsule distance misses (12 of 3,041, out/events13/caps): not mirrored chains
   (none of the hit capsules is); lossyScale 1 to 1+4 ulps. Compare: `rsf-physics probe --batch
   probes.bin` vs answers.bin distances.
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
