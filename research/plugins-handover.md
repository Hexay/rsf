# Oxide plugin host: handover (2026-11-17, fix-plugins19)

Branch `fix-plugins19` (origin/master 274ef6e7 incl. fix-plugins18 + work below), worktree
`/srv/agents/work/rf-plugins5`.
ABI **14** (13 → 14: `ManagedApi.user_approve`; HostApi `spawn_populations`, `spawn_command`,
`water_factor`, `world_prefabs`). The shared `out/plugins/26139947` needs `task plugins:build`
after the merge (a 13 host refuses a 14 server: plugins off).
Branch host: `out/plugins19/host` (stand-in `out/plugins19/standin`); tests: `out/plugins19/t.sh`;
gate with `RSF_PLUGIN_HOST=…/out/plugins19/host tools/fixgate.sh`. Truth: nothing new.

## Done on fix-plugins19

- Runtime soak: `task plugins:soak` (`plugin-load soak`, docs/server/PLUGINS-SOAK.md): the clean
  loaders + 3 auto and 2 scripted bots (`data/plugins/soak.txt`, `rsf-client bot --id-base`) for
  240 s on bigmap, failures grouped by cause. Errors (slow excluded), same 39 plugins:
  before (fix-plugins18 server + host) 112 in 51 groups → after 25 in 5 groups (§ Soak).
- IOnUserApprove at ConnectionAuth.OnNewConnection (`plugins::user_approve`, `Players.Approve`,
  `Standin/Impl/ConnectionAuth.cs` Reject): Oxide groups/covalence/CanUserLogin now run on join.
- SpawnHandler mirror (`RsfHost/SpawnSync.cs` ↔ `populate/plugin.rs`): populations, distributions,
  target counts; field edits, FillPopulations, EnforceLimits (`/// port: SpawnHandler.EnforceLimits`)
  go to the server. For EntityReducer-style plugins.
- OnItemUse at upkeep payment (`privilege::pay::take_and_use`, whole taken item).
- ConstructableEntity.UpdateState (`combat::repair_construct::state`): a stage change restamps
  `timePlaced`. PlayerDetectionTrigger still not modelled: truth lacks its volume
  (`player_check_trigger`), needs a truth re-extraction.
- Routed plugin calls: `BaseNetworkable.Kill` (proxy destroyed at once, server kill after the call),
  `set_limitNetworking` (`entity::held::set_limit_networking`; `should_network_to` now lets a
  limited player see itself, BaseEntity.ShouldNetworkTo's first check), `BasePlayer.CanBuild` (Query).
- Mirrors/impls: `World.Serialization` prefabs from the server map, `BaseEntity.Query.Server`
  player grid, `BasePlayer.WaterFactor`, in-memory UserPersistance, `HeldEntity.GetOwnerItem`,
  `FindObjectsByType`/`FindAnyObjectByType` overloads, `SendNetworkUpdateImmediate` (no-op),
  `SetServerFall` (flag), player collider toggles, `ItemModEntity.OnParentChanged` (no-op),
  `Application.isEditor/isBatchMode`, `Transform.Set/GetLocalPositionAndRotation`, proxy
  `IsDestroyed` after a server kill.
- Split for size: `crates/rsf-plugins/src/host_api.rs` (HostApi table), `RsfHost/HostApi.cs`,
  `tests/plugins/proxies.rs` (write-back moved there + kill, mirrors, IOnUserApprove refusal).

## Soak (`out/plugins19/soak-before` vs `soak-6`) and top-500

Top 500 (`out/plugins19/load500`): 386/498 load, ok 357, compile 100, degraded 29, failed 12, no
status changes vs fix-plugins18. EntityReducer still "failed" there (the load-check world has no
Spawner); on the real server it runs (`out/plugins19/soak-er`, 0 errors).

Remaining ours (21 of 25): AdminUtilities OnPlayerDisconnected NRE in `AdminUtilitiesItem..ctor` (likely
`BaseProjectile.primaryMagazine` null: magazines are not in `ItemInfo`); GatherManager
OnCollectiblePickup NRE (`CollectibleEntity.itemList` not mirrored, intermittent). Plugin-side:
StackSizeController Unload (its vanilla-defaults download is refused), PlayerDLCAPI/ImageLibrary
warnings. 32 `slow` entries are first-call JIT (OnPlayerConnected/OnUserGroupAdded).

## Not done / next

- Mirror magazine contents (ItemInfo ammo) and collectible `itemList`.
- EntityReducer's convar path (`ConsoleSystem.Index.Server.Find(convar)?.Set`) is a stand-in no-op.
- Routes for BaseCombatEntity.Die, BasePlayer.OnDisconnected, ShouldDropActiveItem (2 mods each).
- PlayerEyes view angles and the craft queue are not mirrored; TrainCar ActualDeath re-invoke.
- Older notes: `git show 48dbdb6d:research/plugins-handover.md` (fix-plugins18), `056e6b8f`, `a154f436`.

## Tools

- Soak: `RSF_PLUGIN_DEPS=out/modscan/src/oxide-top500 target/debug/plugin-load soak --host
  out/plugins19/host --plugins out/modscan/src/oxide --load out/plugins18/load500b/load.json
  --out out/plugins19/soak-N` (~8 min; baseline server: `--server <other worktree>/target/sim/rsf-server`,
  which needs `libsteam_api.so` next to it).
- One plugin: `RSF_PLUGIN_DEPS=out/modscan/src/oxide-top500 RSF_PLUGIN_LOAD_KEEP=1
  target/debug/plugin-load --one <file.cs> --host <dir>` (Oxide's log: `/tmp/rsf-plugin-load-<pid>/logs`).
- Top 500: `RSF_PLUGIN_DEPS=out/modscan/src/oxide-top500 target/debug/plugin-load --host
  out/plugins19/host --plugins out/modscan/src/oxide-top500 --out out/plugins19/load500` (~25 min).
- Branch host rebuild: `task plugins:build STANDIN=out/plugins19/standin PLUGINHOST=out/plugins19/host`;
  never rebuild a host a running load check or soak uses.
- A hook's vanilla point: Rust.opj (`out/oxide-src/Oxide.Rust/resources/Rust.opj`) and
  `task rsre -- show 26139947 "Type::Method" --il`.
