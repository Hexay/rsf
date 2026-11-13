# Electricity handover (fix-io5)

Branch `fix-io5` (worktree `/srv/agents/work/rf-io5`), origin/master merged 2026-11-13
(fix-gatherfarm still not on master: the sprinkler's server splash path is not wired). Every port
carries `/// port:`; checked by `cargo test -p rsf-io --test vectors` (dirs `data/vectors`,
`io-queues`, `io-logic`, `io-devices`, `io-kinetic`; `RSF_IO_VECTORS=<dir>` runs one). Earlier
notes: git history of this file.

## Done (fix-io5)

1. **Fluid network** in rsf-io (DEPLOYABLES.md § IO graph); io-kinetic 403/403 in the gate.
2. **WheelSwitch / SlidingProgressDoor** rows all pass (`base::clamp_f`).
3. **Catcher server side** (session 2): `io/liquid.rs` mirrors `Liquid::item` ↔ `LootInventory`
   slot 0 (write-back after every graph call, a new water item takes its uid there; loot/drink
   changes polled per frame into `liquid::set_item`; restored containers seed silently, a fresh
   `startingAmount` runs `OnItemAddedOrRemoved` + autofill). `metabolism/weather.rs`:
   Climate.GetFog/GetRain/GetSnow from the `weather.*` overrides (farming's GetRain moved here),
   checked against io-kinetic's recorded callees (`weather::tests`, 6/6). ServerEnv answers
   `is_outside` (SphereCast up, r = rainTestSize, 256 m, mask 161546513) and `water_at` (pump
   origin). Oil pumps save/load `savedOilProductionWarmUp` (statediff roundtrip had 3 crude
   pumps without genericFloat1).
4. **Water wheel mountable**: rsf-io `mountable_ref` + `wwm` cache, `Env::wheel_mountable`;
   io-queues' PowerUpdate recaptured with `waterWheelMountableRef.uid` (probe toml) — 5/5, the
   known gap is gone (io-queues 237 pass, 0 fail, 61 skips). Server: `io/wheel.rs` links the
   child, genericEntRef1 sent; `vehicle/waterwheel.rs` ports WaterWheelMountable
   (PlayerServerInput drains + toast + Reserved11, OnPlayerDismounted, AttemptMount open side).
   No vectors for the seat (the io-queues scenario has no rider).
5. **Loot Open flag** on a non-placed container (water barrel, any ContainerIOEntity without
   `Placed`): `panel::set_open` never set it (no `Placed`) and IO flushes overwrote it; now
   `ctx::set_local` (BaseFlags, mirrored to the node, OnFlagsChanged as vanilla's SetFlag).

Census (`task rsre -- census 26139947 out/census/26139947.raw.json --repo <worktree>`; restore
the shared `out/census/26139947.{json,md}` afterwards): electricity called-unported 357 (master)
→ 343 (session 1) → 336.

## Open (next)

- **CCTV_RC**: `deployable/electric/cctv.rs` (session 2, last commit) ports rcEntity save/load,
  `#ID`, password "", zoom kept as loaded (no Load clamp: end saves keep -1); raw prefab fields via `events::RAW_FIELD_TYPES`. Next:
  Server_SetDir / Server_SetID / SERVER_RequestOpenRCPanel, the RC registry (`IDInUse`,
  InstallControllable on power). Viewing needs ComputerStation (`ServerTick`'s Locked is never
  observable without it). No vectors yet: needs a probe set + scenario (deployed cam, static
  cam, `rsf.call` Server_SetDir) — check `CCTV_RC.Save`/`Load` against them.
- **ModularCarGarage** (census top): FixedUpdate's idle path = `Reserved10` from `playerTrigger`
  contents + `SetOccupantState(false…)`; ServerInit forces it, Save writes `vehicleLift`
  (platformIsOccupied/editable/driveable/lockState). Occupancy needs the occupant trigger and
  ModularCar `CouldBeEdited`/lift magnet: a vehicles-side port (1254 lines).
- **SpinnerWheel**: already ported in `deployable/games/spinner.rs` (RPC_Spin, Update_Server,
  RPC_AnyoneSpin); nothing IO-side left.
- **Climate weather state**: only overrides; the seeded preset fade (`Climate.Update`:
  WeatherPresets by `World.Seed` + TOD ticks, Fade/Override, rain grace) needs the presets dumped
  by the truth extractor (not in truth yet).
- Server splash targets (`splash_candidates`/`wants_splash`/`do_splash`) wait for
  fix-gatherfarm's `rsf_farm::planter`.
- Not ported: `WaterCatcher.CheckPushLiquid`'s prefabID 2150367216 stop, crude limits, oil pump
  warm-up/multiplier, `SVDrink` through the graph (it edits the LootInventory; the poll follows),
  `OpenTap`, `WaterLevel` sync var, `Hurt(DecayPerSplash)`, `ConsiderConnectedTo`,
  `ItemManager.DoRemoves`' exact frame phase, WaterResourceLocation's offset (pump origin used).
- `queues::SAMPLER_LOCAL` placeholder, FindDoor nested in DoAction not recorded (fix-io3 notes).

## Gate state

`tools/fixgate.sh` on b7acdd5e (out/gate/rf-io5-20261113-034412): build, porttags, tests,
clippy ok; regress 165/165 pass. The CCTV commit after it was build-checked only (no gate).

## Install at merge

Nothing shared: no out/truth, out/physics or bake changes.
