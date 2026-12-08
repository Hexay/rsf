# Commerce handover (signs, vending, farming breadth pass)

> Archived 2026-12-08: line finished; kept for its exact-pass blockers.

Worktree /srv/agents/work/rf-port-commerce (`out` symlinked), branch `fix-port-commerce` from origin/master.
Rules: docs/net/FIX-AGENT-BRIEF.md § Breadth pass. Not wired into rsf-server (that, vectors and replay are the exact pass).

## Start here

- `task port:queue -- signs|vending|farming --top 200` from the worktree; owned rows = owner column equal to the system.
- Pass 1 emptied all three systems' owned rows. What is left is owner `-` (BaseEntity, triggers, PlayerLoot,
  GameManifest, RoomOcclusion…), `electricity` (IOEntity.*, ContainerIOEntity.*) and `ovens` (BaseOven.DoServerDestroy):
  not this line's. A new owned row appears only when a port elsewhere reaches a new commerce callee.

Pass 1's port list and env sub-traits (signs/destroy.rs, file_storage.rs, vending/entity.rs, rsf-farm climate.rs/hooks.rs;
one sub-trait per file): git history of this file.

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
