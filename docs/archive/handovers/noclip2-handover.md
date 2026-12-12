# noclip2 handover (fix-noclip2)

> Archived 2026-12-08: PoolTable wired; kept for its open items and repro gotchas.

## Done
- **PoolTable wired** (`deployable/games/pool.rs`, `pool_host.rs`, `pool_spline_port.rs`, `pool_params.rs`):
  RPC_StartSinglePlayerGame / StartMultiplayerGame / JoinGame / RequestMount / RequestShoot / RequestResetGame /
  RequestCancelGame, the four Pooltable invokes, InitShared+ServerInit at spawn, Save's `pooltable` proto.
  Pool ports run on state copied out of the `Pool` component; sends and spawns queue as `pool_host::Op` and
  flush after the state is stored (a `Save` during an immediate update sees the new state; send order is kept).
- **MountPlayerAtTable**: closest WalkingSpline distance → TryFindFreeSplineDistance (walkAreaCheck OBB, mask
  1235298561, owners under the table ignored) → TryGetSplinePose → pooltable.mountable parented to the table,
  Spawn, MountPlayer, RPC_OpenPoolUI. The mountable's dismount kills it (`pool::on_player_dismounted`, called
  from `vehicle::dismount` after ForcePositionTo, as in BaseMountable.DismountPlayer).
- **Truth**: `tools/truth` step `worldsplines` (PrefabSplineDump.cs) → `worldsplines.json` (every prefab's
  WorldSplines; today only pooltable.deployed). Loader `truth::world_splines` (optional file) sets
  `PrefabInfo.components.world_splines`. Staged: out/truth-stage/pooltable/worldsplines.json. Without it a
  table never seats anyone.
- **PooltableParams** from the prefab's entities.json fields (`PooltableParams::from_fields`); "Pooltable"
  joined `events::RAW_FIELD_TYPES` so `PrefabInfo.io` keeps them.
- **kill guard** (`entity::kill::kill_mode`): a Kill of an entity already inside `destroy` returns, as
  vanilla's Kill does once DoEntityDestroy has set IsDestroyed. Before this, the pool mountable's
  dismount (from its own DoServerDestroy) destroyed it twice and panicked in spawn_group retire.
- **A/B vs master 3109a9cbc** (out/ab-runs/noclip2-pool): outputs other than coverage.json moved only in
  pool entries. End saves moved in netids-containers-s30 / wtimers-lootunsaved-s30 (metersWalked closer:
  vanilla 13.994798, ours 10.352463 → 11.017667) and tapclock-loottags-s22 (392 → 221 state
  differences; rsfbot0's pool-table life now pairs with vanilla's).
- **siege-wire-s4 DoPlace**: not a refusal. Vanilla places woodbox 33588 at the exact target at 10.695 s and sends
  it to 7547 only (the placer, teleported at 9.303, is not yet in that cell's group); ours places 33606 the same
  way. Repro kit: data/repro/doplace-silent.{txt,probes.toml}, bot step `place <item> <prefab> [ahead] [x z]`.

## Next
1. siege-wire-s4 box: neither side destroys or displaces it. The byte diff is ours not replaying the cached
   network bytes (vanilla's 82-byte sends omit the `ownership` that OnDeployed set after Spawn's
   serialization), being fixed on fix-netcache. Still open: the hit at 28.863 leaves health at
   vanilla 140.34 (0x430c56da) vs ours 140.405 (0x430c67ac).
2. Pool TODO(exact): `pool.show_tooltips` convar and toasts, winEffect position, Time.timeAsDouble,
   PooltableMountable.SplineDistance (RPC_UpdateSplineDistance's walk is unported).

## Gotchas
- The first `place` after `give` in a repro script fails IsActiveItem (the bot wields too late); place twice.
- `repro up --bots 2` with `only` steps lost bot 0's give and place. Use one bot plus `console` steps.
- games_ports unit tests pin their own small table geometry; the prefab defaults are pooltable.deployed's.
