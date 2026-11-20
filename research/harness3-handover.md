# Port harness: non-entity `this` (harness3, 2026-11-20)

Branch `fix-harness3` (origin/master + origin/fix-harness merged). Design base: research/port-harness-design.md,
research/harness-handover.md.

## Design per case

- **Component `this`** (PatrolHelicopterAI, HelicopterTurret, AIHelicopterAnimation; NPC brain parts): vector
  probes record `ent` = `GetComponentInParent<BaseEntity>()` (vector probes only; plain probes keep `ent` as
  before, so replay pairing is unchanged). Every component node (this, or reached over a graph edge) carries
  `host` (net id) + `at` = member path from the host in `ProbeValue.Walk` syntax, found breadth-first over
  component-typed fields (`myAI`, `myAI.leftGun`, `myAI.anim`; `~Type` for the host's GameObject; `list.3`).
  The host joins the roots, so it is rebuilt from its save. Ours: a part node's field `k` is the host's
  `watch::Field` `<at>.<k>` (set before, read after, compared per (host, at): `Observed.parts`). Why a path,
  not a component index: it is the vanilla name ours' field registry already uses, and it is self-checking
  (Walk(host, at) == this).
- **Plain-class `this`** (BradleyAPC.TargetInfo): no host can be found from the object (pooled, held in a
  list); recorded **by value** (its fields are the `this` node, no `host`/`at`). Ours decodes it (`FromProbe
  for Target`). Fields the closure never reads get placeholders.
- **Path-node args** (IAIPathNode: BasePathNode/RuntimePathNode): `{"pos": [x,y,z]}`; AStarNode:
  `{g, h, pos, parent}`. Position is the stable id both sides resolve. Rust decoders not written yet.

## Done (code)

- tap: tools/tap/src/ProbeLocate.cs (new), ProbeState.cs (host roots, component nodes, `dt` = Time.deltaTime),
  ProbeTap.cs (`ent` host), ProbeValue.cs (path nodes). Builds (`dotnet build … -o out/harness3/tap-bin`).
- rsf-vectors: `Node.host/at`, `Node::part`, `Snap::part`, `Snap.dt`; extract diffs parts by locator;
  check compares `Observed.parts`; tests/parts.rs.
- rsf-port invoker: `&T`/`&mut T` params decode owned via `FromProbe`, `&mut` put back via
  `vector::ToWorld` (autoref `PutArg`/`PutSkip`); unsized `Path`/`OsStr`/`CStr` skipped; 3 take fns with a
  `dyn FnMut` alias got `vector = skip`.
- rsf-server: vector/part.rs (`ToWorld`, `Leaf`, `part_fields!`, `part_consts!`), `Cx::{this_node,this_at,host}`,
  missing arg falls back to a component/by-value `this` field (`left`); scope sets part fields, `SimTime.delta`
  from `dt`; events/heli/vector.rs (PatrolHeli/Gun parts, ~60 fields, UpdateAnimation hand invoker);
  events/bradley/vector.rs (Target by value, IsVisible invoker, sightUpdateRate static).
- probes-gen: `part_types` (component this + held component types → state/graph), write-only fields of
  parts/entities → state; test `component_this_fields_are_node_state`.
- data/vector-probes/server/heli.toml (12 fns), bradley-targets.toml (generated).

## Not done

- No captures yet: no vectors, so no pass/fail table. Skips converted: 0 measured. Master has no
  `Vector-Skip` trailers (fix-harness unmerged); events1's ~18 pending skips (uncommitted in rf-ev36m:
  AIHelicopterAnimation.* ×6, HelicopterTurret.HasTarget, PatrolHelicopterAI ×5, TargetInfo.IsValid,
  AStarNode/AStarPath/AStarNodeList ×5) are all recordable with this mechanism; AStar* also need Rust
  decoders for `{pos}`/AStarNode args.
- Expected divergences: UpdateAnimation tag also does UpdateLastPosition (events1 splits it); TurretThink
  visibility/fire traces need colliders (bench has no physics).

## Next steps (exact)

1. Regenerate tomls after the probes-gen entity-edge fix (UpdateSpotlight must list `spotlightTarget`):
   `target/sim/replay probes-gen --vectors heli --fns <the 12 in heli.toml>`.
2. Capture (clone `/srv/agents/work/rust-builds/26139947-harness3` exists, port 29560):
   `SYSTEM=patrolheli-guns FRAMES=2700 OUT=out/harness3/heli PROBES=data/vector-probes/server/heli.toml
   SERVER_DIR=/srv/agents/work/rust-builds/26139947-harness3 PORT=29560 TAP_BIN=out/harness3/tap-bin
   VEC_OUT=data/vectors/server/heli tools/locked.sh vanilla sh tools/vectors-run.sh`; same with
   `SYSTEM=bradley-guns FRAMES=1600 PROBES=…/bradley-targets.toml VEC_OUT=data/vectors/server/bradley-targets`.
3. `RSF_VECTORS=Heli cargo test --profile sim -p rsf-server --test vectors`; add missing `part_fields`/consts
   per "pre X: not settable"; real divergences → known.txt.
4. Rust decoders for path-node args (resolve `pos` in the Bradley `RuntimePath`), then events1's AStar fns.
5. Docs: PROBES.md § Vectors (component nodes, `dt`, path-node encoding).

## Files read

tools/tap/src/{ProbeState,ProbeTap,ProbeValue,ProbeTargets}.cs; crates/rsf-server/src/vector/*;
crates/rsf-port/src/{lib,invoker}.rs; crates/rsf-vectors/src/{format,check,extract}.rs;
tools/replay/src/probes_{gen,vectors}.rs; events/heli/{mod,guns,anim,frame}.rs; events/bradley/{mod,targets}.rs.
