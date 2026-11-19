# Per-function check harness for rsf-server ports (design, 2026-11-19)

Goal: check an rsf-server port of `Type.Method` against one recorded vanilla call in seconds,
offline, the way rsf-io/deploy/farm/vehicle/npc are checked today (`check::Port`, `task vectors`).
Today all 3,348 rsf-server tags are probe-only or unchecked (research/iteration-speed-2026-11-19/throughput.md §4).
Design rule: the vector format, `check::run_dir`, the tap's vector probes, the `.sav` load/save path
and statediff's leaf/ulps differ already exist. The harness joins them. It is not a new framework.

Core idea: **entity state travels as the entity's own disk `Save()` proto**, not as hand-mapped
fields. Vanilla `Save(forDisk)` → bytes (WatchTap already does this per frame). Ours loads bytes
→ components through `entity::saved` + `ServerInit` (verified 994/997 byte-identical,
PERSISTENCE.md § Verification). Ours saves back through `entity::save::save`. Then post vs post is a
statediff leaf diff. Only state that `Save()` lacks needs a per-field mapping, and the watch registry
(`watch::Field`/`watch::Static`) already names it in vanilla terms.

## 1. Capture (vanilla side)

One vector = one vanilla call: `fn, ent, args, pre, post, ret, calls` (rsf-vectors `format.rs`, unchanged
shape). Additions:

