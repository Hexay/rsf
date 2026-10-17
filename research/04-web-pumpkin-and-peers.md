# 04 — Pumpkin and peer Rust-language game servers: architecture lessons

Researched 2026-10-17 via web. Scope: what from-scratch Rust game servers (mostly Minecraft) teach
a from-scratch server for Facepunch's *Rust*. Confidence notes are inline; "verify" means a
secondary source or stale docs.

---

## 1. Pumpkin (Pumpkin-MC/Pumpkin)

**Status snapshot (2026-10-17):** ~12.5k stars, ~930 forks, ~666 open issues, created 2024-07,
pushed today. Version string `0.2.0+26.3-26.51`, edition 2024, Rust 1.96+, GPL-3.0.
Pre-1.0, nightly builds only; no stable release.
- https://github.com/Pumpkin-MC/Pumpkin
- https://api.github.com/repos/Pumpkin-MC/Pumpkin

### 1.1 Crate layout (24 workspace members, `crates/` + `tools/`)
| Crate | Role |
|---|---|
| `pumpkin` | Binary; wires everything |
| `pumpkin-core` | Primary server implementation (game logic, entities, blocks, commands) |
| `pumpkin-protocol` | Packet (de)serialization, AES/CFB8 encryption, zlib compression |
| `pumpkin-world` | Chunks, worldgen, lighting, saves (Anvil + Linear formats), DashMap cache |
| `pumpkin-data` | **Generated** constants (blocks, items, biomes, entity types, registries) |
| `pumpkin-nbt`, `pumpkin-codecs` | Format codecs |
| `pumpkin-inventory`, `pumpkin-command`, `pumpkin-config`, `pumpkin-auth`, `pumpkin-scheduler`, `pumpkin-util` | Feature crates |
| `pumpkin-plugin-api`, `pumpkin-plugin-wit`, `pumpkin-plugin-utils`, `pumpkin-plugin-runtime` | Plugin SDK side (MIT/Apache) |
| `pumpkin-wasm-host`, `-common`, `-v0_1`, `-v0_2` | Plugin host, **one crate per WIT API version** |
| `pumpkin-macros`, `pumpkin-api-macros` | Proc macros |
| `pumpkin-gametest` | In-process gameplay tests |
| `tools/pumpkin-codegen`, `tools/pumpkin-fuzzer` | Vanilla-JSON -> Rust codegen; protocol fuzzing |

Key deps: tokio 1.53, rayon 1.12, crossbeam 0.8, bytes, wasmtime (git-pinned), axum, rustls,
tracing. Source: https://raw.githubusercontent.com/Pumpkin-MC/Pumpkin/master/Cargo.toml ,
https://api.github.com/repos/Pumpkin-MC/Pumpkin/contents/crates

### 1.2 Threading / async model
From the repo's own `AGENTS.md` (most authoritative source found):
- "Game logic (block, item, entity and AI behaviour) runs **synchronously inside the tick**.
  Networking, disk I/O, plugins and events are async on Tokio."
- Rayon for CPU-heavy work: chunk generation, lighting. Tokio<->Rayon bridged with
  `tokio::sync::mpsc`; rule: "all Rayon calls from the Tokio runtime must be non-blocking".
- "Don't block Tokio workers, because it stalls ticks for every player."
- Sync locks and DashMap guards must never be held across `.await`.
- Separate OS threads for the tick loop and the chunk scheduler; dedicated worldgen pool.
- Tuning knobs: `TOKIO_WORKER_THREADS`, `RAYON_NUM_THREADS` (recommend physical cores).
- https://raw.githubusercontent.com/Pumpkin-MC/Pumpkin/master/AGENTS.md
- https://mintlify.wiki/Pumpkin-MC/Pumpkin/development/architecture
- https://mintlify.wiki/Pumpkin-MC/Pumpkin/deployment/performance

**Lesson:** Pumpkin started "async everything" and converged on *sync tick + async edges*. The
history of `Arc<Mutex/RwLock>` per entity/world plus `.await` inside game logic is exactly what the
"never hold guards across await" rule is guarding against. Start with the sync-tick model.

