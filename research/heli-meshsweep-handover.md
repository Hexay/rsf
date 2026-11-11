# Heli dump 37: mesh sphere sweeps vs PhysX (handover, 2026-11-11)

Branch `fix-events4` (off origin/fix-events3; merge master once fix-events3 lands). Worktree
`/srv/agents/work/rf-heli2`. Not gated yet (`FULL=1 tools/fixgate.sh` still to run: every mesh
sphere cast changed, expect siege/mortar regress movement).

## State

- Heli world check: 1811/2660, first divergence still dump 37, but h2 `pushVec.y` is now
  3 ulps off (`0x408a00a2` vs `0x408a009f`; was `0x408ad895`).
- Heli casts f1500–1700 vs PhysX: 804 casts, 59 hits, hit/miss 0, distance 12 (ulp-level),
  point/normal 16. Remaining diffs are on World rock `Static(5447)` (near −50, 44, −36).
- Random sweeps (`mesh-sweep-check`, 200 parts × 200): scaled World meshes hit/miss 0,
  distance 1306/26673; unit-scale (`UNIT=1`) hit/miss 0, distance 1232/28201. Diffs are a few
  ulps up to ~1 cm, at shared edges/vertices where triangles nearly tie.

## Fixed (commits 4de5ac7a, d4573b6e)

1. Mesh sweeps lacked the scene layer's per-shape clip/offset (`GeomQueryAny::geomHit`): now
   `math::px_query::scene_clip`, shared with the terrain; `mesh::sweep_sphere_scene` (bounds =
   `Gu::computeBounds` of the cooked local AABB). Was ~75 % of hits off.
2. `TriMesh::local_bounds` = vertices of non-degenerate triangles (mesh cleaning).
3. Negative-determinant scale flips winding (`sweep_scaled`).
4. Scaled gather ray was cut to `max/scale²` for scale > 1 (1119 hit/miss on the rock at
   (−116, 25.3, 52), scale 1.365).

## Open: the residual ~4 %

Hypothesis (unconfirmed): BV4 traversal. `BV4_SphereSweepSingle` → `processStreamRayOrdered`
visits nodes sorted by direction and shrinks the ray on every kept hit (`setupRayData` in
`triSphereSweep`, GuBV4_SphereSweep.cpp); the scaled path's `boxSweepVsMeshCBOld` shrinks via
`shrunkMaxT * distCoef`. `keepTriangle`'s ε window (1e-3 · max(1, d), prefer more opposing
normal) makes the winner order- and culling-dependent. Ours visits all candidates in index order.

Next discriminator: the one-triangle PhysX comparison. For a diff case, cook each candidate
triangle as its own PhysX actor and compare with ours' one-triangle `sweep_sphere_scene`. If
every triangle agrees bit for bit, the gap is traversal order: port BV4's ordered traversal (needs
the cooked BV4 tree: bake it with rsf-physx, or port `BV4TriangleMeshBuilder`). If not, the
per-triangle math (`sweepSphereVSTri`, `computeSphereTriImpactData`) differs. The existing
`per_triangle` in the tool uses ours only; it needs `StaticActor::with_mesh` made `pub` to cook
one triangle.

## Commands (from the worktree)

- Build: `cd crates/rsf-physx && ../../tools/locked.sh build cargo build -q -j 4 --release --bin mesh-sweep-check`
- Random: `crates/rsf-physx/target/release/mesh-sweep-check --parts 200 --n 200` (`UNIT=1`
  unit-scale meshes, `RAW=1` no scene clip, `MISS=1` print only hit/miss diffs).
- Heli casts: run the world check with
  `RUST_LOG="rsf_server::events::heli::flight=debug,rsf_server::events=warn" RSF_HELI_WORLD=out/heli/cap3/server.log tools/locked.sh build cargo test -q -j 4 -p rsf-server --profile sim patrolheli_matches_vanilla -- --ignored --nocapture > out/heli/ours-casts2.log`
  (background, ~2 min), then
  `mesh-sweep-check --casts out/heli/ours-casts2.log --from 1500 --to 1700`.
- The heli cast trace is `events/heli/flight.rs::sphere_cast` (`cast f<frame> …`).

After the sweep is exact: guns + targeting, strafe/rockets, flee/zones per
research/heli-weapons-scope.md.
