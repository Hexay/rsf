# Electricity handover (fix-io6)

Branch `fix-io6` (worktree `/srv/agents/work/rf-io6`), master merged (fix-io5 in). Every port
carries `/// port:`; IO ports are checked by `cargo test -p rsf-io --test vectors` (dirs
`data/vectors`, `io-queues`, `io-logic`, `io-devices`, `io-kinetic`; `RSF_IO_VECTORS=<dir>` runs
one), CCTV identifiers by `cargo test -p rsf-deploy --test vectors`. Earlier work: git history of
this file.

## Done (fix-io6)

1. **Sprinkler splash targets** (`io/splash.rs`, DEPLOYABLES.md § IO graph): SplashableGrid of
   planters around the moved trigger, `IsVisible` on non-IO targets (net index, was IO-only:
   no splash ever landed), `Sprinkler.Save/Load` (`currentFuelType`), the farm's splash inside
   rsf-io's lent-draw frame (`farming::with_farm` keeps its own stream there; it panicked).
2. **Splash world check**: `data/scenarios/io-splash.txt` (`rsf.wire` now runs under
   `+rsf.scenario`), vanilla `out/vectors/io-splash`; planter water 285/0/0 on both
   (DEPLOYABLES.md § IO graph has the commands). Vanilla's disk save reuses the save cache: the
   scenario calls `SendNetworkUpdate` on the planters first.
3. **CCTV Load clamp on restarts**: `cctv::server_init` clamps unless `SpawnPins::live_save`;
   `replay statediff --roundtrip`'s reference clamps again. The m2 save → det-end.sav shows
   vanilla's own 0 → -1 flip.
4. **CCTV identifiers** (`rsf_deploy::cctv`, server `electric/cctv.rs` + `cctv_rpc.rs`): SetID,
   CanChangeID, UpdateIdentifier against the RC registry (`Camera::installed`: static cameras at
   ServerInit; deployed ones need power, which has no node), RPCs Server_SetID,
   Server_AdminUpdateIdentifier, SERVER_RequestOpenRCPanel. Vectors: `data/vector-probes/cctv.toml`
   + `data/scenarios/cctv.txt`, raw capture `out/vectors/cctv` (FRAMES=640), the three
   PoweredRemoteControlEntity files in data/vectors.

## Open (next)

- **CCTV**: `Server_SetDir` / `SetLookingAtPoint` (vectors recorded: `out/vectors/cctv`; needs the
  yaw child's local offset — not in truth — and server math, so not in rsf-deploy), power →
  `UpdateRCAccess` (CCTV_RC has no rsf-io node), AutoTurret/Drone registry members, `Hurt` →
  `TryDisableCamera` (both captured prefabs have `disableWhenShot` false), our scenario runner
  has no `rsf.call` for cameras (world compare of cctv.txt not done).
- **Splash**: trigger contents (players: `TriggerSplashable` line of sight), the other grid
  splashables (BaseOven, Candle, Torch, PaddlingPool, Beehive, DeployableSiegeExplosive,
  SprayCanSpray), `CanEverSplashEntity`'s IO-connected test, `Hurt(DecayPerSplash)`, the save
  cache (ours always saves live state).
- **WaterCatcher save**: syncVars and output `originPosition`/`worldSpaceRotation` differ from
  vanilla's (io-splash statediff).
- **ModularCarGarage** (census top): FixedUpdate's idle path = `Reserved10` from `playerTrigger`
  contents + `SetOccupantState(false…)`; needs the occupant trigger and ModularCar
  `CouldBeEdited`/lift magnet: a vehicles-side port.
- **Climate weather state**: overrides only; the preset fade needs presets in truth.
- Not ported: `WaterCatcher.CheckPushLiquid`'s prefabID 2150367216 stop, crude limits, oil pump
  warm-up, `OpenTap`, `WaterLevel`, `ConsiderConnectedTo`, WaterResourceLocation's offset.

## Gate state

`tools/fixgate.sh` green at 72a97d5a (out/gate/rf-io6-20261113-105628): regress 165/165.
rsf-deploy is outside the gate's package list: `cargo clippy/test -p rsf-deploy` by hand.

## Install at merge

Nothing shared. New vanilla captures (mine, not shared inputs): `out/vectors/io-splash`,
`out/vectors/cctv`; install clone `/srv/agents/work/rust-builds/26139947-io6`.
