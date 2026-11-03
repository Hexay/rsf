# BallistaGun family — port plan (build 26139947)

Vanilla: `BallistaGun` (seat, `BaseVehicleSeat`) → `Cannon` → `Mortar`; owner vehicle `Ballista`
(`BaseSiegeWeapon`); projectiles `ServerProjectile`/`MortarServerProjectile` on `TimedExplosive`
prefabs; `BaseMountable.FireProjectile` (shared with `Catapult.Fire`). `MortarEntity` has no prefab: skip.

## 0. Prefabs and data (truth: out/truth/26139947)

| prefab (id) | type | yaw / pitch node | notes |
|---|---|---|---|
| assets/content/vehicles/siegeweapons/ballista/ballistagun.entity.prefab (3846181207) | BallistaGun | root / `pelvis` | child of ballista.entity (709305284, mount point 0,1.115,0.043); isMountedOnVehicle; pitch −20..10, yaw ±181; Immortal, hp 1 |
| …/ballista/ballistagun.static.entity.prefab (1853547378) | BallistaGun | root / `motion` | pitch −40..30; runSideChecks + runBoundsChecks (3 areaChecks); hp 250 |
| assets/prefabs/deployable/boatbuilding/cannon/cannon.deployed.prefab (2936999800) | Cannon | root / `motion` | useVehicleParentYaw, alignRotationToParent, reloadPreventsAiming, bounds checks; ammo item `cannonball`, AmmoPrefab cannonball.prefab (1199568476); fuse 1 s; mountedProtection 50Percent |
| …/cannon/cannon.land.static.prefab (4179234465) | Cannon | same | Immortal |
| assets/prefabs/deployable/mortar/mortar.entity.prefab (3181101008) | Mortar | `mortarBaseRot` / `mortarBase` | pitch 30..60, reload 2.667, minMaxDistance 35..200, recoil 5..15°, conditionLossPerShot 15, 3 distance curves; shells mortar_shell_basic (3093831259) / _fragment (799615933) |

Shared fields: turnSensivity 0.5, reloadTime (4 / 3 / 2.667), syncAimDirOnFire/OnReload (ballista
true, others false), magazine {capacity 1, ammoType, ammoTypes BALLISTA_ARROW / 0 / MORTAR}, ammoPrefabs[]
(item order = `AdminReload` index). Ballista bolts are client `Projectile`s (items.json `projectile`;
velocity 100, hammerhead 80; mods RadialDamage/ProjectileSpawn already parsed by truth/projectile_mods.rs).
Projectile physics in out/combat/26139947/explosives.json: cannonball speed 55, gravityModifier 2,
runSpawnHitChecks 1; mortar shells speed 15, gravityModifier 0.5, `serverProjectileType` MortarServerProjectile.

Missing data → **new truth dump** (tools/truth/src/VehicleDump.cs, `BallistaGun` branch into
components.json): for every Transform field (`pitchTransform`, `yawTransform`, `muzzle`, `FirePoint`,
`mountAnchor`, `left/rightGroundCheckTransform`, `middleGroundCheck`, `left/rightSideCheckPositions[]`)
the node chain root→node as `{path, parent, localPosition, localRotation, localScale}` (one shared
node list per prefab), and `playerServerCollider` via the existing `Collider()` helper plus
`$enabled`/`$path`. Reason: `placebake --extra` has only behaviour root positions (no names,
rotations, colliders); the truth dump is the server-side prefab. Then `task truth`. Parse in
`truth/vehicle_parts.rs` (`BallistaNodes`). Fallback if truth can't run: a `placebake --nodes` mode
(walk.rs already has local TRS; add m_Name + collider list incl. disabled).

## 1. Behaviour inventory (vanilla → network output)

- **ServerInit**: `InvokeRepeating(ServerTick, Random.Range(0,1), 0.015)` [draw `BallistaGun.ServerInit`].
- **ServerTick** (66 Hz): dt = time since last; `CanRotate()` (owner: `!owner.IsStationary()` = !Reserved7
  0x8000; else `AnyMounted`) → `RotateBallista(dt)`; no owner + mounted + `IsSeatClipping` → DismountAllPlayers.
