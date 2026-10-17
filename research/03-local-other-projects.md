# 03 — Related work already on this PC

Scope: what existing local work bears on a high-performance Rust-language server framework for
Facepunch's *Rust*. Surveyed 2026-10-17. Paths absolute. Read-only survey; facts quoted from the
files named, not recalled.

## TL;DR — the four that matter

| rank | project | why it matters |
|---|---|---|
| 1 | `C:\Users\Hexay\rust-map-explorer\research\2026-09-02-server-hotspots.md` + `2026-09-01-plugin-compat-surface.md` | **This project has already been scoped once.** Measured what a real RustDedicated spends time on and how large the Oxide/Carbon plugin API surface is. Read both before any design decision. |
| 2 | `C:\Users\Hexay\rust-map-explorer\server-profiling\` (`svprof`) | Rust CLI: web-RCON client, Perfetto trace aggregator, `.dem` demo reader, plus 5 Oxide load-gen plugins (fake players, NPCs, buildings). Ready-made benchmark harness to compare a new server against vanilla. |
| 3 | `C:\Users\Hexay\rust-map-explorer\rust-seed-reversal\` (worldgen) + `viewer\crates\rustmap-*` | Bit-exact Rust port of Rust's procedural worldgen (build 25675327 / protocol 289), `.map` reader/writer, Unity asset-bundle (UnityFS + type-tree) reader, StringPool/prefab-id reader, GJK/OBB port. A server needs every one of these. |
| 4 | `C:\Users\Hexay\sapling\` + `C:\Users\Hexay\acacia\acacia\` | The user's own Rust **game-server framework** (Minecraft Bedrock) and the sans-IO **RakNet** client+server crate it sits on. Architecture template (shards, bevy_ecs per shard, handler-trait plugins) and reusable networking design. |

## 1. Prior scoping of exactly this project (rust-map-explorer/research)

`C:\Users\Hexay\rust-map-explorer\research\` (index in its `README.md`).

### 1a. `2026-09-01-plugin-compat-surface.md` — Oxide/Carbon API surface
- Corpus: 203 most-downloaded uMod plugins (356k LOC), Roslyn-bound against the real `Managed` dir.
- **5,174 unique symbols** (GAME 839 types/3,048 members, UNITY 86/389, OXIDE 135/661, HARMONY 8/8).
  50% of plugins fully bind at 3,429 symbols; 90% at 4,948. Chao1 estimate for the whole 1,710-plugin
  ecosystem: ~8,800. Not saturating.
- Shim-hostile features rare: reflection-by-name / NonPublic / `[HarmonyPatch]` / transpilers in
  6.4% overall, 10.9% of maintained plugins.
- 900 hook names declared; head is small (`OnEntitySpawned`, `OnPlayerConnected`, `OnEntityKill`,
  `OnEntityTakeDamage`).
- Verdict: blocker is surface *breadth*, not metaprogramming — "same order as implementing the
  Bukkit API". The number bounds the interface, not the behavioural work.
- Gotcha: exclude `Oxide.References.dll` when compiling against Managed (re-embeds types → CS0433).

### 1b. `2026-09-02-server-hotspots.md` — what a RustDedicated actually costs (721 lines; key results)
Instrument: built-in `profile.perfsnapshot` / `perfsnapshot_stream` (`-enableProfiler`), gzipped
Perfetto JSON, frame names `Assembly!Namespace::Method`.
- **Entity count is not the cost driver.** +8k inert boxes, +10k player-placed entities → ~+1%.
  `ObjectWorkQueue`/`InvokeHandler` tick only registered entities. Cost tracks *active* entities.
- **Largest single line is native PhysX** (`Internal_RaycastNonAlloc_Injected` etc.).
- **Allocation pressure ~1.4 KB / 10 frames** — "no GC" is not an argument.
- NPC AI + navmesh ≈ 30% of instrumented time (managed); `NavMesh.CalculatePath` 153 µs/call real.
- Turrets: constant factor (~3 µs/turret/frame), engine already frame-budgets the queues.
- Per player ≈ 7 µs/frame. Superlinear terms are **per-player**: occlusion pairs (≈n² but proven to
  be *local density*, not headcount), network write path ~n^1.34–1.5 (fan-out S(n)).
  `net.visibilityRadiusFarOverride` drives both.
- `server.UsePlayerUpdateJobs 4` enables `GatherPairsParallel` — free win Facepunch ships off.
- **Oxide dispatch ≈ 61% pure tax**: `Interface.CallHook` leases a pooled array + 2 locks before
  discovering 84.5% of calls have no subscriber; `RustCore` `IOn*` hooks double-dispatch. "First
  concrete measured argument in favour of a port": keep hook names/signatures, make unsubscribed
  hooks free.
- **Only frame spike found: building collapse** — `DoServerDestroy → BuildingManager.CheckSplit`
  runs an unbudgeted O(N) `EntityLinkBroadcast` BFS per destroyed block; 117-block base collapse =
  105 ms in one frame. Fix is algorithmic (batch into a budgeted queue).
- Synthetic connections skip encryption (`encryptionLevel` only set in handshake); real clients at
  `server.encryption 2` pay native EAC AES on Entities/EntityPosition.
- Trace-reading rules: ns/call < ~150 is profiler artifact; tick-driven callsites normalise to
  wall-clock, not frames; never compare totals across captures.
- Stated conclusion at the time: case for porting hot subsystems to Rust is weak on raw speed; the
  case is (a) hook-dispatch redesign, (b) algorithmic fixes (collapse, spatial indexing), (c) S(n).

### 1c. `2026-09-02-load-simulator.md` — how to make fake load that actually loads
Every population has a silent "looks populated, does nothing" failure mode:
- Fake players need a synthetic `Network.Connection` + `PlayerInit` (userID ≥ 10,000,000, else
  `IsBot` and excluded from `PlayerCache`); authLevel 0; not sleeping; call `EnterGame()` directly
  (EAC auth never completes); must move.
- Antihack state trap: one oversized tick (>1.1 m) is permanent rejection. Speed cap 2.8 m/s
  walking. Noclip capsule r=0.34 at chest height on `DefaultMask=1503731969`; trees/rocks trip it.
  `Respawn()` discards placement — use `RespawnAt`.
- Gen2 NPCs need Humanoid navmesh (12/130 monuments); Gen1 need an `AIInformationZone`.
- NPC→NPC gunfire does zero damage; NPC melee can't hit `BasePlayer`.
- Budget convars to uncap: `aithinkmanager.framebudgetms`, `ai.spliceupdates`, `ai.sleepwake`;
  Gen2 FSM budget is a hardcoded `1.0` in `ServerMgr.Update`.
- Three subsystems change regime when any player is present (sense refresh, FSM interval,
  NPCNetworking, movement antihack) — zero-player measurements are of the idle branch.

### 1d. `2026-09-01-demo-composition.md` — Rust `.dem` format + real world composition
- `RustDedicated_Data/StreamingAssets/{benchmark,fresh_wipe_benchmark}.dem` (server install only).
- Format RE'd from `Rust.Demo.dll` / `Rust.Data.dll`: header string, `DemoHeader` protobuf, then
  `[i32 size][i64 timeMs][payload][0 0]`; payload byte 0 = message id **+140** offset
  (`5 Entities, 6 EntityDestroy, 9 RPCMessage, 10 EntityPosition`). `Entity.BaseNetworkable` field 1
  uid, field 3 prefabID. Implemented in `server-profiling/src/demo.rs`.
- Built world: ~167 bases, ~47 blocks/base, walls:foundations 4.8:1. Demos are flythroughs, no
  behaviour. Full `.sdem` server demos have no player.

### 1e. `server-profiling/docs/PLAN.md` — delivery vehicle
`Rust.Harmony.dll` loads every DLL in `<server>/HarmonyMods` at startup, no allowlist, before
Oxide — a first-party path for a native acceleration layer (hybrid strategy if a full rewrite is
not pursued). `entity.spawngrid` NREs over RCON (no player context).

## 2. Code inventory — Facepunch Rust related

| path | lang | purpose |
|---|---|---|
| `C:\Users\Hexay\rust-map-explorer\server-profiling\` | Rust (`svprof`) + C# Oxide | RCON-driven load ramp + Perfetto trace aggregation + `.dem` reader. `src/{rcon,sweep,classes,trace,demo}.rs`; `oxide/{ProfSweep,WorldSim,WorldSimBots,WorldSimNpc,BuildSim}.cs`. No tests. |
| `C:\Users\Hexay\rust-map-explorer\rust-seed-reversal\worldgen\` | Rust | Bit-exact worldgen port; 9 reference worlds identical to game `.map`; 4500 map in ~33 s on 16 threads vs ~5 min in-game. Base layers still call Facepunch's `RustNative.dll` via `LoadLibrary`. Modules: `math, terrain, prefab, stages, unity, formats, oracle, runtime`. |
| `…\rust-seed-reversal\probe\` | C# Harmony mod | Captures terrain state at every worldgen stage boundary on a live server (trace corpus). Pattern for an "oracle" against vanilla. |
| `…\rust-seed-reversal\process-reuse\` | scripts / CRIU | Experiments in reusing one warm RustDedicated across seeds; lists 7 re-entrancy blockers in `WorldSetup.InitCoroutine`. Shows startup cost (multi-minute, multi-GB) — a fast-boot server is itself a selling point. |
| `…\rust-seed-reversal\docs\spec\` | docs | `PORT-SPEC`, `PLACEMENT-SPEC`, `STAGE-GRAPH`, `GJK-SPEC` (OBB/GJK port), `NATIVE-READING` (Mono icall table / UnityPlayer.dll reading). |
| `…\rust-seed-reversal\docs\deploy\` | docs | `NATIVE-PORT-SCOPE` (removing RustNative.dll), `LINUX-WORKER` (running port on Linux, parity), `WORKER-PLAN`. |
| `C:\Users\Hexay\rust-map-explorer\viewer\crates\rustmap-format\` | Rust | `.map` parser: LZ4 stream, protobuf world data (`proto.rs`), terrain layers. |
| `…\viewer\crates\rustmap-assets\` | Rust | **Unity asset-bundle reader**: UnityFS, serialized files, type trees, meshes, textures, colliders, StringPool, manifest, monument loot. Bins incl. `stringpool`, `collidertri`, `lootmap`, `bake`. |
| `…\viewer\crates\rustmap-spawn\` | Rust | Offline spawn-field computation (where spawn populations can place). |
| `…\viewer\crates\rustmap-wasm` + `web\` | Rust/TS | Browser map viewer (WASM + WebGL). |
| `C:\Users\Hexay\rust-map-explorer\rustplus-desktop\` | C# | **Vendored third-party** Rust+ companion app. CLAUDE.md: never load as project context. |
| `C:\Users\Hexay\RustOverlay\rustoverlay-agent\` | Rust (rewrite from C#/WPF, decided 2026-10-15) | Client-side team overlay; reads `output_log.txt` + screen capture, no injection. Crates `ro-{app,audio,capture,core,net,vision}`. Own protobuf wire contract in `rustoverlay-contracts\proto` (buf). Low relevance except log formats and Rust/Windows experience. |
| `C:\Users\Hexay\RustOverlay\backend\` | Python (relay, API, k8s/GitOps) | Relay server for the overlay. |
| `C:\Users\Hexay\rconSpoof\` | C# Oxide plugin | Adds fake SteamIDs to RCON player list (BattleMetrics padding). Shows RCON `playerlist` surface. |
| `C:\Users\Hexay\RustBotv2\` | Python | Discord bot (~10k guilds): Steam→BattleMetrics player/server tracking; route/service/repo layering. BattleMetrics API + RCON-scoped key knowledge. |
| `C:\Users\Hexay\RustbotRecode\` | Python | Older generation of the same Discord bot. |
| `C:\Users\Hexay\rustbot-backups\` | SQL dump | `player_sessions_*.sql.gz` — BattleMetrics session data; possible source for realistic population/concurrency curves. |
| `C:\Users\Hexay\RustMacro\` | Python | Client-side auto-loot macro (screen coords). Irrelevant. |
| `C:\Users\Hexay\rustplus.config.json` | JSON | Rust+ pairing config (credentials — not read). |
| `C:\Users\Hexay\udp\` | Python/JS + gost | SOCKS5 UDP-associate proxies for bots. Marginal. |
| `C:\Users\Hexay\Tracing\WPPMedia` | — | Windows WPP trace output. Irrelevant. |
| `C:\Users\Hexay\src\PhysX\` | C++ | **NVIDIA PhysX SDK 4.1 source** (the version in Unity 2022-era). Used as a compiled oracle (`Variant::PhysX` FFI shim) for the GJK/raycast port. Directly relevant if the server must reproduce Unity physics queries. |
| `C:\Users\Hexay\weedhook\rustmaps\`, `weedhook\atlas_rust\` | notes | Security/recon notes on rustmaps.com and an "Atlas" Rust service (bug-bounty work). Not code to reuse; contains creds — leave alone. |

### Game/server installs (for decompile and vanilla A/B)
- `C:\rust-builds\{staging-25675327, 288-25129933, 287-24253458, 24983602}` — pinned
  `Managed\`, `RustNative.dll`, `UnityPlayer.dll`, `Plugins-x86_64`.
- `C:\steamcmd\steamapps\common\rust_dedicated` — public branch dedicated server.
- `C:\Program Files (x86)\Steam\steamapps\common\Rust` — client.
- `C:\dumps\` — only three `steamcmd.exe` assert minidumps (2026-09-03). Nothing relevant.
- Not present: `C:\rustserver`, `C:\rustprof` (referenced in older docs; gone).
- No `.proto` files for Facepunch's network protocol anywhere under rust-map-explorer; Rust's
  protobuf types are decoded ad hoc (`rustmap-format/src/proto.rs`, `svprof/src/demo.rs`).
- No Carbon assemblies on the machine (hotspots doc notes this).

## 3. Code inventory — other game-server / protocol work (architecture templates)

| path | lang | purpose |
|---|---|---|
| `C:\Users\Hexay\sapling\` | Rust | **Rust Bedrock server framework** (user's own). Crates `sapling{,-api,-macros,-shard,-net,-world,-leveldb,-data}`. Shard = OS thread + own `bevy_ecs::World`; worlds are layer entities (Valence model); cross-shard = message passing w/ two-phase handoff; handler-trait plugin API with priorities and cancel, facade hides bevy; inbound decoded on net threads into per-shard typed queues; outbound never blocks, encode-once-per-layer, encrypt per player; CoW template/arena worlds. Milestone 1 (hub) in progress. `docs/DESIGN.md` 811 lines. |
| `C:\Users\Hexay\sapling\research\worlds-and-ecs.md` | doc | Comparative teardown of **Chorus, Pumpkin, Valence** (licence map, mistakes to avoid: global `ResMut<Level>`, chained serial schedules, O(handlers×packets) dispatch, socket I/O on tick thread, bevy-as-public-API lock-in). Directly reusable reasoning. Also `dragonfly.md`, `acacia-server-gaps.md`. |
| `C:\Users\Hexay\acacia\acacia\` | Rust | Bedrock client library. **`acacia-raknet`**: network-free RakNet client *and server* (reliability, split packets, ACK/NACK, ordering; ~555 lines in `src/*.rs` top level + `reliability/`, `server/`, `wire/`). `acacia-session` (ECDH+AES-CTR, compression, batching, server side), `acacia-mitm` (record/rewrite proxy), `acacia-testserver` (replay recorded server join), codegen from protocol JSON. Facepunch Rust also runs on a RakNet derivative (`Facepunch.Raknet` native, see `Raknet!Peer::SendTo` in traces) — wire is not Bedrock RakNet-compatible, but the sans-IO design is the template. |
| `C:\Users\Hexay\acacia\bdsre\` | Python | BDS (Bedrock Dedicated Server) decompiler/RE tool — "what does vanilla actually do". Analogue of ilspycmd-on-Managed for Rust. |
| `C:\Users\Hexay\azalea\azalea\` | Rust | Checkout of **Azalea** (Minecraft Java bot/client framework, bevy_ecs-based). Third party. |
| `C:\Users\Hexay\bluemap-reverse\` | Rust | User's tool: BlueMap web map → playable MC Java world. |
| `C:\Users\Hexay\prequal\` | Rust | User's LLM-inference request router (k8s Gateway API EPP + proxy). Shows production-grade async Rust networking. |
| `C:\Users\Hexay\qr_site\` | Rust + WASM | QR site with core/wasm/bench crates. |
| `C:\Users\Hexay\rustLearning\` | Rust | Learning workspace; its `CLAUDE.md` holds the user's **Rust style rules** (thiserror/anyhow, no unwrap, enums over bool bags, no glob imports, contain `unsafe` behind typed APIs with `// SAFETY:`, generate pointer wrappers from SDK dumps via proc macros, model C++ inheritance without `dyn`). Adopt for this project. |
| `C:\Users\Hexay\rsps\{rsmod,Alter,RuneC}` | Kotlin / C | RuneScape private-server engines (rsmod, Alter: Kotlin game servers w/ plugin systems) and RuneC (user's C OSRS-like sim with headless deterministic mode). Prior art in tick-based server engines. |
| `C:\Users\Hexay\gangserver\` | Java | Paper (Minecraft) server plugin. |
| `C:\Users\Hexay\java_deobfusactor\` ("jarquarry") | Node/Java | Static JAR deobfuscator via bytecode emulation (malware triage). |

No Pumpkin, Valence, or Minestom checkouts found locally (only referenced in sapling research).
No `C:\Users\Hexay\source\repos` content beyond an empty-ish `ClassLibrary1`; `Documents\Code`
holds coursework (Battleship, Fixr, AtlasProfiles, Rfiles) — irrelevant.

### All Cargo roots found (home + one level deeper)
`acacia/acacia`, `acacia/acacia-look` (worktree), `azalea/azalea`, `bluemap-reverse`, `prequal`,
`qr_site` (+`core`,`wasm`,`bench`), `rustLearning` (+`hello`,`memory`),
`rust-map-explorer/server-profiling`, `rust-map-explorer/viewer`,
`RustOverlay/rustoverlay-agent`, `sapling`. Plus deeper: `rust-seed-reversal/worldgen`,
`rust-seed-reversal/tools/{placementbake,prefabbake}`.

## 4. Gotchas from memory stores relevant to Rust server internals

From `C:\Users\Hexay\.claude\projects\C--Users-Hexay-rust-map-explorer\memory\`:
- **Decompile, don't recall** (`decompile-the-server.md`): `ilspycmd <Managed>/Assembly-CSharp.dll -t <Type>`,
  pin ilspycmd `--version 9.0.0.7889`. Pick the Managed dir matching the build; classes differ per
  build; UnityPlayer icall indices differ per build.
- **Re-read `buildid` in `appmanifest_258550.acf`**, never trust steamcmd exit code. steamcmd
  "Access Denied" = rotated beta branch; clear `InstalledDepots` and validate.
- **Mono float semantics** (`mono-narrows-at-locals.md`): Mono evaluates float exprs in double,
  narrows only at float locals/fields/params/returns; Burst/native is true f32 incl. libm (`cosf`).
  LLVM const-folds `f32::sin` of literals in double — `black_box` test inputs. Critical for any
  simulation that must match vanilla bit-for-bit (antihack thresholds, physics).
- **PhysX midphase** (`two-midphases-disagree.md`): game mesh colliders are BVH34 → raycasts take
  BV4, not RTree; association differs.
- **RustNative.dll** (`rust-worldgen-is-native.md`): height/biome/topology/splat are x86-64 native,
  imports only KERNEL32/PSAPI; `generate_height` must be called first (process-global state).
- **Asset bundles** (`rust-asset-bundles.md`): read via type tree only; alignment `meta_flag & 0x4000`;
  **prefab ids are a build-time table, not a hash** (don't retry hashing); prefer server
  `content.bundle` (no textures); non-zero PPtr fileID → external bundle.
- **64-bit ids** (`path-ids-do-not-survive-f64.md`): cross JSON as strings.
- **Server cost ≠ entity count**; **fake players need PlayerInit** (summarised in §1c).
- **Roslyn over Managed**: exclude `Oxide.References.dll`.
- **Port as product** (`port-as-product.md`): cost of any vanilla-parity port is monthly lockstep
  with Facepunch (force wipe, staging lands early, silent divergence). Tooling must make
  "new build → per-stage blame table" one command. Applies doubly to a server framework.
- Build hygiene: parallel cargo links OOM on this machine (LNK1102 / "paging file too small") —
  use `-j 2`, `debug=0` for heavy workspaces; agents should `cargo check`, not test-link in parallel
  (RustOverlay + acacia memories).

From RustOverlay memory: `combatlog` has no SteamIDs but death echo carries killer SteamID64;
local server makes the user admin (auth-level effects); read server Mono source before declaring a
network channel dead (`triangulation-verdict-reversed.md`).

From acacia memory: `sapling-decisions.md` (user's explicit framework choices, 2026-10-03 — shards +
handler traits outside, bevy_ecs inside, never port GPL code: PocketMine, PowerNukkitX, Pumpkin).
Licence discipline carries over: Facepunch's Assembly-CSharp is proprietary — spec from it,
don't transcribe it into a shipped crate (rust-seed-reversal already treats `RustNative.dll`
redistribution as "an unasked licensing question").

`C:\Users\Hexay\.claude\projects\C--Users-Hexay-rust-server-framework\memory\` exists and is empty.

## 5. The user's apparent skill set

- **Languages:** Rust (advanced; edition 2024, multi-crate sans-IO workspaces, WASM, bevy_ecs,
  tokio, FFI to native DLLs, bit-exact float work), C# (Oxide plugins, Harmony mods, WPF, Roslyn
  analysis, .NET 9), Python (Discord bots at 10k-guild scale, SQLAlchemy/Alembic, HTTP/relay
  backends, ML/RL), TypeScript/Node (vite/WebGL frontends, tooling), Java/Kotlin (Paper plugins,
  RSPS engines, deobfuscation), C (RuneC), Go (dabbling), CUDA (seed brute-force).
- **Domains:**
  - Reverse engineering: ilspycmd on Unity/Mono assemblies, native DLL disassembly via Mono icall
    tables, BDS decompilation, JAR deobfuscation, demo/protocol format RE, Unity asset bundles,
    Minecraft seed/ore reversal (`oreReversal`, `cuda_1` xoroshiro work).
  - Game servers & protocols: Bedrock RakNet/NetherNet/session/auth stacks, a Bedrock server
    framework (sapling), RSPS engines, Minecraft plugins, Rust Oxide plugins + server profiling.
  - Bots at scale: Minecraft Bedrock bot swarms with vanilla fingerprinting, Discord bots, OSRS/
    RSPS bots and RL (`osrs-rl`, `minecraft-rl-1.8.9`, `runescapeml`), Roblox/other trackers.
  - Performance engineering with rigorous method: oracles, controls that must fail, per-callsite
    attribution, bit-exact verification, explicit negative results.
  - Infra: Docker, Dokploy VPS deploys, k8s/GitOps (actively learning), Sentry, MySQL.
  - Security research / bug bounty (`bug_bounty`, `weedhook`, `nuclei-templates`).
- **Working style evident in repos:** decisions tables with "why", research docs with dated
  corrections, 300-line file rule, layered route→service→repo backends, worktree-per-agent,
  "never port GPL", measure before rewriting.

## 6. Implications for the new framework (from the above, not new research)

1. Reuse directly: `rustmap-assets` (bundles/StringPool/prefab ids), `rustmap-format` (`.map`),
   `worldgen` (procedural maps without booting Unity), `svprof` (vanilla-vs-new benchmarks),
   GJK/OBB port + PhysX 4.1 source as physics oracle, the Oxide load-gen plugins as a vanilla
   baseline.
2. Reuse as template: sapling's shard/handler/outbox architecture and acacia-raknet's sans-IO
   design; the Chorus/Valence/Pumpkin lessons in `sapling/research/worlds-and-ecs.md`.
3. The measured performance case is **not** raw managed-code speed: it is (a) zero-cost hook
   dispatch with Oxide-compatible names, (b) unbudgeted algorithms (building collapse BFS,
   occlusion/network fan-out driven by subscriber neighbourhood S(n)), (c) fast boot (minutes,
   GBs today), (d) native PhysX/navmesh cost needs an equivalent, not a removal.
4. Open gap not covered locally: Facepunch's actual client↔server wire protocol
   (`Facepunch.Raknet` framing, `Message` types, `ProtoBuf.*` from `Rust.Data.dll`, EAC encryption
   handshake). Only the demo-file envelope and a few ProtoBuf messages are RE'd so far. Any
   "real client connects" goal also faces EAC — unresearched here.
