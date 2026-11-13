# Electricity handover (fix-io6)

Branch `fix-io6` (worktree `/srv/agents/work/rf-io6`) from origin/fix-io5 3b9f2f7e (master merged,
fix-gatherfarm in). Every port carries `/// port:`; checked by `cargo test -p rsf-io --test vectors`
(dirs `data/vectors`, `io-queues`, `io-logic`, `io-devices`, `io-kinetic`; `RSF_IO_VECTORS=<dir>`
runs one). fix-io5's work (fluid network, catcher server side, Climate getters, water wheel
mountable, loot Open flag, CCTV_RC save/load): git history of this file.

## Done (fix-io6)

1. **Sprinkler splash targets** (`io/splash.rs`, DEPLOYABLES.md § IO graph): the server `Env`
   answers `splash_candidates` (SplashableGrid of planters, cell order + net id; the moved
   trigger's OBB vs `WorldSpaceBounds`), `wants_splash` / `do_splash` (rsf-farm planter).
   Sprinkler `eyes`/`up` set at ServerInit (were zero). `math::unity::native::from_to_rotation_q`
   (`Transform.up` setter). Trigger geometry from a recapture with new io-kinetic probe state
   (`out/vectors/io-kinetic-io6-vec`, not copied into data/: only state fields added): capsule
   r 3, h 1, Y axis, centre 0; Eyes local (0, 0.5, 0); after the move the trigger is at the lerp
   point, rotation (1, 0, 0, 0), bounds extents (3, 3.0000048, 3). In that run both sprinklers
   find the planter on every refresh (6/6 DoSplash records: IsVisible → planter, DoSplash 15).
   **Unchecked on ours**: no world compare yet (see Open).

## Open (next)

- **Splash world check**: the io_world harness can't run io-kinetic.txt (quoted prefab paths
  with spaces, `rsf.plant`, `rsf.set storedEnergy`, kinetic `rsf.call`s); `+rsf.scenario`
  + `replay statediff` vs `out/vectors/io-kinetic-io6/det-end.sav` (planter water) is the way
  (FARMING.md § `+rsf.scenario`). Then the trigger's contents (players: `TriggerSplashable`
  line-of-sight cache, an rsf-io `Env` hook for the dynamic section), the other grid splashables
  (BaseOven, Candle, Torch, PaddlingPool, Beehive, DeployableSiegeExplosive, SprayCanSpray: small
  Wants/DoSplash bodies, each registers in ServerInit/PostServerLoad), `CanEverSplashEntity`'s
  IO-connected test, `Hurt(DecayPerSplash)`.
- **CCTV_RC**: `deployable/electric/cctv.rs` ports rcEntity save/load, `#ID`, password "", zoom
  kept as loaded (no Load clamp: end saves keep -1); raw prefab fields via
  `events::RAW_FIELD_TYPES`. Next: Server_SetDir / Server_SetID / SERVER_RequestOpenRCPanel, the
  RC registry (`IDInUse`, InstallControllable on power). Viewing needs ComputerStation
  (`ServerTick`'s Locked is never observable without it). No vectors yet: needs a probe set +
  scenario (deployed cam, static cam, `rsf.call` Server_SetDir).
- **ModularCarGarage** (census top): FixedUpdate's idle path = `Reserved10` from `playerTrigger`
  contents + `SetOccupantState(false…)`; ServerInit forces it, Save writes `vehicleLift`.
  Occupancy needs the occupant trigger and ModularCar `CouldBeEdited`/lift magnet: a
  vehicles-side port.
- **SpinnerWheel**: already ported (`deployable/games/spinner.rs`); nothing left.
- **Climate weather state**: overrides only; the preset fade needs presets in truth.
- Not ported: `WaterCatcher.CheckPushLiquid`'s prefabID 2150367216 stop, crude limits, oil pump
  warm-up, `OpenTap`, `WaterLevel`, `ConsiderConnectedTo`, WaterResourceLocation's offset.

## Gate state

Not gated yet: build clean, `cargo test -p rsf-server -p rsf-io -p rsf-farm` all pass.

## Install at merge

Nothing shared.
