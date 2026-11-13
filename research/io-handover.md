# Electricity handover (fix-io5)

Branch `fix-io5` (worktree `/srv/agents/work/rf-io5`), from fix-io4, origin/master merged
(fix-gatherfarm still not on master: the sprinkler's server splash path is not wired). Every port
carries `/// port:`; checked by `cargo test -p rsf-io --test vectors` (dirs `data/vectors`,
`io-queues`, `io-logic`, `io-devices`, `io-kinetic`; `RSF_IO_VECTORS=<dir>` runs one). Earlier
notes: git history of this file.

## Done (fix-io5)

1. **Fluid network** (rsf-io `liquid.rs`, `liquid_drain.rs`, `liquid_push.rs`, `liquid_env.rs`,
   `fluid.rs`, `catcher.rs`, `pump.rs`, `sprinkler.rs`; DEPLOYABLES.md § IO graph). io-kinetic
   recaptured with `inputs.*.handlePosition`, `currentFuelType.shortname`, `Eyes.position`, the
   powergrid statics, `weather.fog 0.4` / `weather.rain 0.6` from frame 1100, wc2's
   `OnCircuitChanged`, and probes on Climate.GetFog/GetRain/GetSnow, WaterCatcher.TestIsOutside,
   PlanterBox.WantsSplash/DoSplash, BaseEntity.IsVisible. io-kinetic is in the gate: **403/403,
   0 skips** (was 187 pass / 17 fail / 185 skip). io-queues: 236 pass (WaterCatcher.CollectWater's
   known gap gone; the wheel's `wwm` gap stays). Catcher collection rates confirmed by the capture:
   ceil(10 × (0.25 + fog·2 + rain·500 + snow·0.5)) = 3011 at fog 0.4 / rain 0.6.
2. **SlidingProgressDoor.ServerUpdate fail / WheelSwitch rows**: `WheelSwitch.IOInput` used Rust
   `clamp(0, amount)` on a negative bleed (panics; Mathf.Clamp lets min win) — `base::clamp_f`.
   Powered/CancelPlayerRotation/StoppedRotatingCheck were untraced (callees missed). WheelSwitch
   all pass (CancelPlayerRotation 2, IOInput 1, Powered 3, SetRotateProgress 4,
   StoppedRotatingCheck 2); SlidingProgressDoor.ServerUpdate 11/11.

Census (`task rsre -- census 26139947 out/census/26139947.raw.json --repo <worktree>`; the shared
`out/census/26139947.{json,md}` were restored afterwards): electricity called-unported 357 → 343.

## Open (next)

- **Server liquid mirror**: `Liquid::item` is rsf-io's; the catcher/barrel LootInventory is not
  written from it (nor polled into it: `liquid::set_item` is the entry point). Creating the water
  Item takes item uids (`Net.sv.TakeUID`) where vanilla does — expect regress entries to move
  (uid-order); gate it alone. Restored saves don't seed `Liquid::item` from the container either.
- **Server Env** (`io/queues.rs` `ServerEnv`): `climate` (weather convars / Climate), `is_outside`
  (SphereCast r = rainTestSize, 256 m, mask 161546513), `water_at` (WaterResource at
  `WaterResourceLocation`), `splash_candidates` (SplashableGrid r = sprinklerRadius around
  Lerp(eyes + up·r/2, eyes + up·sprinklerEyeHeightOffset·clamp(angle/180, .2, 1), .5), the
  trigger OBB, CanEverSplashEntity) + `wants_splash`/`do_splash` → `rsf_farm::planter` (on
  fix-gatherfarm). Sprinkler `eyes`/`up` and the pump's location need host_init values.
- Not ported: `WaterCatcher.CheckPushLiquid`'s prefabID 2150367216 stop, crude limits
  (LiquidContainerCrude), oil pumps (multiplier, warm-up, OnWaterMoved flag), `SVDrink`,
  `OpenTap`, `WaterLevel` sync var (replicateWaterLevel), dynamic splash trigger contents,
  `Hurt(DecayPerSplash)` (host invoke `sprinkler::HURT`, a no-op; ported sprinklers have 0),
  `ConsiderConnectedTo` (always none), `ItemManager.DoRemoves`' exact frame phase.
- Queue types not started: CCTV_RC (ServerTick's only observable is Locked while viewed),
  ModularCarGarage (top of the census: HasOccupant/FixedUpdate), SpinnerWheel (Signage subclass).
- Wheel `wwm` mountable (io-queues known gap), `queues::SAMPLER_LOCAL` placeholder, FindDoor
  nested in DoAction not recorded (fix-io3 notes).
- Census top unported electricity: TriggerBase.HasAnyContents, ModularCarGarage.*, Climate
  weather getters, PowergridManager.Server_GetPowerPlantInsertedFuses, CCTV_RC.*.

## Gate state

`tools/fixgate.sh` did not complete: the run was killed while queued for the shared build lock,
so no stage ran. Checked separately at 05009853: rsf-server `--profile sim` build clean, porttags lint
0 missing, rsf-io clippy clean, rsf-io vectors as above. Run `tools/fixgate.sh` before merge.

## Install at merge

Nothing shared: no out/truth, out/physics or bake changes.
