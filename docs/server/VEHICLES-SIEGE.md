# Vehicles: siege guns and siege engines

Index: VEHICLES.md.

## Siege guns (BallistaGun family)

`BallistaGun` (ballistagun.static, and the seat of `ballista.entity`) → `Cannon`
(cannon.deployed, cannon.land.static) → `Mortar` (mortar.entity), in `vehicle/ballista/`. Fully
ported and deterministic, nothing pinned. Each fn carries `/// port:`; unported vanilla calls are
named in its tag.

| Module | Ports |
|---|---|
| `mod.rs` | `Gun` component, `ServerInit` (draw `BallistaGun.ServerInit`), `ServerTick` (0.015 s), `Save`, per-frame timers in net-id order |
| `aim.rs` | `UpdateManualAim` (tick `mouseDelta` + keys), `ClampPitch/Yaw`, `TryGetAppliedAimDir`, `RotateBallista`, `ResetAimToCurrentRotation` |
| `pose.rs`, `body.rs`, `defs.rs` | node world poses through the prefab chain (`math::unity::transform`); prefab colliders on yaw/pitch nodes follow the pose; per-prefab defs |
| `checks.rs` | `HasGround` (+Cannon's), `CanRotateInDirection`, `MoveMountAnchor`, `TryRotate`/`CheckBallistaBounds` sweep, `CanSeeFirePoint` |
| `collider.rs`, `clipping.rs` | `TogglePlayerServerCollider` (truth capsule, dynamic, owner = gun); `BaseMountable.IsSeatClipping` (mount gate, run under a `mounts` pin too; ownerless gun dismounts its rider in `ServerTick`). Other mountables: `vehicle/clipping.rs` (seat's own gate in `AttemptMount`, a vehicle's per mount point in `GetIdealMountPoint`, `BaseVehicle`'s `checkVehicleClipping` overlap; eye = components.json `eyePositionOverride`); under a `mounts` pin it runs (probes pair) but the pin decides; vanilla's probe records both overloads (`clipping::probed`). `CheckSeatsForClipping` (`VehicleFixedUpdate`) and `IsSeatVisible` not ported |
| `hooks.rs` | `OnPlayerMounted/Dismounted`, `AttemptMount`, `OnParentChanging`, `SendAimDir(Immediate)` (0.2 ± 0.05 s, 0.03° threshold) |
| `reload.rs`, `ammo.rs` | `ReloadStart/Progress/StopReload/CancelReload` (+Cannon/Mortar overrides), `LoadAmmo`, `SwitchAmmoTo`, `GetAmmoFromPlayerInventory`, `AdminReload` |
| `fire.rs` | `FireClientProjectile`, `VerifyClientRPC`, `IsFireRPCInvalid` (+Cannon), `ValidateFirePos`, `SERVER_OnProjectileFired`, Cannon `RequestLightFuse`/`LightFuse`/`Fire` (via `vehicle/fire_projectile.rs`) |
| `mortar.rs` | `Mortar.Fire`: spread (`GetRandomFireOffset`), `GetRequiredVelocity`/`CalculateDesiredLaunchVelocity`, lateral curve, recoil, condition −15 |
| `load.rs` | `Load` from `SavedRecord` (ours and vanilla's `.sav`), `PostServerLoad` → `RotateBallista(1000)` |
| `damage.rs` | `Hurt` → owner Ballista (`Outcome::PassedOnDied`); Cannon/Mortar `ScaleDamageForPlayer` (`mountedProtection`) |
| `owner.rs` | `CanRotate`; Ballista `Reserved7` = no pinned move within 0.25 s && !`InUse` |

- RPCs (`rpc.rs`, generated guard order): `SERVER_SwitchAmmoTo` (CPS 5), `SERVER_ReloadStart` /
  `SERVER_CancelReload` (CPS 3, FromMounted), `SERVER_FireClientProjectile` (CPS 1, FromMounted),
  `RequestLightFuse` (CPS 5, IsVisible + MaxDistance 3; Cannon only, Mortar no-op). Out:
  `CLIENT_ReceiveAimDir`, `CLIENT_StartReloading`.
- Console (`admin/mod.rs`): `ballistagun.reload <ammo>` (guns ≤ 10 m), `cannon.adminfire`.
  Convars read: `antihack.eye_protection` / `eye_forgiveness` (`guns/eye.rs`).
  `cannon.ignore_boat_mount_restrictions` not ported (unused server-side).
- Data: entities.json gun fields (`truth::ballista_fields`); components.json `BallistaNodes`
  (`truth::ballista_nodes`: root-first node chain with local TRS for every Transform field,
  `areaChecks`, `playerServerCollider`, eye nodes `eyePositionOverride`/`eyeCenterOverride`);
  explosives.json (`initialVelocity`, `runSpawnHitChecks`, `MortarServerProjectile`). Truth keeps
  -0's sign (`Out.SignedZero`): node rotations compose bit-exact only with it — a truth older
  than 2026-11-03 lacks eye nodes and signs, re-run `task truth`.
- Math: `math::unity` (managed + native UnityPlayer ops, bit-exact vs `unity_math_cal.json`).
- Tests: `tests/server/tests/ballista*.rs`. Probes: the family's fns in `data/probes.toml`; live
  checks: `task repro:run -- data/repro/siege.txt` (docs/net/REPRO.md).

Parity:

| Area | Status |
|---|---|
| Mount, aim, clamps, `MoveMountAnchor`, `CanRotateInDirection`, `TryRotate`, `IsSeatClipping` | probes equal vanilla (repro) |
| Reload progress, ammo, switch | probes equal vanilla bit-for-bit (Mono double intermediates) |
| Ballista bolt fire, mortar fire (spread, speed, lateral, recoil; `math::curve` cubic) | probes equal vanilla; mortar curve bit-exact vs a vanilla shot |
| Save/Load (`ballistaGun`) | vanilla repro `window.sav` → ours: 0 byte diffs |
| Cannon (fuse, `Fire`), hurt redirect, mounted protection, `Reserved7` | unit-tested only |

Known divergences:

- `ServerTick` dt is wall clock (`RealTimeSinceEx`); replays pin vanilla's ticks and dts
  (docs/net/replay/HOW-IT-WORKS.md § How it works (Pins) `ballista_ticks`; a moving Ballista's riderless gun: its
  `vehicle_tracks` entry's `gun_ticks`), so `RotateBallista` runs and dt match vanilla's. A pinned
  gun's unturning ticks (`CanRotate` false) are not run: their probes are vanilla-only.
- `MoveMountAnchor`'s SphereCast lift goes ×50 into aimDir, so a 1-ulp hit drifts the pose
  ≤ 2 mm (muzzle, FirePoint, rider eyes → `CanSeeFirePoint`, mortar `DoMovement`). Mesh hits
  (foundations, layer 21) are PhysX-exact. Capsule hits (a mortar's own tube, r 0.06) are
  PhysX-exact for ~95 % of poses: the capsule scale is frozen at spawn (`Gun::spawn_pose`).
  Terrain hits are 1–8 ulps off. The mortar's two tube capsules (layers 13 and 0, a few
  ulps apart in the prefab) often tie exactly; vanilla takes the layer-0 one once the gun has
  turned, the layer-13 one before (rsf-physics `world/dynamic.rs` `part_wins_tie`). See
  docs/physics/ORACLE.md § Sphere sweeps.
- `TryRotate`'s `rotation = q` stores `q` unwound by each ancestor's inverse, root first
  (`transform::local_for_world`); inverting the composed parent rotation was an ulp off on every
  mortar pitch write.
- Not the hierarchy fold: from vanilla's probed root/yaw/pitch locals, our child-upward
  `transform::world_rotation` gives vanilla's mortar `pitchTransform.rotation` 61/61 and
  `FirePoint.forward` 66/66 bit-exact; root-down 0/61 and 1/66.
- A fresh Ballista is `Reserved7` from its first frame; vanilla's body is awake for its first
  moments. Other vehicles in a replay (`track_pins.rs`): `Reserved7` = pinned sleep &&
  `!AnyMounted` (`InUse`; ModularCar's override is pose-unchanged, riders ignored). The sleep is vanilla's snapshot flips (tools/replay
  `vehicle_tracks.stationary`; the first is the state when first seen, set without a send); a
  mount clears it in ours' own frame, riding the mount's update, and a pinned clear while ours has
  a rider is taken as the mount's, not a wake. A snapshot repeating every flag to the same viewer
  (no `GroupEnter`/`GroupLeave`/`EntityDestroy` between: a respawn re-enters every group and
  resends unchanged) within 0.3 s of a real flip is a flip and back between two sends and
  re-sends (`vehicle_tracks::repeats`, drive repro r7: 0.12, 0.25 s; a body that never flips
  repeats on other fields' sends, vehicles4's magnet crane every 0.125 s). A track ending awake,
  seen asleep before, goes back to sleep 0.04 s after its last pose (r7: last pose send → sleep
  snapshot 0.040–0.044 s), without a send: no viewer saw it, and vanilla's end saves have it
  asleep (mount-staletick, sja2-firespread-s35, turret-hostile-s7). Never seen asleep (a fresh
  modular car) it stays awake, as those saves have it (mount-dpvshallow, netvis-dismountkill).
  It also stays awake when its last pose falls within 1 s of the end save (tools/replay
  `mark_moving_at_save`). itemact-throw-s31's snowmobile was 0.22 s from the save and still moving
  in vanilla's; the asleep cases above were ≥ 5.4 s.
  Live: not ported (no rigidbody sleep).
- Cannon is unit-tested only: the bot cannot deploy it yet (needs a construction; on a
  `PlayerBoat` needs boat building, out of scope). Ballista hit redirect never seen live.
- Not modelled: `RefreshLastUseTime`, NPC noise, `InSafeZone`, waterlogging, `DoRepair` (with the
  hammer's), `OnDied`'s owner `Die()` (unreachable, see `damage.rs`); on impact
  `ItemModProjectileRagdoll`, water explosion effects, vehicle deaths from hits.
- `Transform.InverseTransformPoint` and the `position` setter (`MoveMountAnchor`): Linux oracle
  rows `set_position` are bit-exact under unit-scale parents; non-unit scale is off. A spawned child's
  networked rotation still goes through `world_object::euler_of`.
- Botfarm gun-fn causes (after docs/net/PROBES.md § Comparing's pairing): the SphereCast drift
  above, or guns that exist on one side only (a placement diverged: building). `DoMovement`: shells
  fired on one side only, the drift into the launch velocity, and the first steps of a hitch
  (vanilla bursts them; values equal).

## Siege engines (`siege.rs`, `catapult/`, `ram_attack.rs`, `siege_explosive.rs`)

- Bodies with `rsf.physx 1` (`engine/siege.rs`): catapult, ballista and siege tower are dynamic, the last two kinematic for
  their first second. Without it they stand still.
- A siege tower's drawbridges are embedded entities, reparented at spawn (`embedded.rs`). In data/repro/siege-bodies.txt vanilla
  holds each `Bone_bridge` at its prefab pose but `Bone_cog` at z 0.60973537, truth doorposes.json's `closed` value, whose
  `Bone_bridge` is turned 90 degrees: no dumped door state is that mix, so ours keeps the prefab's cog. TODO(exact).
- Catapult (`catapult/`): `SERVER_ReloadStart`/`CancelReload` and `ReloadProgress`
  (`reload.rs`), `SERVER_WantsFire` + `Fire` (`fire.rs`): `CanFire` (progress ≥ 0.4, not
  `Reserved4`), force = progress; the muzzle is truth `CatapultNodes.muzzle`; a blocked muzzle
  (`CheckSphere` 1 m, then the trace from 2 m up) fires from the hit − up and every projectile
  `ForceExplode`s. Boulder ammo: per `ItemModCatapultBoulder` setting `count` projectiles,
  `Euler(Range(±spread) ×2)`, launch offset 0.25, speed `30·Lerp(0.5,1,f)`, gravity ×
  `Lerp(2,1,f)·Range(1±g)`, then `UseItem`. Other ammo: `TryFireProjectile(CATAPULT_BOULDER)`.
  Both set `ServerProjectile.ignoreEntity` (`Explosive::ignore`, filtered in `flight::cast`)
  and `MarkHostileFor`; then the loaded ammo's fire effect (broadcast) and `CLIENT_Fire`.
  `UpdateLoadedAmmo` is a per-frame poll of the ammo storage (`Unused23` + immediate update; a
  used-up item leaves at DoRemoves); `AttemptMount` refuses while loaded; `CanPushNow` refuses
  within 2 s of a shot. Its body (`on_body.rs`): solid colliders hang under the animated arm, so
  each new `Reload` value wakes it, and a shot is `FireRecoil`'s two impulses. The arm's colliders
  (`arm.rs`) follow the Animator's `Reload`, with and without PhysX; a player may stand under the raised arm. Admin `catapult.reload <0-5>` / `catapult.fire`. A passenger's ragdoll
  launch is not modelled (logged). Repro `data/repro/catapult.txt`.
- `DeployableSiegeExplosive` (`siege_explosive.rs`): an unlit charge's `Hurt` deals nothing and
  lights it (`Reserved1`, `Invoke(ActuallyExplode, Range(min, max fuse))`), as does `Ignite`; a
  water splash puts it out (`io/splash_targets.rs`); a lit one re-rolls its fuse on load.
  `ActuallyExplode`: the `ExplosionEffect` explosive at `SiegeExplosiveNodes.ExplosionSpawnPoint`
  (creator kept, `Explode`), `ExplosionImpact` at `position + EffectOffset`, `Hurt(3, Heat)` on
  every unlit neighbour within `NeighbourExplodeRadius` that can see its spawn point, `Kill`.
  Repro `data/repro/siege-explosive.txt`.
- Battering ram: the engine is `rsf-vehicle` `ram.rs` (`Kind::Ram`: a FORWARD/BACKWARD press
  starts it, throttle/brake/steer, `MeetsEngineRequirements` = a driver, the fuel burn from
  `engine.idleFuelPerSec`/`maxFuelPerSec`); `CLIENT_BatteringRamUpdate` carries its inputs. The
  swing (`ram_attack.rs`): `CanAttack` (On, not Busy or Broken) gates `SERVER_WantsAttack`; 2 s
  later `ScanEntities` (`Vis.Entities` r 1 at truth `RamNodes.damagePoint`, `CanHeadReach` line
  of sight from 0.5 m behind it, else any foreign collider there; `CLIENT_AttackResult(hit,
  breaks)`), 0.5 s later `OnRamImpact` (`DamageEntities`: Explosion 100 + Blunt 50 from the
  driver, blocks above Stone spared; the head's `TakeDamage` and `UpdateDamageFlags`, `Broken`
  on both at ≤ 20; the impact effect, `hitEffect`). Ours' colliders have no PhysicMaterial names,
  so the impact is always `defaultRamImpactEffect`. `InSafeZone`, `SeismicSensor.Notify`, the
  recoil push and the vehicle impulse are not modelled. World check: `data/scenarios/ram.txt`,
  `task ram:world` (`rsf.dumpveh`'s `r=headFlags:headHealth`, capture out/vectors/ram2), two
  swings hitting a high wooden wall (head 200 → 180 → 160). Gotcha: a spawn at (−45, 100) lands
  inside a monument structure (a World-layer mesh 4.9–7.5 m up): PhysX throws vanilla's ram ~7 m
  onto open floor, where its dismount points are clear, while ours stays put with every point in
  that mesh (capsule) or behind it (noclip) and kills the rider; nothing in
  `ValidDismountPosition` differed, so the scenario spawns on open floor at vanilla's resting
  height. `dismount_pos::explain` names a capsule's blockers (`[layer:owner]`, a static's bounds)
  in its `rsf_server::dismount` debug line.
- Replays: catapult boulders live under `assets/content/vehicles/…/ammo/`; tools/replay's
  `vehicle_deaths` skips them (they were killed as vehicle deaths before their impact).
- No data in batch-2/3 captures for `CLIENT_Fire` or `CLIENT_Attack`.
- The ram's door (`vehicle/ram_door.rs`, its hinge: `item_physics/physx/ram_hinge.rs`) opens, shuts and breaks off by
  physics. In a replay (`rsf.physx 0`) it has no Rigidbody: open after a constant 0.55 s (vanilla's 0.27 to 16.5 s), and
  busy for good once it closes: `DoorBusyTick` waits for the hinge's angle, which no recording has. Its effects' local position is a constant either way.