- **`save = true` vector-probe key** (tools/tap `ProbeState.cs`). Each pre/post node that is a
  `BaseEntity` gets `"save": "<base64 ProtoBuf.Entity>"` from `Save(SaveInfo{forDisk})` + `PostSave`.
  The serializer is factored out of `WatchTap.cs` and keeps the `WatchTap.Saving` guard (RandTap drops
  the save's own draws). While saving, probe recording is suspended, so `Save` adds no probe records.
  An entity killed by the call: post node `{"destroyed":true}`. `state` paths stay for non-saved runtime
  fields (timers, `target`, `lastAttackedTime`, …).
- **Other entities**: the existing `graph` BFS (from `this` and entity args, ≤64 nodes). Each node now
  carries its save, so a player, parent, child or target is rebuilt the same way as `this`.
- **Statics/convars, clock, RNG, invokes**: the existing `statics`, `clock`, `rng`, `invokes` keys.
- **Args**: entity params are already net ids. New encodings in `ProbeValue.cs`:
  `BaseEntity.RPCMessage` → `{player: netid, read: base64 of the unread stream}`, and `HitInfo` →
  its scalar fields + initiator/hitEntity ids (phase 2).
- **Probe generation, not hand-writing**: `rsre packet` gives each method's Reads/Writes/Rng/Convars.
  Change `tools/rsre/Packet/MethodFacts.cs:63` to keep `ldsfld` reads apart as `Statics`. A new
  `replay probes-gen --vectors <system>` writes `data/vector-probes/server/<system>.toml`:
  `save=true`, `state` = non-saved instance fields read, `graph` = entity-typed fields read,
  `statics` = Statics ∪ Convars over the packet closure (ported callees run for real on ours, so their
  reads count), `rng` when any closure draw, `invokes` when Invoke/CancelInvoke is called.
- **Where calls come from** (both already exist):
  (a) directed scenarios on deterministic vanilla: `SYSTEM=x tools/locked.sh vanilla tools/vectors-run.sh`
      (`data/scenarios/*.txt`, `rsf.spawn/call/set`) → `replay vectors` → `data/vectors/server/<system>/`;
  (b) live: on a running repro/botfarm vanilla, RCON `rsf.probes <toml>` (`ProbeArm.cs`) with
      `when = {ent=[…]}` re-arms in place. `replay vectors` slices the new probe.jsonl. This turns a
      failing replay's `probe <fn>` triage line into vectors for that fn in minutes.
- **Oracle** (`OracleRunner`, `RSF_TRUTH_ONLY=oracle`) stays the path for pure fns and input fuzzing
  (≈10% of the sample, §4). Its open limits (no per-row spawn, `this` = first FindObjectOfType) are
  avoided rather than fixed: entity methods go through vectors. Oracle rows are read on the Rust side
  as vectors with no nodes, so they use the same generated invoker (no per-fn closure in tests/oracle.rs).

## 2. Rust side: World from pre, invoke, compare

New module `crates/rsf-server/src/vector/` plus integration test `crates/rsf-server/tests/vectors.rs`
(rsf-vectors is already a dev-dep).

1. **Bench (once per test process).** `Sim::new` on the det run's map (1000/12345), truth
   `out/truth/26139947`, no spawn populations, empty physics (`Content.physics = None`), lockstep on.
   Missing out/ data → every vector skips with "no truth", as the other data tests do.
2. **Scope (per vector).** Refactor `entity::saved::load` (saved.rs:78) into the global reset
   (NetIds, MapEntityBase) and a per-record half `persist::load::spawn_records(world, &[ProtoEntity])`:
   register uid, `spawn`, `on_spawned`, `lifecycle::server_init`, `post_load`. Feed it pre's protos in
   BFS order. Then:
   - non-saved `state` paths: `watch::Field` gains `set: Option<fn(&mut World, Entity, &V)>`. A pre
     path the fn reads (packet) that has neither a save leaf nor a setter → **Skip("pre field X not
     settable")**. That reason tells the porter exactly which setter to add.
   - statics: `watch::Static.set`; convars by name through the existing convar table.
   - clock: `SimTime` / `clocks::vanilla::time` from `pre.clk`; RNG: `rand::shared::Shared` at
     `pre.rng` (new `Shared::at_state([u32;4])`); invokes: an `Invoke` ↔ vanilla-name table
     (`entity::invoke`), compared only for kinds it maps.
   - Teardown: despawn every entity spawned or created, restore registered statics, clear Outbox/NetIds
     deltas. `--shuffle` runs vectors in random order twice; a different result = leakage = harness bug.
3. **Invoke.** The `#[hit]`/`#[port]` proc macro (crates/rsf-port) already parses every port
   signature and camelCases param names for probes. It also emits
   `inventory::submit!{ vector::Invoker { tag, call } }`. `call` decodes args from `v.args` through a new
   `FromProbe` trait (inverse of `ProbeArg`: numbers, bool, str, Vec3/PVec3/V3, Quat, Options; `Entity` via
   `NetIndex`). `this` = the `this = …` expression `#[port]` already takes, else the first `Entity`
   param. `&Prefabs`/`&ItemDefinitions` come from world resources; `&mut T: Component` comes from `this`;
   `&Rpc` is built from the RPC arg encoding. Anything else → no invoker → Skip("signature"), or a
   hand-written `#[hit(vector = path::fn)]`. Probe records of callees go into `check::Trace`
   (`probe::scope` already gives the thread-local).
4. **Observe and compare.** `Observed.nodes` = ours' disk save of every pre node (and of new entities),
   plus registered `state` fields; `statics`, `rng`, `ret`, `calls` as today. In `rsf_vectors::check`,
   nodes with `save` are compared as proto leaves. Move `tools/replay/src/statediff/tree.rs` + `diff::ulps`
   (dependency-free) into `rsf_vectors::proto`; replay re-exports them. The rules are unchanged: a leaf
   vanilla changed must equal; a leaf vanilla kept must still equal pre. Failure text gains ulps:
   `BoxStorage#3572 baseCombat.health: vanilla 0x42c80000 ours 0x42c7ffff (1 ulps)`.
   `Port::ignored` takes proto paths (client-only leaves).
5. **Triage on FAIL**: write vanilla's and ours' post protos as `watch.jsonl` records under
   `out/vectors/server/<fn>/{vanilla,ours}/`, so `replay statediff --watch` / `replay watch --all`
   show the whole diff with ulps. No new viewer.

## 3. Declaring and running checks

- Nothing to add next to `/// port:` in the common case: every `#[hit]`/`#[port]` fn whose signature
  converts gets an invoker. A port opts out or specialises with
  `#[crate::probe::hit(vector = skip("reason") | path::invoker)]` or `#[port(this = e)]`.
  `porttags lint` lists port fns without an invoker and the reason.
- Per-fn knobs live in the vector-probe toml, not in code: `known = "reason"` (report, don't fail, as
  oracle tomls), `ignore = ["proto.path"]`, `unordered_calls = true`.
- `task vectors` gains `cargo test -q -j 4 --profile sim -p rsf-server --test vectors`. Filter with
  `-- Door.` / `RSF_VECTORS=BaseCombatEntity.DoRepair`. Run cost = Bench boot (truth load) + ms per
  vector; the build of the test binary dominates, as for every rsf-server test.
- fixgate: already runs `cargo test -p rsf-server` (tests/ included), so vector FAILs fail the gate
  with no change. `porttags select` can use per-fn vector status (decision 1).
- Ledger: `rsre ledger` / `tp-verify.py` count "vector" for rsf-server once `data/vectors/server/**/<T.M>.jsonl`
  exists and an invoker is registered.

## 4. Coverage estimate

Signatures (all 3,335 parsed rsf-server port fns): 1,578 (47%) have only World/Entity/scalar/str
params. Vec/Option/resource params add ~8%, so **~55% get an invoker with no code**. `&Rpc` 194 (6%) via the
RPC encoding; `&self`/`&mut self` 376 (11%) via component-from-`this` or a hand invoker; Save/Load
(`&mut ProtoEntity`, `SaveInfo`) ~90 (3%) compare their proto output; `HitInfo` 63 (2%); `&mut
PatrolHeli/Brain/Bradley` ~130 (4%) hand invokers.

State read (IL of 40 random resolved rsf-server tags, seed 1119, own body; callees are ported and run):

| what the method reads | n | share | covered |
|---|---|---|---|
| nothing stateful / item defs (SeedEx.Seed, AutoTurret.GetAngle, ItemDefinition.GetWorldModel, PatrolHelicopterAI.MakeZone) | 4 | 10% | yes (oracle or vector) |
| statics/convars only (ServerUsers.Set, BradleySpawner.DoRespawn, NetworkVisibilityGrid Layer.SetupGroup, DensitySpawnPopulation.ReturnPrefab) | 4 | 10% | yes, if statics have setters |
| `this` only, incl. own items, clock, RNG, invokes (AutoTurret.IdleTick, ExcavatorArm.BeginMining/StopMining, BaseProjectile.SetAmmoCount, BaseEntity.Save, …) | 11 | 28% | yes |
| `this` + other entities: params, RPC player, parent, target (CodeLock.TryUnlock, AutoTurret.IsEntityHostile, EngineSwitch.StopEngine, …) | 11 | 28% | yes (graph nodes) |
| complex arg (HealthThresholdToggle.NoteDamage: HitInfo) | 1 | 2.5% | phase 2 |
| physics queries (Construction.UpdatePlacement, BradleyAPC.FireGunTest, BasePlayer.EndSleeping, PuzzleReset.DoReset) | 4 | 10% | only with colliders loaded |
| nav (NPCPlayerNavigator facing, AStarPath.FindPath, RustNavDoorGates.OnTileBuilt) | 3 | 7.5% | no |
| map data / boot I/O (CargoShip.CalculateDesiredThrottle on paths, WorldSerialization.ReadWorldData) | 2 | 5% | no (paths: maybe) |

So **~78% of methods are coverable by state class without physics, ~88% with colliders.**
The practical ceiling is lower, because a vector needs vanilla to call the fn: 47% of ported methods
never ran in the census. The other hard limit is the invoker (~55% automatic, ~75% with the
RPC/component work). Combined estimate: ~1,000–1,400 rsf-server fns checkable once scenarios and the
census cover the calls.

It can't cover: multi-frame behaviour and cross-entity invoke ordering (still replay/world checks);
network output (ClientRPC/snapshots: only as probed callees); nav and brains (pinned); physics unless
colliders are loaded; fns no capture reaches.

## 5. Pilot (5 fns, 4 areas)

Re-capture with `save=true` (one `vectors-run.sh` each; scenarios exist):

| fn | port | why | data |
|---|---|---|---|
| BaseCombatEntity.DoRepair | combat/repair.rs:26 (rsf-server only) | 2 entities (box + player inventory), prefab fields, effects as callees | repair.txt, 30 vectors today |
| MiningQuarry.EngineSwitch | deployable/quarry/mod.rs:182 (server only) | children (engine switch, fuel storage), deposit state, invokes | quarry.txt, 16 today |
| CCTV_RC.SetLookingAtPoint | deployable/electric/cctv_aim.rs:44 (server only) | Vec3 arg, float maths → ulps reporting, statics | cctv.txt, 4 today |
| AutoTurret.IdleTick | autoturret/ | RNG state + clock, non-saved fields via setters | turrets.txt + turret-target.toml |
| CodeLock.TryUnlock | base/ (RPC) | RPCMessage encoding + player node; the 6% of RPC handlers | doors.txt (add a code-lock line) |

Effort: tap `save` + RPC encoding 1 d; rsre `Statics` + probes-gen 0.5–1 d; `rsf_vectors::proto`
move + save compare 0.5 d; `spawn_records` refactor, Bench/Scope, setters, RNG/clock 1.5 d; invoker
generation in rsf-port 1 d; pilot captures and fixes 1 d. **≈ 5.5–6 days**, a bit over throughput.md's
3–5 d estimate because of the invoker and setter work. Pilot exit: all 5 pass or fail with a real
port difference, run twice shuffled with the same result, `task vectors` < 15 s after build.

## 6. Decisions (user, 2026-11-19)

1. **Regress skip:** after the pilot, fixgate's selective gate skips regress for a diff touching only
   fns whose vectors pass (≥ K each); merges keep the full regress.
2. **Required:** vectors are required for a new rsf-server port when a scenario or the census shows
   vanilla calling it; the ledger flags called ports without vectors and the gate fails.
3. **Captures:** a batch capture per system (nightly or on request) commits vectors; agents may also do
   one short on-demand capture per day.
4. **Data:** commit `data/vectors/server` at CAP 24 / PER_SHAPE 2; revisit past ~200 MB.
