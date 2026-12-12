# vecline-port handover

Line: port-class vector failures (docs/net/VECTOR-LINE.md § Triage). Branch fix-vecport (base origin/fix-triage).

## Fixed
- crates/rsf-unity/src/unity/native.rs `angle_axis` → native Deg2Rad is `(a/360 + a/360) * PI` (UnityPlayer.so
  0x7f8080, constants 0x160580 = 360, 0x160370 = PI, 0x1607a8 = 0.5); the old `a * (PI/180)` missed 42% of
  angles by 1 ulp. T7 (AutoTurret.IdleTick/RunScheduledTick/UpdateAutoTurretTick.RunJob) was this.
- Native fuzz (scratch, not tracked): every Quaternion/Vector3 icall in out/truth/26139947/unitymath_icalls.json
  (LookRotation, FromToRotation, Inverse, Lerp*, Slerp*, Euler↔rad, AngleAxis, Vector3 Slerp*/RotateTowards,
  PerlinNoise) vs rsf-unity: 0/3M differ after the fix. Harness shape: dlopen UnityPlayer.so, base = dladdr of
  `_Z10PlayerMainiPPc`, call base+offset with 16-byte-aligned float4 in/out pointers.
- BaseVehicleModule.GetNumSocketsTaken: takes the module entity (vehicle/conditionals/mod.rs).
- AIHelicopterAnimation.{UpdateForwardBackTilting,UpdateStrafeTilting,ModifyHelicopterAngles}: invokers
  (events/heli/vector.rs `on_anim`).
- NPCAutoTurret.IsEntityHostile: (turret, ent), secondsSleeping inside; the replay stand-in uses `hostile_for`.
- AutoTurret.IsAuthed(BasePlayer): autoturret/scan.rs `authed` tagged, always calls IsAuthed(userID).
- HarborCraneContainerPickup.ReplenishContainers(int): param `total_containers` (arg name); now 2 FAIL-UNMODELLED
  (pre maxTargetHeight not settable; queued targetEntity net ids differ): bench, not port.

## Misclassed as port (not ours to fix)
- T5 (TargetScan/RunJob timers): vectors lack targetTrigger.entityContents and the players → capture.
- SamSite V/E/D, ConversationCondition.Passes (provider arg), IsDestinationValidForCrane (destination arg),
  OfflineMetabolism (timeSinceLastMetabolism unrecorded), ToggleableLightWeapon/Strip (ServerFall flag):
  capture/bench.
- capture: RelationshipManager timeSinceSeen (load round-trip), UpdateNetworkGroup/ShouldInheritNetworkGroup
  (save container UID).
- bench: RidableHorse.CanOpenStorage (mounted), GetDriver V3 (bike bone), IsMoving (TrainCar time 1/32),
  UpdateContainer (Connected), ReplenishContainers (pre maxTargetHeight not settable).
- fused-ret: get_allMountPoints, Bike.GetFuelFraction, GetAimToTarget, UpdateContainer.
- All handed to fix-vecfirst.

## Open (sized)
- NetworkPositionTick: 194 skips are bench (pre HasBrain not settable); position-tick/known.txt E1/E2.
  ItemPickup (DroppedItem) lastGood*/hadParent: unmodelled (CheckValidPosition not ported).
- S3 bone-frame ulps (TimedExplosive.DoStick/PostServerLoad, Door.ReparentDisabledExplosives): rsf-physics
  chain fold vs Unity's animated hierarchy; needs a native TransformHierarchy oracle.

## fix-vecport2 (--det)
- spawn/quat.rs: every op wraps rsf-unity (was hand-written Euler/AngleAxis/LookRotation/eulerAngles/mul).
  building/geom.rs re-exports rsf-unity's. math.rs `forward_from_euler` = Euler * forward.
- Hand-written native math swapped: GetDropVelocity's AngleAxis, ThrownWeapon lift, Player.transform_forward
  (FinishLoading, consume self-hit). Remaining `PI/180`/`to_radians` sites are managed Mathf.Deg2Rad (exact).
- BaseVehicle.TransformChanged per NPT run (settle.rs, was frame-end scan) + its watch fields; the
  NPT invoker runs vehicles and physics bodies: 64 → 157 pass.
