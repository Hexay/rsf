# Electricity handover (fix-io4)

Branch `fix-io4` (worktree `/srv/agents/work/rf-io4`), from fix-io3, origin/master merged
(fix-gatherfarm not on master yet: sprinklers untouched). Every port carries `/// port:`; checked by
`cargo test -p rsf-io --test vectors` (dirs `data/vectors`, `io-queues`, `io-logic`, `io-devices`,
`io-kinetic`). fix-io3's notes: git history of this file.

## Done (fix-io4)

1. **HBHFSensor on the server** (`crates/rsf-server/src/io/detector.rs`): the
   `PlayerDetectionTrigger` is a SphereCollider r = 13 on the prefab root, Player layer (client
   bundle via `rsf-assets-scan --prefab …hbhfsensor.deployed.prefab`; truth components.json lacks
   it). Each Network run: overlap → OnObjects / OnEmpty through rsf-io; `CountDetectedPlayers`:
   dead/sleeping skipped, `GetPrivilege` once (boats not modelled), Reserved3/4 filters,
   `IsVisible(eye, closest, range)` + `CanSee(closest, closest+0.5·dir)`. Not vector-checked
   (server side); rsf-io's sensor vectors are fix-io3's.
2. **CeilingLight.RefreshGrowables** → `farming::artificial::ceiling_light_refresh`
   (Vis.Entities mask 524288 around the light − `ceilinglightheightoffset`) →
   `rsf_farm::planter::ceiling_light_refresh` (`PlanterBox.ForceLightUpdate` once per planter,
   `CalculateQualities(false, true)`, Dirty). Not vector-checked.
3. **Kinetic path** (`rsf-io/src/kinetic.rs`): ProgressDoor IOInput/AddEnergy/ResetIOState,
   SlidingProgressDoor Spawn/ServerUpdate/UpdateProgress, WheelSwitch IOInput/SetRotateProgress/
   StoppedRotatingCheck/BeginRotate/CancelPlayerRotation/RotateProgress/Powered; server RPCs,
   rotator check (host invoke), sphereEntity save/load. Capture `data/vectors/io-kinetic`
   (389 vectors): ProgressDoor.IOInput 4/0, SlidingProgressDoor.UpdateProgress 8/0,
   SlidingProgressDoor.ServerUpdate 10 pass / 1 fail (not triaged). The dir is NOT in
   `tests/vectors.rs` yet: its fluid vectors fail where they reach unported classes
   (IOEntity.GetCurrentEnergy 2, IOEntity.MarkDirty 4, Splitter.GetPassthroughAmount 2: a
   FluidSplitter typed as Splitter). Add it once those are ported or skipped. WheelSwitch rows
   were cut from the run's output: rerun
   `cargo test -p rsf-io --test vectors -- --nocapture` with the dir added.

Census (`task rsre -- census 26139947 out/census/26139947.raw.json`): electricity called-unported
went from 363 to 357.

## Open (next)

- Queue types not started: CCTV_RC (no remote control on the server: ServerTick's only
  observable is Locked while viewed), ModularCarGarage (vehicles' lift, 1254 lines), SpinnerWheel
  (Signage subclass).
- Fluid network: `data/vectors/io-kinetic` already holds LiquidContainer (UpdateOutputs,
  PushLiquidThroughOutputs, UpdateDrainAmount, CalculateCurrentEnergy, OnItemAddedOrRemoved,
  UpdatePushLiquidTargets), WaterCatcher.AddResource/CollectWater, Sprinkler (DoSplash,
  RefreshSprinklerState, SetFuelType, UpdateHasPower), WaterPump (CreateWater, UpdateOutputs),
  FluidSplitter vectors — port against them. Sprinkler splash → farming splash path after
  fix-gatherfarm lands.
- Catcher liquid (io-queues known gap): `collectionRates` "Water Catcher Collection Rates" =
  base 0.25, fog 2, rain 500, snow 0.5 (rsf-assets-scan --behaviour WaterCatcherCollectRate;
  static producers: base 10/6/20). Needs `Climate.GetFog/GetRain/GetSnow` recorded (probe them
  with `ret = true`) and `TestIsOutside`; the io-queues vectors imply fog ≈ 0.35.
- Wheel `wwm` mountable (io-queues known gap), `queues::SAMPLER_LOCAL` placeholder,
  FindDoor nested in DoAction not recorded (fix-io3 notes).
