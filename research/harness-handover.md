# Port harness handover (harness1, 2026-11-19)

Design: research/port-harness-design.md (§6 = user decisions, settled). Branch `fix-harness`.

## Done (in the working tree; see git log for what is committed)

Step 1 (Rust), written, first compile pending at hand-over time:
- `rsf_vectors::proto` = old `tools/replay/src/statediff/tree.rs` (git mv) + `ulps`; replay's
  `statediff/tree.rs` re-exports it, `diff::ulps` re-exported. rsf-vectors gained base64/blake3.
- `rsf_vectors::format::Node` gains `save` (base64 ProtoBuf.Entity) and `destroyed`; extract keeps
  changed saves / kills in post and marks them in the shape key.
- `rsf_vectors::save::compare`: ours' post save vs vanilla's (post, else pre) leaf by leaf, first
  differing path with ulps. `check::compare` calls it per node with a save (`Port::schema`), and
  checks kills (`Observed.destroyed`). `Observed.saves`. Run code moved to `rsf_vectors::run`
  (`load_dir` recursive, `run_all`, `Report.outcomes` for shuffle comparison); `check::run_dir`
  re-exported, other crates unchanged.
- `persist::load::spawn_records(world, &[ProtoEntity])` (+ `entity::saved::spawn_record`, split
  out of `saved::load`): register uids, spawn, ServerInit under LoadingSave, post_load.
- `watch::Field`/`watch::Static` gain `set: Option<…>` (the 2 old registrations: `set: None`).
- `crates/rsf-server/src/vector/`: `mod.rs` (Invoker registry, Bench = map 1000/12345 + truth,
  no physics/spawns, no lockstep; `ServerPort: Port`), `arg.rs` (Cx, FromProbe/FromValue,
  `Dec` autoref fallback → Skip "signature: x", `ret_json`), `scope.rs` (build pre: saved nodes
  via spawn_records, save-less nodes from prefabID+pose; setters; statics + `ConVar.X.y` via
  `conn::convars::get_or_set` with undo; clock; `Shared::at_state` for rng; call; observe;
  restore: new entities despawned, NetIds/SimTime/skew/Shared/Outbox restored), `fields.rs`
  (generic `_health`, `flags`; SPAWN_KEYS). CCTV fields registered in
  `deployable/electric/cctv_aim.rs`; its `/// port: CCTV_RC.SetLookingAtPoint` tag moved to
  `set_looking_at_point(world, e, point)` (vanilla-shaped, gets an auto invoker).
- `rsf-port`: `invoker.rs` — every `#[hit]`/`#[port]` fn whose params are World/&str/owned types
  registers `crate::vector::Invoker`; `#[hit(vector = skip("why") | path)]`, `#[port(vector = …)]`.
  Gotcha to expect at first compile: associated fns in `impl` blocks (~47 indented `#[hit]` fns
  without `self`) can't be named from the nested invoker → E0425; give those `vector = skip("assoc")`
  (or teach the macro to detect them).
- `quarry::engine_switch` param renamed `is_on` (vanilla's arg name).
- `crates/rsf-server/tests/vectors.rs`: `data/vectors/server/**` + the pilot flat files
  (PILOT list); `RSF_VECTORS=<substr>`, `RSF_VECTORS_SHUFFLE=<seed>` (two shuffled runs must agree).
  Taskfile `vectors` runs it first under `tools/locked.sh build`.

Step 2 (capture), partly:
- tap: `save = true` probe key (ProbeConfig, VectorSpec, `like` copies it); ProbeState.Node writes
  `"save"` per BaseNetworkable node, `"destroyed":true` when killed; serializer factored to
  `WatchTap.SaveBase64` (Saving guard kept); ProbeTap.Prefix records nothing while `WatchTap.Saving`.
  Not built yet (`task tap` builds the mod).
- rsre: `Facts.Statics` / `PacketMethod.Statics` (ldsfld kept apart from `Reads`). Not built yet.

## Open

1. Compile step 1: `env -C /srv/agents/work/rf-harness tools/locked.sh build nice -n 10 cargo test
   -j 4 --profile sim -p rsf-server --test vectors --no-run` (background). Fix errors (likely: assoc
   fn invokers; `Some(closure)` → fn-pointer coercion in fields.rs — make named fns if it fails;
   `Prefabs::get(..).cloned()`; bevy `query::<Entity>` API).
2. Run: `RSF_VECTORS=CCTV ... cargo test ... --test vectors -- --nocapture`. Expect CCTV pass
   (pure aim maths, fields all registered), EngineSwitch/DoRepair to skip with "pre X.field not
   settable" (save-less vectors) — that's step 1's proof. Then the shuffle run.
3. Bench id collisions: vectors' net ids (3572…) may collide with bench map entities ("net id N
   is a bench entity"). If so, remap or boot the bench without map entities.
4. Callees: `v.calls` non-empty → Skip("callees not traced yet"); hook `check::Trace` into
   `probe::open` (thread-local, `probe/scope.rs`).
5. Step 2 rest: RPC arg encoding in ProbeValue.cs (`RPCMessage` → `{player, read: base64}`) and the
   `&Rpc` decoder; `replay probes-gen --vectors <system>` (state = non-saved instance Reads, graph =
   entity-typed Reads, statics = Statics ∪ Convars over the closure, rng/invokes flags) writing
   `data/vector-probes/server/<system>.toml`. Build tap + rsre (`DOTNET_ROLL_FORWARD=Major`).
6. Step 3 pilot captures: `SYSTEM=x tools/locked.sh vanilla tools/vectors-run.sh` for repair,
   quarry, cctv, turrets, doors (+ a code-lock line), `--cap 24 --per-shape 2`, into
   `data/vectors/server/<system>/`; drop the PILOT flat-file list in tests/vectors.rs after.
   AutoTurret.IdleTick has two ports (autoturret/aim.rs `&mut Brain`, clocks/turret.rs `&mut
   Turret`) → hand invokers; CodeLock.TryUnlock(world, player, l) should get an auto invoker.
7. Step 4 (decisions 1, 2) untouched.
8. Docs: PROBES.md § Vectors needs the server harness paragraph once it runs.

## Files read (map)

- crates/rsf-vectors/src/{check,format,extract,run,save,proto}.rs
- crates/rsf-port/src/{lib,invoker}.rs
- crates/rsf-server/src/{entity/saved.rs, persist/load.rs, sim/mod.rs, runtime.rs (load_world),
  watch/mod.rs, probe/{arg,value,hit}.rs, rand/shared.rs, lifecycle.rs, conn/convars.rs,
  deployable/electric/cctv_aim.rs, entity/spawn.rs (create_prefab_as)}
- tools/tap/src/{ProbeState,ProbeConfig,ProbeTap,WatchTap}.cs; tools/rsre/Packet/*.cs
