# Electricity handover (fix-io7)

Branch `fix-io7` (worktree `/srv/agents/work/rf-io6`), from fix-io6 + master. Every port carries
`/// port:`; IO ports are checked by `cargo test -p rsf-io --test vectors` (dirs `data/vectors`,
`io-queues`, `io-logic`, `io-devices`, `io-kinetic`; `RSF_IO_VECTORS=<dir>` runs one), CCTV
identifiers by `cargo test -p rsf-deploy --test vectors` (now in `tools/fixgate.sh`'s package
list), CCTV aim by `cargo test -p rsf-server --lib cctv_aim`. Earlier work: git history of this file.

## Done (fix-io7)

1. **fixgate covers rsf-deploy** (test + clippy).
2. **CCTV aim** (`deployable/electric/cctv_aim.rs`): `SetLookingAtPoint`, `Server_SetDir`; yaw
   chain read off the bundles (`rsf-assets-scan <install>/Bundles --prefab <path>`), vectors 4/4
   bit-exact incl. `yaw.position`. **Power**: rsf-io `Kind::Cctv` (consumption 3) → host request
   `UPDATE_RC_ACCESS` → `cctv::update_rc_access`. Scenario calls (`cctv_scenario.rs`). World
   check of `data/scenarios/cctv.txt`: every camera's `rcEntity` equals vanilla's.
3. **Splash targets** (`io/splash_targets.rs`): BaseOven, Candle, DeployableSiegeExplosive,
   SprayCanSpray; grid membership on OnDeployed (planner deploy, scenario `rsf.call x OnDeployed`)
   or PostServerLoad (`lifecycle::init_restored`). World check `data/scenarios/io-splash2.txt`
   (vanilla `out/vectors/io-splash2`): equal but a charcoal item uid.
4. **WaterCatcher save**: `LiquidContainer.RefreshWaterLevel` (auto-saved sync var 0 on every
   Liquid node, `io/liquid.rs`); scenario `rsf.wire` = `ConnectTo`'s plain overload
   (`wire::connect_plain`: output origin / line-end rotation). io-splash2's catcher is equal.

## Open (next, by census calls; ModularCarGarage = vehicles agent)

- **Climate weather state** (census #4–6, #22–23): overrides only; the preset fade needs presets
  in truth.
- **PowergridManager** (#7 `Server_GetPowerPlantInsertedFuses`): no server entity yet; rsf-io has
  only `powerline_energy` as a world input. Needs ServerInit/ServerTick (stages, flags, fuse
  deterioration) and the power plant's fuse sockets.
- **CCTV `ServerTick`** (#16–17, #19): `UpdateRotation` moves server-only transforms; observable
  only through `Locked` while viewed (`Reserved5`), which needs ComputerStation viewing. Also:
  `Hurt` → `TryDisableCamera` (no captured prefab has `disableWhenShot`), CargoShip camera aim,
  AutoTurret/Drone registry members.
- **BiofuelGenerator** (#31–35): not ported.
- **Splash**: trigger contents (players, `TriggerSplashable` LOS), torches, paddling pools,
  beehives, `CanEverSplashEntity`'s IO-connected test, `Hurt(DecayPerSplash)`, the save cache.
- Not ported: `WaterCatcher.CheckPushLiquid`'s prefabID 2150367216 stop, crude limits, oil pump
  warm-up, `OpenTap`, `ConsiderConnectedTo`, WaterResourceLocation's offset.

## Gate state

`tools/fixgate.sh` green at b64509be (out/gate/rf-io6-20261113-125335): porttags, tests, clippy
(now with rsf-deploy), regress 165/165 (ALL selected: rsf-io's `kind.rs` changed).

## Install at merge

Nothing shared. New vanilla capture (mine): `out/vectors/io-splash2`; install clone
`/srv/agents/work/rust-builds/26139947-io6`.