- **RotateBallista(dt)**: frame = parent (mounted-on-vehicle) / self / root (useVehicleParentYaw);
  local aim → `ClampYaw(LookRotation(v,up).y, 0)`; yaw target = frame.rot·Euler(0,y,0), step
  `Mathx.Lerp(q, target, 50, dt)` = `Quaternion.Lerp(target, q, 2^(−50·dt))`; pitch = `TryGetAppliedAimDir`
  (ClampPitch of local euler.x) lerped on `pitchTransform.localRotation` (not when RunInLateUpdate;
  Mortar: server false); `TryRotate` with `runBoundsChecks` (Slerp substeps, OBB area checks, mask
  1503731969) fails → `ResetAimToCurrentRotation` (aimDir = pitch forward). Output: root yaw changes the
  entity rotation (static ballista, cannons, the vehicle ballista's local rot) → seen in snapshots only.
- **PlayerServerInput** (per tick while mounted, BasePlayer.OnReceiveTick after model state; seat
  forwards to `VehicleParent` first) → `UpdateManualAim`: `MoveMountAnchor` (spherecast 0.05 down 2 m
  from original anchor +0.8 up; accept if |Δy| < 0.5) → Δy·50 pitch; pitch −mouseDelta.y·0.5, yaw
  +mouseDelta.x·0.5, ±1.25 for LEFT/RIGHT/BACKWARD/FORWARD; `CanRotateInDirection` (HasGround
  spherecast r 0.5, 1 m, normal.y > 0; side spherecasts r 0.05, 0.2 m); euler = LookRotation(aimDir,
  up).euler + delta, ClampPitch/ClampYaw, aimDir = Euler·fwd unless reloadPreventsAiming && Reserved4.
- **OnPlayerMounted**: collider on; aimDir = pitch.forward (alignRotationToParent: parent-local);
  `SendAimDirImmediate()` → RPC `CLIENT_ReceiveAimDir(Vector3 aimDir, bool force=false)` to the group;
  `InvokeRandomized(SendAimDir, Random.Range(0,1), 0.2, 0.05)` [draw `BallistaGun.OnPlayerMounted`].
- **SendAimDir**: if lastSent zero or `Vector3.Angle(lastSent, aimDir) > 0.03` → immediate.
- **OnPlayerDismounted**: collider off; Reserved4 → StopReload; cancel SendAimDir.
- **AttemptMount**: both ground checks (Cannon.HasGround: linecast middle→side +0.6 up must miss,
  then base); Cannon: refuse if parent PlayerBoat dying (no boats: always pass).
- **OnParentChanging**: aimDir zero → new parent's forward.
- **RPCs** (decompile guard order): `SERVER_SwitchAmmoTo` 4118009042 CPS 5 (int itemid; mounted ==
  player; differs; ItemModProjectile.IsAmmo(ammoTypes); contents > 0 → GiveItem back, contents 0,
  Reserved5 off; ammoType; immediate update; DoRemoves; `inventory.ServerUpdate(0)`).
  `SERVER_ReloadStart` 2817383917 CPS 3 → FromMounted (mounted == player, `!UnableToStartReloadServer`
  (Cannon: no ammo in inventory; Mortar: also !CanSeeFirePoint)) → reloadingPlayer, Reserved4 on,
  `CLIENT_StartReloading(NetworkableId player)` to group, `InvokeRepeating(ReloadProgress, 0, 0.1)`,
  owner RefreshLastUseTime, `Server_OnReloadStarted` (Cannon: aimDir.y = reloadAimDirHeight −0.1,
  SendAimDirImmediate(true); Mortar: nothing).
  `SERVER_CancelReload` 1188838966 CPS 3 → FromMounted: player == reloadingPlayer → StopReload.
  `SERVER_FireClientProjectile` 296086248 CPS 1 → FromMounted, MaxRepeatedElements(1), proto ProjectileShoot.
  `RequestLightFuse` 2658947749 (Cannon) CPS 5 → IsVisible 3 → MaxDistance 3; Mortar overrides to no-op.
- **ReloadProgress** (0.1 s): stop if reloader != mounted / dead / sleeping / 2D > 3 m; progress +=
  0.1/reloadTime; ≥ 1 → 1, `LoadAmmo`, syncAimDirOnReload → `Invoke(SendAimDirImmediate(true), 0.5)`,
  StopReload; else `SendNetworkUpdateImmediate`.
- **LoadAmmo**: mounted == player, !IsLoaded; ammo = FindItemByItemID(ammoType) else (allowAmmoSwitching)
  FindAmmo(ammoTypes) → Reserved5 on (SendNetworkUpdate), ammoType, contents 1, `UseItem()`.
  Mortar: !CanSeeFirePoint → progress 0, return; after base, !IsLoaded → progress 0; else Fire + recoil.
- **IsLoaded** = Reserved5 && contents == capacity && progress ≥ 0.94; CanFire = loaded && !Reserved4 &&
  !waterlogged (owner IsWaterlogged; Cannon WaterFactor ≥ 1).
- **StopReload**: cancel, reloader null, Reserved4 off (SendNetworkUpdate). Cannon: progress → 0 unless
  ≈1, then SendNetworkUpdateImmediate.
- **FireClientProjectile**: IsFireRPCInvalid (null; VerifyClientRPC → else SendNetworkUpdate; !IsLoaded or
  contents != 1; not mounted; !CanFire; InSafeZone; ammoType/ItemModProjectile missing; Cannon adds
  !CanSeeFirePoint(0.05)); count != 1 → AntiHack "Projectile count mismatch"; CleanupExpiredProjectiles;
  per projectile: duplicate id log, else `ValidateFirePos` (NaN; eye_protection ≥ 1: |muzzle − pos| ≤
  parentVel + mountVel + eye_forgiveness 0.4; ≥ 2: CanSeeFirePoint = LOS radius 0.05 mask 2162689
  center→eyes→muzzle ignoring self; fail → AddViolation EyeHack) → NoteFiredProjectile(attackEnt null:
  scale 1, inherited 0, Modifier.Default) → Effect Projectile(startPos, startVel, seed, source userid,
  pooled projectileObject, no source entity). Then `SERVER_OnProjectileFired`.
- **SERVER_OnProjectileFired**: syncAimDirOnFire → SendAimDirImmediate(true); MarkHostileFor;
  SignalBroadcast(Attack, "", conn); contents 0; progress 0; Reserved5 off; owner RefreshLastUseTime +
  OnFired (fireEffectPrefab null).
- **Cannon.LightFuse**: SignalBroadcast(Deploy=4), Reserved6 0x4000 on; `Invoke(fuseLightTime)`: invalid →
  Reserved6 off; else Fire(player), Reserved6 off, SignalBroadcast(Attack).
- **Cannon.Fire / BaseMountable.FireProjectile**: raycast FirePoint fwd 0.25 mask 1237003025 (hit →
  offset = dist − 0.1); create AmmoPrefab at pos + fwd·offset; v = initialVelocity + fwd·speed, raised so
  dot(v,fwd) ≥ minSpeed (100); InitializeVelocity (LookRotation); creator/OwnerID = shooter; Spawn
  (TimedExplosive.ServerInit fuse, runSpawnHitChecks → CheckSpawnedInsideCollider).
- **Mortar.Fire**: offset = (Range(−n,n)·xCurve, Range(−n,n)·zCurve)(pitch01) [2 draws]; required
  velocity = max(CalculateDesiredLaunchVelocity(FirePoint, root + fwd·(dist+offset.y)), speed + dot(init,
  fwd), 0) with g·0.5; fires `GetOverrideProjectile(magazine ammo)`; OnProjectileFired; `Hurt(15,
  Generic, no protection)`; `StartLateralCurve(cross(up, flatFwd)·2x/t², t)`. Then `ApplyServerPitchRecoil`
  (Range(5,15) [draw]; pitch −= r, clamp; SendAimDirImmediate(true)).
- **AdminReload(i)** / `ballistagun.reload <int>` (admin; guns ≤ 10 m; reply "Reloaded {n} ballistas.",
  null player "Null player."): progress 1, StopReload, ammoPrefabs[clamp i], Reserved5 local, contents 1,
  immediate. `cannon.adminfire`: every loaded Cannon (Mortar too) → Fire(player); returns
  "Fired {all cannons} cannons.". `cannon.ignore_boat_mount_restrictions`: var, unused server-side.
- **Save/Load**: `ballistaGun {magazine{capacity,contents,ammoType}, reloadProgress, aimDir}` when
  `!isMountedOnVehicle || HasOwner` (network and disk). Load: magazine; server: progress, aimDir.
  PostServerLoad: CanRotate → RotateBallista(1000).
- **Hurt / OnDied / DoRepair**: with parent && owner Ballista → forwarded to the owner; OnDied kills the
  owner. Cannon `ScaleDamageForPlayer` adds mountedProtection to the mounted player's damage.

## 2. Phases (each independently testable)

### (a) Aim, mount, input, SendAimDir (+ Save, since every snapshot carries ballistaGun)
- New `crates/rsf-server/src/vehicle/ballista/`:
  - `mod.rs`: `Gun` component (kind Ballista/Cannon/Mortar, aim_dir, last_sent, reload_progress,
    reloader, magazine, timers: next_tick, last_tick, next_send_aim, aim_sync_at, fuse_at; per-entity
    `UnityRandom` for jitter), `server_init`, `frame` (due timers in net-id order), `on_rpc`, `save`/`load`.
  - `defs.rs`: entities.json fields + node chain (`GunDefs` resource, keyed by prefab id).
  - `pose.rs`: world poses of named nodes from root pose + yaw/pitch local overrides; HasGround,
    Cannon.HasGround, MoveMountAnchor, CanRotateInDirection, TryRotate/CheckBallistaBounds, CanSeeFirePoint.
  - `aim.rs`: UpdateManualAim, ClampPitch/Yaw, TryGetAppliedAimDir, RotateBallista, ResetAim, SendAimDir.
  - `hooks.rs`: OnPlayerMounted/Dismounted, AttemptMount, OnParentChanging, PlayerServerInput entry.
- Hooks in existing code: `vehicle/mount.rs` mount_player → `ballista::on_mounted`; attempt_mount →
  `ballista::can_attempt_mount` (unpinned only; pinned mounts keep the recording's decision);
  `vehicle/dismount.rs` dismount_player → `on_dismounted`; `vehicle/mod.rs` frame/on_rpc/save;
  `entity/tick.rs`: keep `input_state.mouse_delta` (new `ServerInput {buttons, mouse_delta}` component or
  Player field), NaN aim/mouseDelta → kick "Kicked: Invalid Rotation", mounted & !incapacitated →
  `vehicle::player_server_input(seat)`; `entity/save.rs` → `vehicle::save` writes `ballista_gun`
  (overrides the `Restored` copy).
- Math (`math/mathf.rs`, `math/rot.rs`; reuse `building::geom` euler/look_rotation/euler_angles like
  launcher.rs): DeltaAngle, Repeat, Approximately, LerpAngle, Quaternion.Lerp (Unity native: dot < 0
  negates, normalized), Quaternion.Angle, Quaternion == (dot > 1 − 1e-6), Slerp, InverseTransformDirection.
- Float: aimDir accumulates native LookRotation→eulerAngles→Euler every tick; we have f32 ports that are
  not bit-exact (math/rot.rs header). Expect ulp drift → see Q1.
- Random: `rand::range(world, "BallistaGun.ServerInit", 0, 1)` and `"BallistaGun.OnPlayerMounted"`; add
  both to `tools/tap/src/RandTap.cs` Sites. Jitter ±0.05 from the gun's own UnityRandom (vehicle convention).
- Timers: own component fields like `siege.rs` (`Reloader.next`), not `entity::invoke` (repeating).
- Tests: mount → immediate `CLIENT_ReceiveAimDir(pitch fwd, false)`; ticks with mouseDelta (pitch clamp,
  yaw clamp, buttons); SendAimDir threshold; RotateBallista convergence; snapshot `ballistaGun` fields.

### (b) Ammo and reload
- `ballista/ammo.rs`: GetAmmoFromPlayerInventory (`guns::ammo::find_ammo` + item lookup by id),
  LoadAmmo (+Mortar), SwitchAmmoTo (give back via `gather::give::give_item`/`item::take`, immediate
  update, `inventory_update` now), ReloadStart/Progress/Stop/Cancel with Cannon/Mortar overrides,
  AdminReload; `conn/console.rs` `ballistagun.reload`, `cannon.adminfire` (net-id order for Util.FindAll),
  `cannon.ignore_boat_mount_restrictions` (var).
- Flags: add to `base::flags`: RESERVED4 0x400, RESERVED5 0x800, RESERVED6 0x4000, RESERVED7 0x8000,
  RESERVED12 0x20_0000, UNUSED23 0x80_0000. Scoped `SendNetworkUpdate` = `NetworkDirty` once per scope.
- Tests: reload 40 × 0.1 s → Reserved4 on/off, Reserved5, item −1, immediate snapshots per tick;
  dismount/2D 3 m cancels; Cannon refuses without ammo and resets progress; switch returns ammo.

### (c) Firing
- `ballista/fire.rs`: FireClientProjectile, IsFireRPCInvalid (+Cannon), VerifyClientRPC (BallistaGun's
  own, AntiHack AttackHack logs; `entity::attack::desync_raw` vs maxdesync 0.8), ValidateFirePos,
  SERVER_OnProjectileFired, RequestLightFuse/LightFuse/Fire. `ballista/mortar.rs`: GetPitch01,
  GetDesiredDistance, GetRandomFireOffset [`Mortar.GetRandomFireOffset`], GetRequiredVelocity,
  CalculateDesiredLaunchVelocity, ApplyLateralCurve, ApplyServerPitchRecoil [`Mortar.ApplyServerPitchRecoil`];
  curves via `math::curve::evaluate`. Add both sites to RandTap.cs.
- `vehicle/fire_projectile.rs`: `BaseMountable.FireProjectile(GameObjectRef)` (catapult reuses later).
- `guns/fired.rs`: `Shot.weapon: Option<Entity>`; None → velocity scale 1, Modifier::DEFAULT.
  Effect via `guns::broadcast::projectile_effect(world, None, …)`.
- `weapons/data.rs` + `weapons/flight.rs`: `initial_velocity`, `run_spawn_hit_checks`, `mortar: bool`;
  `Body.lateral: Option<(PVec3, f32)>` added in projectile_step (`GetVelocityStep`); port
  `ServerProjectile.CheckSpawnedInsideCollider` at spawn. Explosion/damage: existing `explosive::dud::explode`
  and `radius` (damageTypes + playerDamage already parsed).
- Bolt impacts: unchanged `guns` OnProjectileAttack/Update path (radial + spawn mods ported).
- Tests: each IsFireRPCInvalid branch logs + no state change; good shot → FiredProjectiles entry, Effect,
  flags, aim sync; Cannon fuse 1 s → cannonball at 100 m/s; Mortar with fixed draws → velocity and lateral
  accel, condition −15, recoil aim; CalculateDesiredLaunchVelocity table tests.

### (d) Load, PostServerLoad, damage
- Load in `ballista::server_init` from `Restored.ballista_gun` / `persist::load::SavedRecord`;
  `post_load` → RotateBallista(1000) if CanRotate.
- `combat/hurt.rs` on_attacked / structure hurt: gun with Ballista parent → owner (vehicle deaths not
  ported: damage applies, death of non-heli vehicles still out of scope); OnDied → owner `die`.
  `combat/player.rs`: mounted on a Cannon → `mountedProtection` scale (truth/protection.rs).
  Mortar self-Hurt through `base_hurt` with Generic, no protection.
- Ballista `Reserved7`: no rigidbody → stationary = no `track` motion within 0.25 s && !AnyMounted.
- DoRepair: hammer repair is unported repo-wide (melee/mod.rs TODO) → defer.

### (e) TogglePlayerServerCollider
- `ballista/collider.rs`: capsule from the truth dump (`playerServerCollider` center/radius/height/
  direction/layer/$path), placed through the node chain (follows yaw/pitch);
  `phys.world.add_dynamic(Collider{Geom::Capsule, layer, owner: colliders::owner(net id)})` on mount,
  `remove_dynamic` on dismount; `ToggledCollider(DynamicHandle)` component rebuilt by
  `colliders::move_colliders` and removed in `remove_colliders`. No physics-bake/codec change (the bake
  skips disabled colliders on purpose).
- Also: colliders under rotating yaw/pitch children (mortar) stay at bake pose — known gap.
- Test: overlap/raycast hits the capsule only while mounted; owner = gun net id.

## 3. Verification

- Unit: `src/tests/ballista.rs` + `tests/ballista_fixture.rs` (truth entries for the 5 prefabs, node
  chain, ammo items, explosives) in the harness style of `weapons_fixture.rs`.
- Botfarm: no corpus/batch has ballista use → **new rsf-client template `siege`**
  (`crates/rsf-client/src/bot/templates/siege.rs`, keys BallistaGun.SERVER_*, Cannon.RequestLightFuse,
  BaseMountable.RPC_WantsMount, `ballistagun.reload`, `cannon.adminfire`): `entity.spawn` one of
  ballistagun.static / cannon.land.static / mortar.entity / ballista.entity 3 m ahead; `inventory.giveid`
  ammo (bolts, cannonball, mortar shells); mount; 1–2 s of ticks with `mouse_delta` + LEFT/RIGHT (rsf-client
  movement.rs needs a mouse_delta hook); SwitchAmmoTo; ReloadStart (one Cancel variant); ballista:
  FireClientProjectile from the muzzle (bot computes it from the same node data + last
  CLIENT_ReceiveAimDir) then OnProjectileUpdate/Attack; cannon: RequestLightFuse; mortar: wait;
  `ballistagun.reload 1`, `cannon.adminfire`; dismount. Run `task botfarm -- --scenarios siege`; replay
  diffs + coverage of the surface entries.
- Gate: `task gate TAG=ballista`; capdiff unaffected (no ballista in join).

## 4. Dependency-ordered tasks

T0 Fix siege.rs flag constants (Reserved4/12, Unused23) with base::flags consts; re-run replays.
T1 tools/truth BallistaGun node/collider dump → `task truth`; truth parse (`defs.rs`, vehicle_parts.rs).
T2 RandTap.cs: 4 new sites (tap mod rebuild for new captures).
T3 Math helpers + unit tests.
T4 (a) Gun component, server_init, save, mount/dismount hooks, tick input plumbing, aim, rotation, SendAimDir.
   Done: `vehicle/ballista/` (`checks.rs` holds the physics half of §2(a)'s `pose.rs`); fixture
   `tests/data/ballista_fixture.json` (static ballista). Open: `Transform.InverseTransformPoint` (MoveMountAnchor) not
   oracle-checked, a spawned child's networked rot still goes through `world_object::euler_of`.
T5 (e) collider toggle (needs T1, T4 hooks; `hooks::on_mounted/on_dismounted` TODO(T5)).
   Done: `ballista/collider.rs` (`entity::colliders::ToggledCollider`, re-placed on every
   `commit`, dropped by `remove_colliders`); `ballista/clipping.rs` = BaseMountable.IsSeatClipping
   (mount gate + ServerTick dismount, probed). Eye nodes (`eyePositionOverride`/`eyeCenterOverride`,
   `eyePos` on all five prefabs) are in the 2026-11-03 truth; IsSeatClipping probes equal vanilla's.
T6 (b) ammo/reload/admin console.
T7 weapons/data+flight: initial velocity, spawn hit checks, mortar lateral; guns/fired Option weapon.
T8 (c) fire.rs, fire_projectile.rs, mortar.rs (needs T6, T7).
   Done: `ballista/fire.rs` (client bolt, checks, fuse via `Gun.fuse` in `frame`), `ballista/mortar.rs`
   (spread, launch speed, lateral curve, recoil, condition loss), all probed; `math::curve::evaluate` =
   Unity's cached cubic (bit-exact vs a vanilla shot, `tests/ballista_mortar.rs`). Open: mortar
   FirePoint, muzzle and rider eyes (CanSeeFirePoint inputs) drift ≤ 2 mm from vanilla: the yaw/pitch
   pose (ServerTick's wall-clock dt Lerp, MoveMountAnchor's non-PhysX sweep), not the eye model.
T9 (d) load/post_load, hurt redirect, mounted protection, mortar condition, Reserved7.
   Done: `ballista/load.rs` (Load from `SavedRecord` in `server_init`, ours and vanilla's `.sav`;
   `post_load` from `persist::load::post_load`), `ballista/damage.rs` (`structure::hurt` passes an
   owned gun's hit to its Ballista: `Outcome::PassedOnDied`; Cannon/Mortar `mountedProtection` via
   `vehicle::scale_damage_for_player`), `ballista/owner.rs` (Ballista `Reserved7` = no pinned move
   within 0.25 s && !InUse). Tests `tests/ballista_load.rs`, `ballista_owner.rs`. Vanilla: three
   `entity.spawn <prefab> <pos> <dir>` guns + `ballistagun.reload 1` in one repro window, the next
   window's `window.sav` loaded into ours: `ballistaGun` bytes equal vanilla's (0 diffs); hurt
   redirect, mounted protection and Reserved7 are unit-tested only. OnDied's owner
   `Die()` unreachable in vanilla (Kill unparents first): not ported. Open: Reserved7 for other
   vehicles; a fresh Ballista's first awake moments.
T10 rsf-client mouse_delta hook + `siege` template; botfarm run; triage; VEHICLES.md section + ledger.

## 5. Open questions (recommendation first)

**Decided 2026-11-03:** Q1 = **bit-exact** (Unity native math matched against a vanilla oracle dump,
like `rand/unity.rs`'s cal table; no tolerance). Q2 = **full impact** (ragdoll mods, water explosion
effects, vehicle deaths from hits included). Q3–Q9: the recommendations below.

1. aimDir/rotation exactness: **tolerance 1e-4 in replay compare** (allow-list "native quaternion math")
   over chasing bit-exact Unity native LookRotation/eulerAngles; add a replay pin re-syncing aimDir to
   vanilla's sent `CLIENT_ReceiveAimDir` only if drift flips SendAimDir's 0.03° threshold in practice.
2. Impact scope: **ported mods + TimedExplosive radius damage only**; defer ItemModProjectileRagdoll,
   water-surface/underwater explosion effects (cannonball over water) and vehicle deaths from hits.
3. Physics checks (HasGround, MoveMountAnchor, side/bounds checks, CanSeeFirePoint): **port with
   rsf-physics** (pure queries); IsSeatClipping dismount → leave to the existing `mounts` pins.
4. Node data source: **truth dump** (server prefab, existing helpers) over a new placebake mode.
5. Collider toggle: **runtime capsule from truth** over baking disabled colliders into colliders.bin.
6. InvokeRandomized jitter (SendAimDir 0.2 ± 0.05): **per-gun UnityRandom** (vehicle convention); pin
   send times only if the botfarm shows cadence divergences.
7. Boats (cannon.deployed on PlayerBoat, useVehicleParentYaw with a boat root): **out of scope**;
   unparented cannons and cannon.land.static only.
8. `RefreshLastUseTime`, NpcNoiseManager, InSafeZone, waterlogging: **no-ops/false** (subsystems
   unported), each noted in the port tag.
9. DoRepair: **defer** with the hammer's DoRepair.
