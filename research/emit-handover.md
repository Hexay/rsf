# fix-emit handover (committed emit pipeline)

## State
- Branch fix-emit, worktree /srv/agents/work/rf-emit. Design: research/emit/DESIGN.md § Committed.
- Generated: crates/rsf-server/src/emit/generated/ (traits, emitted, defaults, field_bind, proto_bind, table),
  `task emit:gen` (tools/emit-gen.sh; was emit-vectors.sh). Set = data/vectors/server fns + `/// port:` tags
  under src/emit/live/. Deterministic: two regens byte-identical. 540 fns, 519 without todo!.
- `pub mod emit` now always compiled; rsf-emit a plain dep; `--features emit` only gates harness.rs + table.
- Live wrappers: src/emit/live/deep_sea.rs (`is_inside_portal`, `init_bounds`), each `/// port:` + `#[hit]`.
- EcsCx.world is `Wa` (Mut | Ref); `EcsCx::shared(&World)`; DerefMut on Ref = `unbound` panic.
  bind/*.rs: every bare `self.world` arg is now `&self.world` / `&mut self.world` (same refs as before).

## Batch 1
- DeepSeaManager.IsInsidePortal(Vector3,PortalModeEnum): emitted; called by metabolism/weather.rs `rain`
  (entrance || exit → raw `state.rain`) and `snow` (arctic != 0 && entrance → 0). Before: no portal checks.
- DeepSeaPortal.InitBounds: emitted; called at deep_sea_portals.rs `spawn` (ServerInit), activate/deactivate
  (OnFlagsChanged), `adopt` (Load). `PortalEntrance(Vec3)` → `PortalStatics { entrance_at, entrance_bounds,
  exit_at, exit_bounds }`, same insert points (first insert: an entrance opening; exit after it).
- Binding: bind/deep_sea.rs (statics, DeepSeaPortal.PortalMode from `Portal`, OBB as `H::Obb` → rsf_physics
  `Obb::contains`); bind/entity.rs `BaseEntity.WorldSpaceBounds` → `entity::bounds::world_bounds`.
- Vectors: none capture either fn (no probe). Unit: tests/server/unit/emit_deep_sea.rs (default OBB = origin
  only; mode picks bounds). deepsea vector suites (RSF_VECTORS=DeepSea) pass; metabolism_weather passes.

## A/B
- Full byte A/B (Cargo.toml → ALL): 3fb0d505c vs ce1dbba80, 0 DIFF of 263 (out/ab-runs/20261208-172123-2566274).
  No control (main: only on unexplained movers).

## Harness (cargo test --features emit --test emit_vectors)
- 85 suites; both pass 736 (+160 via registry), hand-only 1647, emit-only 0, EMIT-FAIL 1:
  BaseEntity.NetworkPositionTick gf31-position-tick#119 ticksSinceStopped vanilla 3 ours 2 (binding gap in
  bind/entity.rs ticksSinceStopped, not this branch: the Wa edits are reference-identical).

## Blocked / next
- fix-queue's callees (PlayerInventory.WearItemCheck/CanWearItem, GetBackpackWithInventory): need an item
  binding over the live item model (no Item/ItemContainer handles yet), truth for ItemModWearable occupation
  (targetWearable over/under; not in out/truth items.json; npcOnly/preventsMounting are), and the wear
  accept site (item/container.rs:150) is pure data with no world. WearItemCheck emits clean (0 todo!).
- port:queue --ready's other steps are engine glue (GameObjectEx, GameManifest, FindBone): no emit value.
- DeepSeaPortal.DestroyShared's static clears: hand port `deep_sea_portals::destroy_shared` via `on_kill`
  (entity/kill.rs), gated on `Portal` so non-portals record no hit.