### 1.3 Entity / gameplay model
Not ECS. OOP-ish registries mirroring vanilla's Java class hierarchy: block behaviours registered in
`block/registry.rs`, items in `item/items/mod.rs`, mobs via `entity/type.rs::from_type()`, AI goals
as sync methods (`add_goal`/`add_target_goal`). Code policy: "Mirror vanilla class hierarchy and
method organization rather than optimizing structure prematurely"; keep vanilla method names for
searchability. (AGENTS.md)

**Lesson for a Facepunch-Rust server:** parity work dominates. Pumpkin's process is "decompile the
real server jar (Vineflower), follow full call chains incl. overrides, check side effects and
ordering, translate magic numbers". A Rust (Unity/C#) port would do the same against
`Assembly-CSharp.dll` via ILSpy/dnSpy. Mirroring the reference's structure makes diffing
against new upstream patches cheap — a real argument *against* a pure-ECS rewrite of gameplay.

### 1.4 Protocol versioning and data
- **One protocol version at a time** (`CURRENT_MC_VERSION`, `LOWEST_SUPPORTED_MC_VERSION`);
  currently Java 1.21.11 (+ Bedrock WIP).
- All game data extracted from vanilla by a Fabric "Extractor" mod into `assets/*.json`, then
  `pumpkin-codegen` emits `pumpkin-data/src/generated/` (never hand-edited, never hardcode
  vanilla values). Valence does the same (Fabric extractor in-repo).
- **Lesson:** build a data-extraction pipeline on day one (for Rust: dump prefab/item/blueprint
  definitions and protobuf schemas from the game's assemblies/bundles) and codegen it. Track
  only the latest client build — Facepunch force-updates clients monthly, so multi-version support
  is pointless; make "rebase onto new monthly build" a scripted process.

### 1.5 World / chunk storage
DashMap concurrent chunk cache; load path: request -> cache -> async disk -> generate -> light ->
serialize. Pluggable formats: Vanilla Anvil, Linear, and a custom "Pump" format.
(README, architecture doc). Facepunch Rust has no chunk streaming — the map is procedurally
generated from seed/size and the save is an entity snapshot — so this part transfers less;
the transferable idea is "pluggable save backend behind a trait".

### 1.6 Plugin system — moved from native cdylib to WebAssembly components
- Older docs (mintlify) describe **native Rust `cdylib` plugins** with an integer "plugin API
  version" (v2) that bumps whenever event layout breaks binary compat. Async-first events with
  priority, blocking/non-blocking handlers, cancellation, a service registry, per-plugin data dir.
  https://mintlify.wiki/Pumpkin-MC/Pumpkin/plugins/introduction (likely stale)
- **Current repo:** plugins are `.wasm` Component Model components on wasmtime, interface defined
  in WIT (`pumpkin-plugin-wit`, mirrored to a separate repo). Multiple host versions live side by
  side (`pumpkin-wasm-host-v0_1`, `-v0_2` behind feature `plugin-v0_2`). Config in `pumpkin.toml
  [plugins]`: `enabled`, `hot_reload`, `allow_unsigned`, `verify_signatures`,
  `allowed_permissions`/`blocked_permissions`, per-plugin `max_memory_mb`. SDKs in Rust, Python,
  C#, C, Go, Kotlin. Event contract rule: existing events fire at identical points with unchanged
  payloads; cancellable events must honour `cancelled()`.
  https://respawnhost.com/en/wiki/games/pumpkin-minecraft/pumpkin-plugins/ , AGENTS.md
- License split: server GPL-3.0, plugin API/WIT/utils MIT OR Apache-2.0 so third-party plugins
  aren't forced GPL. **Copy this.**
- **Lesson:** native dylibs were abandoned in favour of wasm for ABI stability, sandboxing,
  language freedom, and hot reload. Versioning the host per WIT major version lets old plugins
  keep running while the API evolves.

### 1.7 Performance claims and honesty
- ~5–15 ms startup vs ~15 s vanilla / ~10 s Paper; ~100 MB RAM empty vs 1.8 GB vanilla / 1.4 GB
  Paper (Ryzen 7600X, view distance 10, offline mode, 10 stationary players).
- Pumpkin's own page calls the comparison **unfair** — far fewer features (mob AI partial,
  pistons broken, A* pathfinding unfinished). No published 100-player-under-load numbers.
