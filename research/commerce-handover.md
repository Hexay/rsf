# Commerce handover (signs, vending, farming breadth pass)

Worktree /srv/agents/work/rf-port-commerce (`out` symlinked), branch `fix-port-commerce` from origin/master.
Rules: docs/net/FIX-AGENT-BRIEF.md § Breadth pass. Not wired into rsf-server (that, vectors and replay are the exact pass).

## Start here

- `task port:queue -- signs|vending|farming --top 200` from the worktree; owned rows = owner column equal to the system.
- Pass 1 emptied all three systems' owned rows. What is left is owner `-` (BaseEntity, triggers, PlayerLoot,
  GameManifest, RoomOcclusion…), `electricity` (IOEntity.*, ContainerIOEntity.*) and `ovens` (BaseOven.DoServerDestroy):
  not this line's. A new owned row appears only when a port elsewhere reaches a new commerce callee.

## Ported (pass 1)

- signs (rsf-deploy): `signs/destroy.rs` Signage/PhotoFrame.get_parentEasel, RemoveFromEasel, Signage/CarvablePumpkin/
  PhotoFrame.DoServerDestroy, ShutterFrame/FlagTogglePhotoFrame.ServerInit; `file_storage.rs` FileStorage.RemoveAllByEntity
  (`FileStorage` = db + cache keys); `signs/boombox.rs` BoomBox.Load; `signs/fish_mount.rs` FishMount.Save.
- vending (rsf-deploy `vending/entity.rs`): BaseEntity.Query.EntityTree.Move/MoveBrain, NpcFireManager.Move,
  BaseEntity.HandleCache, SV_SyncVarNetStart (header bytes), OnInvalidPosition, PlayerInventory.CanWearItem (both overloads).
- farming (rsf-farm): `climate.rs` Climate.FindBlendParameters(Vector3,…), TerrainBiome.TypeToIndex; `hooks.rs`
  BaseEntity.SqrDistance(Vector3), DeepSeaManager.HasPaidFoodToll, PlanterBox.DoServerDestroy/OnParentChanging.

## Env methods added (new sub-traits, one per file; no shared env.rs/model.rs edits)

- `signs::SignEnv: Env`: find_easel, is_alive (Unity null), remove_painting, base_do_server_destroy, base_server_init,
  has_net, file_storage, is_loading_save, spawn_io_ent (rsf-server deployable/signs/frame_io.rs has SpawnIOEnt).
- `vending::entity::EntityEnv: Env`: position, grid_move(Grid), is_player, has_brain, move_player (rsf-server
  entity/player_grid.rs), is_on_fire, should_invalidate_cache, invalidate_network_cache, describe, log, kill, wear_item_check.
- `file_storage::FileDb`: delete_by_entity.
- rsf-farm `climate::ClimateEnv`: inside_deep_sea, has_biome_map, biome_max_type, biome.
- rsf-farm `hooks::HookEnv`: closest_point (rsf-server entity/bounds.rs), base_do_server_destroy,
  base_on_parent_changing, splashable_deregister, splashable_on_parent_changed.
- `Sign.cached_easel` field (`_cachedParentEasel`).

## Exact pass

fix-exact-small (2026-11-21; details and the cover hook: research/deploy-handover.md § Exact pass).
- Done: rsf-farm `trace::mark` / rsf-deploy `env::mark` on the wired untraced ports (genes, quality, growth,
  vending stock/pending, sign saves per class).
- Blockers:
  - farming (9): climate.rs / hooks.rs ports unwired (FindBlendParameters, SqrDistance, HasPaidFoodToll,
    PlanterBox.DoServerDestroy/OnParentChanging); `ApplyDeathRate`/`TellPlanter` marked but no entry kills a
    plant; `PlanterBox.Save/ServerInit` (rsf-server) unhit: no entry has a planter: needs server vectors
    (vector-probes/server/farming.toml is generated: `replay probes-gen --vectors farming`).
  - vending (11): EntityTree.Move/MoveBrain, NpcFireManager.Move, HandleCache, OnInvalidPosition, CanWearItem,
    SV_SyncVarNetStart are core BaseEntity ports with live inline equivalents (grid, net cache): core line's wiring;
    `ShouldUpdateNetworkGroup/Position`, `OnPositionalNetworkUpdate`, `SV_SyncVarSend` rsf-server breadth fns uncalled.
  - signs (15): easel/destroy/ServerInit ports (signs/destroy.rs, file_storage.rs) unwired and untraced;
    FishMount.Save / BoomBox.Load unwired; FlagTogglePhotoFrame Save/SpawnIOEnt: no entry has one.

## TODO(exact) (1)

- vending/entity.rs `on_invalid_position`: Vector3.ToString() F2 midpoint rounding (.NET) vs Rust `{:.2}` ties-to-even.

## Gotchas

- New ports take `&mut dyn SubEnv` (trait upcasting to `&mut dyn Env` for `traced`); a generic `E: ?Sized` can't upcast.
- Farm's `trace::traced` takes `&mut dyn model::Env`, so the farm hooks/climate ports are untraced.
- FindBlendParameters returns `None` where vanilla throws (type2index miss; DeepSea index 5 past the 5-entry lookup).