- Docs' own target: stable 20 TPS, 100+ players, ~2–4 GB at 50 players on 8c/16 GB.
- https://respawnhost.com/en/wiki/games/pumpkin-minecraft/pumpkin-vs-paper-vanilla/
- https://botmonster.com/self-hosting/pumpkin-minecraft-server-in-rust-status/

### 1.8 What was hard (observed)
1. **Feature parity, not speed.** After 2+ years: redstone pistons broken, mob AI partial,
   pathfinding unfinished. Startup/RAM wins come free; gameplay parity is the long pole.
2. **Robustness:** roadmap item to remove `unwrap`/`expect` from hot paths; clippy now denies
   `unwrap/expect/panic/todo!`. Enforce this from commit 1.
3. **Concurrency hygiene:** the sync-tick/async-edges rule and "no guard across await" were
   learned, not designed.
4. **API stability for plugins:** needed multiple host versions and a separate WIT repo.
5. **Testing gameplay:** they rely on `pumpkin-gametest`, Mineflayer/rust-mc-bot bots, MSPT and
   memory comparisons master-vs-branch, plus real-client checks. Plan a headless bot client early.

---

## 2. Peers (Minecraft, Rust and Java)

### 2.1 Valence (valence-rs/valence) — framework on bevy_ecs
- A *library/framework*, not a server: you compose Bevy `Plugin`s; nothing vanilla by default.
  Goals: complete protocol abstraction, direct protocol access, modular, efficient ("thousands of
  players"). Targets only the latest MC version (older clients via ViaBackwards).
- Interest management via **layers**: `ChunkLayer` (chunks/dimension) and `EntityLayer`
  (entities) are ECS components; clients have `VisibleChunkLayer`/`VisibleEntityLayers` +
  `ViewDistance`. Layer packet writers: unconditional, `except_writer` (all but one entity),
  `view_writer` (viewers of one chunk pos), `radius_writer` (viewers within N blocks). Packets are
  encoded once into a layer buffer and the bytes fanned out to viewers.
- Maturity: "early in development, many features unimplemented"; ~3.2k stars, last push
  2026-01 (slow). Fabric data extractor in repo.
- https://github.com/valence-rs/valence ,
  https://raw.githubusercontent.com/valence-rs/valence/main/crates/valence_server/src/layer.rs

### 2.2 Feather (feather-rs/feather) — inactive
- ECS server + `libcraft` + **Quill**: plugins in Rust compiled to wasm, sandboxed VM. Early
  benchmarks: 1M entities, 500 players — before gameplay existed. README: "inactive, contribute to
  valence instead". https://github.com/feather-rs/feather
- **Lesson:** benchmarks of an empty engine are meaningless; projects die in the parity grind.
  Scope must be achievable by a small team.

### 2.3 FerrumC (ferrumc-rs/ferrumc)
- MC 1.21.8; Bevy ECS ("lockless concurrency"), Tokio, fully multithreaded; custom network, NBT
  and Anvil codecs; embedded K/V store for chunks (claimed "crazy fast"); vanilla world import.
  ~30-crate monorepo, `ferrumc-state` holds global `ServerState` behind `Arc`.
- Currently a **fresh rewrite** on a dev branch; not production ready.
- https://github.com/ferrumc-rs/ferrumc , https://tomevault.io/tome/ferrumc-rs/ferrumc
- **Lesson:** second ground-up rewrite in the Rust-MC space (Feather -> Valence, FerrumC v1 -> v2)
  — architecture churn is the norm; isolate protocol/codec crates so they survive rewrites.

### 2.4 Hyperion (andrewgazelka/hyperion) — 10k-player single-world
- ECS: **Flecs** via flecs-rust (README wording also mentions "multi-threaded Bevy ECS"; verify).
  Tick = Ingress -> Core systems -> Game systems -> Egress, 50 ms.
- **Proxy split:** one game server, N horizontally-scaled proxies; players connect to proxies.
  Proxies do per-player work and *regional multicast* (local via BVH, channel, global, unicast).
  Server emits one broadcast; proxies fan out.
- Numbers (14-core M-series MBP, 32-chunk view): 1k players 0.40 ms tick / 15.3% of one core;
  5k players 1.42 ms / 35.6% one core (2.54% total CPU). Goal: beat EVE's 8,825-player battle.
- MC 1.20.1; purpose-built event server, not survival.
- https://github.com/andrewgazelka/hyperion
- **Lesson:** at scale, packet fan-out/encoding/compression/encryption — not simulation — is the
  cost. Separate "simulate" from "replicate"; encode once, copy many.

### 2.5 Minestom (Java) — "from scratch, no features by default"
- Library not server; no vanilla features, you implement what you need ("less time to implement
  every missing vanilla feature you want than removing every vanilla feature that slows you down").
- **Instances** instead of worlds: lightweight in-memory chunk collections (minigames, skyblock).
- `ThreadDispatcher` assigns *partitions* (chunks) to a fixed pool of `TickThread`s
  (`DISPATCHER_THREADS`); custom `ThreadProvider` can group adjacent chunks into regions for cache
  locality. Cross-thread access via **Acquirable**: same thread = free; else signal owner thread
  and block; acquisition checked at entity-tick boundaries.
- Removed its "extensions" loader (plugins are just your app's code).
- https://github.com/minestom/minestom , https://wiki.minestom.net/thread-architecture/acquirable-api/inside-the-api ,
  https://javadoc.minestom.net/net/minestom/server/thread/ThreadDispatcher.html ,
  https://mintlify.wiki/minestom/Minestom/core-concepts/threading
- **Lesson:** region-partitioned parallel tick with an explicit ownership/acquire protocol is a
  proven alternative to ECS parallelism (also what Folia does for Paper).

### 2.6 Other Rust game servers
- **Veloren** (Rust voxel MMO, specs ECS): 30 Hz tick; region subscription (player subscribed to
  own + neighbour regions); moved chunk serialization/compression *out of the ECS* tick;
  connection handling to its own thread; Prometheus + Tracy profiling; constant-tick clock with
  hybrid sleep (OS sleep then spin) for jitter. A 0.7 release party had ~280 ms ticks vs 33 ms
  budget — message handling 80, event handling 60 (single-threaded), worldgen 42, physics 35,
  entity sync 35. https://veloren.net/devblog-93 , https://planet.freegamedev.net/?p=26894
- **RustyCore** — TrinityCore WotLK port to Rust aiming at behavioural parity with C++ reference,
  verifying packet formats and runtime order against source. https://github.com/alseif0x/rustycore/wiki
- **L2Shablya** — Lineage 2 emulator in Rust. https://github.com/artemijan/l2shablya
- **Azalea** (Rust MC bot/client lib on bevy_ecs) swapped `Arc<RwLock<World>>` -> `Arc<Mutex<World>>`
  to fix contention/starvation. https://git.matdoes.dev/mat/azalea/commit/2d1fd83f9f932484165f2c3450e6e71234d3473a
- **Not found:** no public Rust-language reimplementations of Facepunch Rust (Legacy or current),
  Tarkov, Albion, Terraria, or Source servers. Terraria's ecosystem (TShock/OTAPI) and Tarkov's
  (SPT/Fika) patch the official binaries instead. A from-scratch Facepunch Rust server would be a
  first — treat that as a risk signal (no prior art for the protocol/simulation).

---

## 3. Facepunch Rust context (to map lessons onto)
- Networking: RakNet (C++) wrapped for C#; entity state sent as **Protobuf** messages defining
  exactly what is networked. https://garry.net/posts/rusts-networking ,
  https://wiki.facepunch.com/rust/Protobuf~edit
- Interest management: `NetworkVisibilityGrid` of network groups; vanilla subscribes a square of
  radius 8 cells ("far") and 4 ("high priority"); a community circular-distance mod claims ~20%
  network savings. https://codefling.com/plugins/circular-network-distance
- Existing mod ecosystem: Oxide/uMod and Carbon hook the official server.
  https://docs.carbonmod.gg/docs/core/hooks/network
- A Rust-language RakNet exists (`ruknet`): https://docs.rs/crate/ruknet/0.1.2 (maturity unknown).
- Implication: wire format is fixed by the client (RakNet + protobuf), so serialization choice is
  only free for *internal* paths (saves, IPC, proxy links).

---

## 4. Plugin system options in Rust (trade-offs)

| Option | Perf of host<->plugin call | ABI stability | Sandboxing | Hot reload | Languages | Notes |
|---|---|---|---|---|---|---|
| Native `cdylib`, raw Rust ABI | Best (direct call) | **None** — same rustc + same dep versions required | None; plugin panic/UB kills server | Possible but unsafe (TLS, statics, dangling vtables) | Rust only | Pumpkin v1 approach, abandoned |
| `abi_stable` / `stabby` dylib | Near-native | Yes, via `#[repr(C)]`-like stable types, runtime layout checks | None | Load-only in practice (abi_stable never unloads) | Rust (C via FFI) | Per-platform builds; SWC rejected this for CI/distribution pain. stabby more active than abi_stable |
| wasm via **wasmtime** Component Model + WIT | Host call overhead ~ns; data must be copied/serialized across boundary | Yes (WIT, versioned) | Yes: memory caps, capability perms, epoch interruption | Yes (drop instance, re-instantiate) | Rust, C, Go, C#, Python, JS… | Pumpkin today. Pooling allocator + CoW memory = fast instantiation |
| wasm via **Extism** | Host function overhead "a few ns" per their maintainers; byte-buffer ABI | Yes | Yes | Yes | Many PDKs | Simpler than Component Model, less typed |
| Wasmer | Similar | Yes | Yes | Yes | Many | SWC's choice; startup slow until compiled-module cache |
| Embedded Lua (`mlua`, LuaJIT/Luau) | Fast for small calls, GC pauses | Yes (dynamic) | Partial (Luau sandbox) | Trivial | Lua | Good for config/scripting-level mods; Garry's Mod precedent |
| JS (deno_core / rquickjs) | Slower, heavy runtime | Yes | Partial | Trivial | JS/TS | Familiar to modders; big binary |

Sources: SWC ADR https://github.com/swc-project/swc/blob/main/docs/adr/00001-support-transformation-plugin-native.md ;
wasmtime interruption https://docs.wasmtime.dev/examples-interrupting-wasm.html ("epoch-based
interruption … much more efficient than fuel") ; fast instantiation
https://docs.wasmtime.dev/examples-fast-instantiation.html ; Extism https://docs.rs/crate/extism ,
https://github.com/extism/extism/issues/680 ; stabby/abi_stable https://docs.rs/crate/stabby/latest ;
Component Model plugins https://docs.wasmtime.dev/wasip2-plugins.html .

**Recommendation pattern (synthesis):**
- Two tiers. (1) First-party "modules" = normal Rust crates compiled in (feature flags / ECS
  plugins, Valence-style) — zero overhead, full access. (2) Third-party "plugins" = wasmtime
  components with a versioned WIT world, permissions, memory caps, epoch deadlines, hot reload.
- Hot-path rule: plugins subscribe to *coarse* events (player connect, item craft, entity death,
  command) and get handles + host calls; never run plugins per-entity-per-tick across the wasm
  boundary. Batch events per tick if needed.
- Oxide/Carbon parity: the existing ecosystem is C# hook-based (`OnEntityTakeDamage` returning
  non-null cancels). A C# SDK (Pumpkin ships one via componentize-dotnet-style toolchains) and a
  hook-name compatibility layer would be the adoption lever; full Oxide binary compat is not
  realistic without embedding .NET.
- Keep the plugin API crate permissively licensed even if the server is copyleft (Pumpkin).

---

## 5. General architecture lessons

### 5.1 ECS vs OOP
- **ECS pros for servers:** cache-friendly iteration over thousands of entities, automatic
  system-level parallelism (Bevy schedules non-conflicting systems in parallel), clean
  replication via change detection (`Changed<T>`), easy "interest" components. Valence, FerrumC,
  Hyperion (Flecs), Veloren (specs), Feather all chose ECS.
- **OOP/mirror pros:** 1:1 diffability with the reference implementation (Pumpkin's explicit
  policy), easier parity work, intuitive for contributors porting from decompiled C#.
- Track record: the ECS-based MC servers are frameworks or event engines (Valence, Hyperion) or
  in rewrite (FerrumC); the furthest-along *vanilla-parity* server (Pumpkin) is not ECS.
- **Synthesis for a Rust (Facepunch) server:** ECS (bevy_ecs standalone) for the *data plane* —
  transforms, network groups, replication, physics proxies, decay/upkeep sweeps — while gameplay
  rules port as systems named after the C# methods they mirror (`BaseCombatEntity::Hurt` ->
  `hurt_system` w/ doc pointer), keeping diffability. bevy_ecs hooks/observers give the
  "OnEntityX" event points plugins need.

### 5.2 Tick architecture
- Fixed-rate sync tick with async edges (Pumpkin, Hyperion, Veloren). Pipeline:
  ingress (drain decoded packets from net tasks via channels) -> simulation -> egress (build
  per-group deltas, encode once, hand bytes to net tasks).
- Never `await` inside simulation; no locks shared between tick and net tasks — channels only.
- Constant-tick clock with hybrid sleep for jitter (Veloren). Measure MSPT per stage
  (Tracy + Prometheus) from day one.
- Parallelism options: (a) ECS system-level parallelism (Bevy/Flecs), (b) spatial partition
  ownership (Minestom ThreadDispatcher/Acquirable, Folia regions), (c) Rayon data-parallel
  inside systems. Facepunch Rust's single-world large map suits (a)+(c); (b) adds cross-region
  complexity for raids/projectiles.

### 5.3 Interest management / network culling
- Grid subscription is the common denominator: Facepunch's NetworkVisibilityGrid, Veloren
  regions, Valence layers + view distance, Hyperion BVH. Cell membership update on move, diff
  subscribe/unsubscribe sets, send spawn/destroy on transitions.
- **Encode once per cell, fan out bytes** (Valence layer buffers, Hyperion proxies). Per-viewer
  work should be memcpy + encryption, not re-serialization.
- Tiered priority/rate (Facepunch's far=8 vs high-priority=4 cells): far entities update less often.
- Circular instead of square subscription saves ~20% bandwidth at same visual range (community
  plugin measurement) — cheap win.
- Consider a Hyperion-style proxy tier only if targeting >1k players; for typical 100–500 player
  Rust servers a single process suffices but the simulate/replicate split should still exist
  in-process so a proxy can be extracted later.

### 5.4 Spatial partitioning
- Uniform grid (hash of cell coords) for network groups and broad queries — matches Facepunch's
  own model, O(1) updates, trivially parallel.
- BVH (Hyperion) or loose quadtree for range queries over uneven density; Facepunch Rust bases
  cluster heavily, so a grid with per-cell vectors + optional finer sub-grid is pragmatic.
- Physics/collision is the hard part: the real server uses Unity PhysX. Options are Rapier
  (Rust) with baked colliders from the map + prefabs. No peer project solved full physics parity;
  Hyperion/Pumpkin implement simplified MC collision only.

### 5.5 Determinism
- None of the surveyed servers aim for lockstep determinism; all are server-authoritative state
  replication. Pumpkin even keeps movement **client-authoritative** (deliberate divergence,
  matching vanilla's lenient checks). For Facepunch Rust, determinism matters only for
  testability: seedable RNG per system, fixed timestep, ordered iteration (sort by entity id
  where results escape), so replay-based regression tests are possible.

### 5.6 Serialization / zero-copy
- Wire: fixed by the client (protobuf over RakNet). Use `prost` or a hand-rolled codegen'd
  encoder writing into pooled `bytes::BytesMut`; Pumpkin/FerrumC both wrote custom codecs for
  speed. Fuzz the decoders (Pumpkin ships `pumpkin-fuzzer`).
- Internal: `rkyv` for zero-copy snapshots/saves and IPC (archived structs mmap-able);
  `bitcode` fastest/smallest for transient messages but **no format stability** — never for saves.
  https://github.com/djkoloski/rust_serialization_benchmark , https://rkyv.org/print.html
- Save format behind a trait (Pumpkin: Anvil/Linear/Pump) so you can start with a compatible
  format and swap for an embedded K/V (FerrumC) later.

### 5.7 Process lessons
- Data extraction + codegen pipeline first; never hand-copy constants (Pumpkin, Valence).
- Single target client version; script the monthly update.
- Headless bot client and in-process gametest harness early (Pumpkin gametest + bots).
- Deny `unwrap/expect/panic` in clippy from the start.
- Benchmarks only count under realistic load with features enabled; publish caveats (Pumpkin's
  honest "unfair comparison" note).
- Library-first (Minestom/Valence) vs server-first (Pumpkin): a framework with vanilla gameplay as
  an optional module set gets you both — the user's stated goal "Pumpkin but for Rust" plus
  framework flexibility points to: `core` (ECS, tick, net, interest) + `vanilla` (gameplay
  modules) + `plugin-host` (wasm) as separate crates.
