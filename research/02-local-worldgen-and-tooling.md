# 02 — Local worldgen port and tooling: what transfers to a Rust-language Rust server

Recon date 2026-10-17. Read-only survey of `C:\Users\Hexay\rust-map-explorer\` (mainly
`rust-seed-reversal/`) and `C:\rust-builds\`. Every claim below comes from a file read this session;
paths are absolute so they can be re-checked.

## TL;DR

- **The port already exists for one subsystem.** `worldgen` (~67k LOC across 498 `.rs` files, no
  runtime deps) rebuilds a world from `(seed, size)` and writes a `.map` that matches the game
  byte for byte on 9 reference worlds (build 25675327, protocol 289). A server framework gets
  **map generation, the `.map` reader/writer (LZ4HC + protobuf), and the Unity/Burst/Mono float
  models** as a working library, not as a research plan.
- **The method transfers more than the code does:** decompile with a pinned decompiler, then diff
  per update, then capture from a live server with a Harmony probe, then score bit-exact offline,
  with a control that must fail. All of it generalises from worldgen to gameplay/netcode. Only the
  oracle changes (packets instead of terrain layers).
- **Asset reading exists.** `viewer/crates/rustmap-assets` reads UnityFS bundles (LZ4/LZ4HC),
  serialized files, type trees, MonoBehaviours (resolving `m_Script` across files), meshes,
  textures and prefab hierarchies. The bake crates use it to pull per-prefab data out of
  `content.bundle`/`assetscenes.bundle`. It is the starting point for a prefab/collider/item loader.
- **Gaps for a server:** there is no decompile of the netcode DLLs (`Facepunch.Network`,
  `Facepunch.Raknet`, `Rust.Data` protobuf), no packet oracle, and no physics beyond a raycast and
  convex cooking. Right now `snapshots/` has only the worldgen closure: 312 types from 3
  assemblies. It does reach `BaseNetworkable`, `BaseEntity` and `BasePlayer` (18k lines) as
  incidental closure members.
- **Native dependencies that remain:** `RustNative.dll` (4 base-layer generators plus simplex
  noise, scoped at ~11.5 KB of distinct math), per-build bake artefacts, and two trace-derived
  tables (stage schedule, monument rules).

---

## 1. `worldgen/` crate

`C:\Users\Hexay\rust-map-explorer\rust-seed-reversal\worldgen\`

### Cargo.toml (facts)

- `edition = "2021"`, `rust-version = "1.99"`, `publish = false`, license "all rights reserved".
- Two bins, both `required-features = ["oracle"]`: `worldgen` (`generate`, `chain`) and
  `worldgen-lab` (investigation/perf, `src/lab/main.rs`).
- **`[dependencies]` is empty.** The only build-dep is `cc` (optional). Features:
  - `oracle` (default): capture scoring. A library-only consumer takes `default-features = false`.
  - `physx`: compiles PhysX 4.1 convex-cooking C++ from a `PHYSX_SRC` checkout.
  - `memprofile`: counting global allocator.
- Release profile: `codegen-units = 1` is load-bearing. Moving the erosion kernels to another
  CGU stops them inlining, measured at 3.5x slower. `debug = "line-tables-only"`. A `fast`
  profile (CGU 16, incremental) gives identical float results.

### build.rs

- Emits `MAPX_SRC_DIR` and `rerun-if-changed=src`, which a binary-freshness check uses
  (`src/oracle/freshness`).
- Turns on test cfgs `traces`, `bakes`, `procobj_replay` and `procobj_water` only when their env
  vars (`MAPX_TRACES`, `MAPX_HEIGHT_MAPS`, …) are set. Otherwise the fixture-backed tests are
  `ignore`d. This is a good pattern for oracle-backed tests in the server repo.
- Under `--features physx` it builds `physx/convex.cpp` plus 35 PhysX 4.1 source files
  (QuickHull, ConvexMeshBuilder, BigConvexData, foundation/windows) into a static lib
  `physxconvex`.

### PhysX: what bindings exist

There are **no general PhysX bindings.** The pieces that do exist:

1. `physx/convex.cpp` (193 lines): a C shim over PhysX 4.1's own `Cooking::cookConvexMesh` path
   (`QuickHullConvexHullLib` → `ConvexMeshBuilder`). It exports the cooked polygon planes so a
   bake can record them instead of reimplementing quickhull. It is used only by
   `worldgen-lab cook-convex` at bake time and never on the generation path.
2. `src/unity/physx/` is pure Rust: `raycast.rs` + `raycast/{triangle,transform}.rs` (PhysX
   `Gu::intersectRayTriangle` with the BV4 midphase semantics and PhysX's own scaled-mesh pose
   composition), `convex.rs` (raycast against cooked convex planes) and `placed.rs` (collider
   records, actor AABB).
3. Result (NATIVE-READING.md "PhysX raycast investigation log"): the mesh raycast is bit-exact on
   19 of 20 captured objects (8098/8155 cells). The last object is a capture-readback artefact.
   Lessons recorded: Unity 6000.3 ships PhysX 4.1, which has public source. `PxVec3::operator/=`
   is a reciprocal-then-multiply. Unity hands PhysX `lossyScale`, not `localScale`. Shipped
   UnityPlayer is fast-math, so emitted arithmetic is not always source arithmetic.

**For a server:** this is a seed for terrain/mesh raycasts. It is not a physics engine (no
broadphase, rigid bodies or character controller). The server-hotspot measurement (§9) says
PhysX queries are the single largest server cost line.

### src module layout (one line each)

| module | role | server reuse |
|---|---|---|
| `math/` (`crt`, `mathx`, `seed`, `simdx`, `ulp`, `introsort`) | UCRT `acosf`/`asinf`/`atan2f` transcriptions, `Unity.Mathematics` as Burst compiles it (SLEEF trig, pairwise `csum`, FTZ), `SeedRandom` + jump, .NET introsort | **direct**: any bit-exact gameplay math |
| `unity/` (`quat`, `matrix`, `obb`, `gjk`, `slerp`, `lookrotation`, `lossyscale`, `mathf`, `vec2`, `physx`) | UnityEngine types as **Mono** evaluates them (f64-wide, narrow on store), native icalls transcribed from UnityPlayer.dll | **direct**: Vector3/Quaternion/Matrix4x4/OBB/GJK |
| `terrain/` | height/splat/biome/topology/water maps, sampling, `native.rs` FFI | **direct**: `TerrainMeta` queries (GetHeight, GetNormal, topology checks) |
| `formats/` (`mapfile`, `json`, `le`, `bake`, `placementmatrix`, `runstate`, `spawns`, `snapshots`) | `.map` reader/writer incl. **exact lz4net LZ4HC encoder** and SilentOrbit protobuf; trace/bake readers | **direct**: map serve/load, `.map` download to clients |
| `prefab/` | `PrefabAttribute` rules: TerrainFilter/Check/Anchor/Placement/Modifier, DecorComponent, EnvironmentVolume, dungeon, monument | partial: spawn rules, env volumes (safe zones, underground) |
| `stagekit/` | pathfinder, placer, terrain carve, water colliders, dungeon/monument helpers | worldgen-only |
| `stages/` | ~40 ported `ProceduralComponent`s (erosion, rivers, roads, rails, powerlines, monuments, dungeons, decor, cliffs, procedural objects, textures) | worldgen-only, but the source of the world state |
| `pipeline/` (`genesis`, `schedule`, `walk`, `emit`, `prefetch`) | stage driver | worldgen-only |
| `runtime/` (`par`, `profile`, `mem`, `report`, `domain`, `degraded`) | thread pool with thread-count-invariant output, profiling, declared-vs-measured memory, `as i32` saturation domain check | **pattern**: determinism-safe parallelism |
| `oracle/` (`bits`, `verify`, `traceaudit`, `freshness`, readers) | `to_bits` equality scorer, capture audit, stale-binary detection | **pattern + code**: the verification core |
| `lab/` | investigation CLIs (layers, erosion, mapfile, monuments, cost, mem, walkreplay, scorestream) | pattern |
| `testkit.rs`, `cli/` | fixture gating, arg/env parsing | pattern |

### How RustNative.dll is used

From `src/terrain/native.rs` and `docs/deploy/NATIVE-PORT-SCOPE.md`:

- Raw `LoadLibraryA`/`GetProcAddress` with no crate (`libRustNative.so` via dlopen on Linux).
  Six symbols are used:
  - `generate_height`, `generate_biome`, `generate_topology`, `generate_splat`: the four base
    layers. Managed side is a one-line `DllImport`.
  - `snoise1_32` (`NativeNoise.Simplex1D`): used by 11 stage files plus 3 CLI tools for path
    widths.
  - `turbulence_32`: decor value noise.
- The DLL imports only KERNEL32 and PSAPI, so it runs out of process with no Unity.
- Native port scope (measured on build 24983602): 4 generators = 136 unwind ranges / 63 KB. Only
  10 distinct math bodies (~11.5 KB) after removing CRT plumbing and 16 clone bodies. All 46
  indirect calls resolve to the IAT, so there is no hidden dispatch. The simplex tables are Ken
  Perlin's public table plus standard gradients, so they can be sourced cleanly.
- **Risk:** UCRT `sinf`/`cosf` have a `cpuid`-selected dual path (flag at `0x180180254`). The
  map could depend on host CPU, and this is untested.
- Proposed `task native:*` tooling (snapshot/diff/closure/disasm/icall/consts) is **not built**.
  Scripts exist in `scripts/native/`: `pemap.py`, `refsites.py`, `readconst.py`, `xrefs.py`,
  `fnscan.py`, `regfind.py`, `findraycast.py`, `solveverts.py`.
- Linux: base generators are bit-exact via the Linux `.so` (`docs/deploy/LINUX-WORKER.md`).
  Placement floats differ by 1–3 ulp Windows/Linux in `prefabs.json`, a host-libm coupling noted
  in NATIVE-READING ("`f32::sin` routes to UCRT on windows-msvc").

### Remaining dependency on game binaries/traces (WORKER-PLAN.md)

| what | status | for a server |
|---|---|---|
| `RustNative.dll` base layers + simplex | FFI, not ported | must ship DLL/.so or port it (~11.5 KB of math, offline oracle) |
| per-prefab bakes (`bakes/<buildid>/`: height maps, path meshes, footprints, env volumes, dungeon parts, path connects) | produced by `tools/*bake` from bundles | bake from the server install at deploy time |
| `assetrules.json` (monument/asset rules) | from a probe capture (`AssetRuleSweep.cs`); bundle route "B" planned, not built | same bundle reader |
| stage schedule (`stages.jsonl`) | per `(build, size)` artefact from a trace | ship per build |
| monument rule tables | trace-derived | ship per build |
| per-seed data | **none**; trace-free `generate` proven on an uncaptured seed (777001@1000) | — |

The constraint stated in WORKER-PLAN §3B also binds a server framework: **"worldgen has no
dependencies and must not acquire one"**. Producers (bakes) couple to it through artefacts and
never through a crate.

---

## 2. `probe/`: the C# Harmony mod (template for a "Harmony bridge")

`C:\Users\Hexay\rust-map-explorer\rust-seed-reversal\probe\` has 35 `.cs` files, ~7.1k LOC.

### Build

- `MapExplorer.WorldProbe.csproj`: SDK-style, **`netstandard2.1`**, `LangVersion latest`,
  `CopyLocalLockFileAssemblies=false`.
- `build/GameAssemblies.props` resolves `RustManagedDir` from `-p:RustManagedDir`, then
  `RUST_MANAGED_DIR`, then `RUST_SERVER_DIR\RustDedicated_Data\Managed`, and fails the build
  loudly if the directory is missing. It references the game's own DLLs with `Private=false`:
  `Assembly-CSharp`, `0Harmony`, **`Rust.Harmony`** (home of `IHarmonyModHooks` /
  `OnHarmonyModLoadedArgs`, not Assembly-CSharp), `Rust.World`, `Rust.Data`, `Rust.Global`,
  `UnityEngine.CoreModule`, `UnityEngine.PhysicsModule`, `Newtonsoft.Json`, `Unity.Collections`,
  `Unity.Mathematics`, `Facepunch.UnityEngine`, `Facepunch.System`.
- Built via `task probe:build`. The output DLL is copied to `<server>/HarmonyMods/`.

### Load and hook

- `WorldProbe : IHarmonyModHooks`. The game's HarmonyLoader instantiates it and calls `OnLoaded`
  **before asset warmup**, and so before worldgen. `OnUnloaded` unpatches and flushes.
- HarmonyLoader loads the assembly **from a byte array**, so `Assembly.Location` is empty. The
  mod directory falls back to `cwd/HarmonyMods`.
- `StagePatches.Run`: reflectively discovers all `ProceduralComponent.Process` overrides (56) and
  patches each one individually, because the base is abstract. It also patches
  `ShouldRun`, `MonumentNode.Process` (seed by-ref) and `ProceduralObject.Process` with
  prefix/postfix. About 15 optional trace modules are each patched inside their own try/catch.
- The game writes `harmony_log.txt` (37 MB in staging; IL dumps of patched methods).
- Hard-won Harmony rules (NATIVE-READING "Patching the game"):
  1. **Never patch a generic method.** Mono shares one body across reference-type
     instantiations.
  2. `AccessTools.Method` throws on overloads, so match parameters by hand.
  3. Isolate every patch so one throw cannot skip the rest.
  4. A reflective field walk must not reach a live `UnityEngine.Object`. Doing so made a stage
     take 312 s instead of 1.8 ms.
  5. Newtonsoft drops `-0f`, so JSON captures are sign-ambiguous at zero. Use binary dumps.
  6. Start the server detached (`Start-Process`).
  7. Flush per stage.
- Launch args (`scripts/capture/probe-run.ps1`): `-batchmode -nographics -logfile …
  +server.identity … +server.seed … +server.worldsize … +server.level "Procedural Map"`. The
  quoted level name is a known trap: split into two tokens it boots a terrain-less server.

### Second Harmony mod: `process-reuse/harness/`

`MapExplorer.Rerun.csproj`, also netstandard2.1, **runs unchanged on Linux Mono**. It provides
`Barrier` (park before stage 0 and wait on a seed file), `StageGate` (`MAPX_STAGES` keep-set via
`ShouldRun`), `WorldReset`, `DestroyGuard` and `WorldHash` (SHA-256 over maps, prefabs and
paths).

### As a bridge template

The probe already shows the full shape: build against the install's Managed DLLs, load at boot,
discover and patch by reflection, observe without perturbing, and dump binary. A "Harmony bridge"
for the server framework (e.g. forwarding hooks or state to a Rust process over a socket) is the
same project with an IPC sink in place of `Trace`. The probe deliberately "opens no sockets",
which is a scope rule, not a capability limit. `C:\Users\Hexay\talos\plugin\` (a separate project,
not surveyed here) is a C# Harmony mod that already links to a Rust WS gateway
(`services/gateway/`). It is the closer precedent for the IPC half.

---

## 3. `process-reuse/`: warm-server experiments

`C:\Users\Hexay\rust-map-explorer\rust-seed-reversal\process-reuse\README.md`

| step | idea | result |
|---|---|---|
| 1 in-process reuse (A/B/A) | re-run worldgen in one process | **not green** after 10 blockers. Stages 0–49 byte-identical; `GenerateDungeonBase` leaks state. Lesson: "clear almost never means destroy" in this codebase |
| 2 CRIU snapshot/restore | checkpoint a warmed server parked at a barrier, restore per seed | **PASS**. 0.93 s restore vs multi-minute warmup, 1.7–2.2 GB image, restored maps byte-identical to cold boots (with controls). Flaky dump on WSL2 (`pagemap-cache` assert) |
| 3 truncation | skip stages via `ShouldRun` | **PASS**. Prefix identical stage for stage. 33% saved @1000, ~44% projected @4500 |

Relevance: this documents a lot of global mutable server state (`World.Serialization`,
`TerrainMeta.Path`, `World.SpawnedPrefabs`, `World.Cached`/cached `.map`, `PrefabAttribute.server`).
A reimplementation needs explicit equivalents of that state. The A/A-then-A/B/A control design
is reusable for any determinism test of a server tick. Note also that some seeds wedge the stock
server (4242@1000 in ocean patrol path generation).

---

## 4. `snapshots/`: decompiled source coverage

`C:\Users\Hexay\rust-map-explorer\rust-seed-reversal\snapshots\`

- `BUILD.txt`: build 25675327, managed dir `C:/rust-builds/staging-25675327/...`, **ilspycmd
  9.0.0.7889**, assemblies `Assembly-CSharp.dll` (10.49 MB), `Rust.Global.dll`, `Rust.World.dll`
  with sha256 each, closure depth 1, **312 closure types**.
- `src/` has full bodies for the closure: 253 top-level entries.
  - Worldgen: all `Generate*`/`Place*` stages, `Terrain*` maps, `World`, `WorldSetup`,
    `WorldSerialization`, `Prefab*`, `Spawn*`, `Monument*`, `Dungeon*`, `EnvironmentVolume*`,
    `PathList`/`PathFinder`, `GamePhysics`, `WaterSystem`/`WaterLevel`.
  - `Rust.Global`: `SeedRandom`, `GJK`, `OBB`, `Simplex`, `Mathx`, `Capsule`, `Triangle`,
    `WorldSpaceGrid`.
  - `Rust.World`: `WorldSerialization`, `TerrainBiome/Splat/Topology`.
- **Incidental gameplay/network coverage**, reached because depth-1 closure follows identifiers:
  - `BasePlayer.cs` (18,085 lines), `BaseEntity.cs` (6,841), `BaseNetworkable.cs` (1,815): these
    use `Network.Net.sv`, `NetWrite`, `ProtoBuf.Entity`, `Network.Visibility.Group`.
  - Also `ConsoleNetwork.cs`, `Client.cs`, `CompanionServer/Server.cs`, `ConVar/*`,
    `NexusServer.cs`, `RelationshipManager.cs`, `NetworkGroupType.cs`, `PointEntity.cs`,
    `OreResourceEntity.cs`, `BaseBoat.cs`, `Elevator.cs`, `StringPool.cs`, `GameManifest.cs`,
    `GameManager.cs`.
- `index/` holds a signature-level index (one line per declaration) of **all** of the 3
  assemblies. `Assembly-CSharp.idx` is 79,211 lines (and is detected as binary, so read it with
  Grep). It already names every entity class's members (`CanUseNetworkCache`,
  `OnNetworkGroupEnter`, `SendNetworkUpdate*`, RPC handlers, …).
- **Not covered at all:** `Facepunch.Network.dll`, `Facepunch.Raknet.dll`, `Rust.Data.dll`
  (protobuf message classes, 2.0 MB), `Facepunch.SteamNetworking`, `Facepunch.Steamworks`,
  `Facepunch.Console`, `Facepunch.Rcon`, `Facepunch.Nexus`, `Rust.Harmony`, `Facepunch.System`.
  The netcode is not in the snapshot.

---

## 5. Decompile/diff-per-update workflow (`scripts/decomp/`, DECOMP-DIFF.md)

Scripts (PowerShell): `snapshot.ps1`, `report.ps1` (diff), `specrot.ps1`, `tagspecs.ps1`,
`regime.ps1`, `common.ps1`, `config.json`. Wrapped as `task decomp:*`.

1. **Confirm the install updated.** steamcmd exits 0 on a failed depot download. Ground truth is
   `buildid`/`StateFlags` in `appmanifest_258550.acf`. There is also a known "Access Denied"
   delta trap from a rotating beta branch, fixed by clearing `InstalledDepots` and running
   `validate`.
2. `decomp:snapshot`: ilspycmd (version **pinned and enforced**, because an upgrade rewrites every
   body) decompiles `config.json.assemblies`. It builds a type inventory, then a closure from
   roots (stage classes parsed from `STAGE-GRAPH.md` plus `extraRoots`) by identifier-token walk
   to `closureDepth`. It writes full bodies for the closure and a signature index for everything
   else. LF-pinned via `.gitattributes`. Two runs on one build must give a zero diff (self-check).
3. `decomp:diff`: index changes (added/removed/re-signatured members across whole assemblies),
   then body diffs inside the closure. Known noise: about 30 renumbered Burst
   `$BurstDirectCall` trampolines per update.
4. `decomp:rot`: every fenced C# quote tagged `<!-- spec: Assembly/Type#Member -->` in the spec
   docs **and in Rust doc comments** (`worldgen/src/**/*.rs`) must still appear verbatim, modulo
   whitespace and local renumbering. If not it is STALE, so a transcription in Rust is
   machine-checked against the new build's C#.
5. `decomp:regime -- Type.Method`: Burst vs Mono at each call site. This decides which float
   model applies.
6. Commit `snapshots/` on its own commit, then decide which captures to redo (`task lockstep`).
7. Archive `Managed/`, `RustNative.dll`, `lib_burst_generated.dll` and `UnityPlayer.dll`
   (~103 MB) per build under `C:\rust-builds\`.

Known blind spots: extension classes (`*Ex`) are invisible to the token closure and must be added
as `extraRoots`. Also not covered: Burst AOT code (the decompile shows the managed fallback) and
native code.

### Extending it to networking/gameplay

The tooling is assembly-agnostic. `config.json` drives everything:

- **Assemblies:** add `Facepunch.Network.dll`, `Facepunch.Raknet.dll`, `Rust.Data.dll`,
  `Facepunch.Console.dll`, `Facepunch.Rcon.dll`, `Facepunch.System.dll`, `Rust.Harmony.dll`,
  `Facepunch.SteamNetworking.dll`, `Facepunch.Steamworks.Win64.dll`. All are small except
  Rust.Data, which is mostly generated protobuf.
- **Roots:** a second root set for the server loop, e.g. `ServerMgr`, `Network.Server`,
  `Network.Message`, `NetRead`/`NetWrite`, `BaseNetworkable`, `BaseEntity`, `BasePlayer`,
  `ConnectionAuth`, `EACServer`, `SaveRestore`, `ItemManager`, `ConVar.*`, `ProtoBuf.*`.
  Better: a separate `config.netcode.json` and `snapshots-netcode/` so worldgen's diff stays quiet.
- **`Rust.Data` protobuf → `.proto`/Rust codegen.** The SilentOrbit-generated classes
  (`ProtoBuf.Entity`, `BaseNetworkable`, `BasePlayer`, …) have deterministic
  `Serialize`/`Deserialize` bodies. A script can emit a schema per build and diff it monthly. This
  is the netcode analogue of `snapshots/index/`. `worldgen/src/formats/mapfile/proto.rs` is
  already a hand-written SilentOrbit-compatible encoder, and `server-profiling/src/demo.rs`
  already decodes `ProtoBuf.Entity` field 1/3 from demos.
- **Spec rot for packets:** tag the C# for each message's (de)serializer in the Rust port's doc
  comments. `decomp:rot` then flags any packet layout change on day 0 with no game run.
- **Protocol constants:** each build archive records the protocol (`287-24253458/BUILD.txt`:
  "save 287, network 2632"). Track network protocol per build alongside the index.

---

## 6. Bit-exact verification against a live oracle (the method)

Source: `docs/guides/BIT-EXACT-METHOD.md`, `docs/spec/NATIVE-READING.md`, root README.

1. **Read before searching.** For managed code use `ilspycmd -t Type`. For native icalls, walk
   UnityPlayer.dll's parallel `names[]`/`funcs[]` arrays (3972 entries), cross-check neighbours,
   then disassemble. For Burst with hashed exports, find the function by fingerprinting its
   constants, with a control constant that must be absent. For PhysX, read the public 4.1
   source, then check the binary.
2. **Make the oracle answer, then verify offline.** Prefer designed inputs with asserted branch
   coverage over recorded ones.
3. **Check the oracle is an oracle.** Oracle and input must come from one run. Score with
   `to_bits` (`oracle/bits.rs::Same`), not `==`. Watch for readbacks that are decompositions
   (`lossyScale`, `barycentricCoordinate`).
4. **Size the residual before naming a cause** (ulp vs structural). Saturation of a spelling
   search means stop and disassemble.
5. **Controls:** `task chain:control` poisons input and expects failure. A/A before A/B/A. "A
   scorer that never fails proves nothing."
6. **Four precision regimes** (all load-bearing; a server's gameplay math will hit the same ones):
   - Burst `FloatMode.Deterministic`: f32, SLEEF trig, FTZ, pairwise `csum`.
   - Mono managed: evaluates f64-wide, narrows at a float local/field/param/return.
   - Native Unity C++: true f32, with house-style add orders (y-term first in dots) and divide vs
     reciprocal split by function.
   - C++ `cosf`/`sinf`: host libm, not correctly rounded.
7. Gate: `task gate` runs tests, clippy, golden, mapcheck and verify:all.

**Transfer to a server:** bit-exactness matters wherever the client re-simulates or validates
what the server computes:
- terrain height/normal sampling (client-side prediction and placement);
- building placement and socket checks (`OBB`, `GJK`, `TerrainCheck`);
- spawn/decor positions, which must match the client's `.map`;
- deterministic RNG (`SeedRandom`);
- quantisation (`BitUtility.Float2Short` has two regimes).

For netcode the oracle becomes the live server's own packets/protobufs. Capture them with a
Harmony probe on `Network.Server` send/receive (or from client `.dem` demos, which
`server-profiling/src/demo.rs` already parses) and diff the Rust server's bytes per message.

---

## 7. `tools/` bake crates and `rustmap-assets`

### Bake crates

`C:\Users\Hexay\rust-map-explorer\rust-seed-reversal\tools\{prefabbake,placementbake}\`

- Standalone crates with an empty `[workspace]`, each depending on `rustmap-assets` by an
  **absolute path** (`C:/Users/Hexay/rust-map-explorer/viewer/crates/rustmap-assets`). The path is
  deliberate: it is worktree-safe.
- `prefabbake` (`main.rs`, `ordered.rs`): env-volume library (689 prefabs, 5116 volumes), dungeon
  library (`DungeonVolume`, `DungeonGridLink`), path-connect library (`TerrainPathConnect`) and
  path-mesh templates. It synthesises the `EnvironmentVolume`s that `EnvironmentVolumeTrigger.Awake`
  adds at runtime. Ordered compose-from-root traversal; validated against captures.
- `placementbake`: per-prefab height maps / footprints (PLACEMENT-BAKE.md).
- Recorded traps: exclude the scene-root Transform. `activeInHierarchy` separates templates from
  placements. Never key by name. Rule components live in `assetscenes.bundle`. Abstract base
  classes (`TerrainModifier` has 9 concrete subclasses), so take the class list from data and
  never from the decompile.

### `rustmap-assets` (the "rustmaps-viewer" crate)

It is **on disk at `C:\Users\Hexay\rust-map-explorer\viewer\crates\rustmap-assets\`**; the
README's GitHub name is `Hexay/rustmaps-viewer`. 25 modules, ~4.3k LOC in `src/*.rs` plus 14 bins.

- `unityfs.rs`: UnityFS bundle reader. Header notes Unity 6000.3.15 and LZ4HC blocks. Codecs are
  `flags & 0x3f`; unsupported codecs error out (LZMA is not handled, which is fine for Rust's
  shipped bundles).
- `serialized.rs`: SerializedFile object table, type table with `class_id` and script type
  index (class 114 = MonoBehaviour).
- `typetree.rs`: type-tree reader with Unity's common-string table, so **MonoBehaviour fields are
  read by the shipped type tree**, not hand layouts.
- `object.rs`: generic `Value` tree (`get`, `path`, `as_pptr`, `as_asset_ref`, arrays, bytes).
- `prefab.rs`: GameObject/Component/Transform hierarchy index, PPtr resolution.
- `mesh.rs`, `vertex.rs`, `texture.rs`, `bc1.rs`, `material.rs`, `image.rs`.
- `manifest.rs` (GameManifest), `stringpool.rs` (prefab id ↔ path, the `StringPool` the netcode
  uses for `prefabID`), `spawngroup.rs`, `lootclass.rs`/`lootmap.rs` (monument loot), `cache.rs`,
  `corpus.rs`, `bake.rs`.
- Bins: `assets`, `paths`, `scenes`, `dumpobj`, `extract`, `stringpool`, `manifest`, `terraintex`,
  `bake`, `detail`, `interiors`, `texbake`, `collidertri` (collider triangle export), `lootmap`.
- Deps: `lz4_flex`, `texture2ddecoder`, sibling `rustmap-format` / `rustmap-spawn`.

**Answer: yes, it reads Unity asset bundles and prefabs**, including MonoBehaviour script data via
type trees, cross-file PPtrs, meshes and collider triangles. For a server this is the base of a
prefab registry (StringPool ids, GameManifest), collider extraction for physics, item definitions,
loot tables and spawn groups. `Bundles/items/*.json` in the install also carries item data as
plain JSON.

---

## 8. `C:\rust-builds\`

| dir | contents | runnable? |
|---|---|---|
| `24983602/` | `Managed/` (251), `Plugins-x86_64/{RustNative,lib_burst_generated}.dll`, `UnityPlayer.dll`, acf | no (binaries only) |
| `287-24253458/` | same + `BUILD.txt`: buildid 24253458, 2026-07-28, **save 287, network 2632**, `last-month` branch; every early trace and NATIVE-READING's addresses target it | no |
| `288-25129933/` | same shape + `BUILD.txt` | no |
| `staging-25675327/` | **full runnable dedicated server**: `RustDedicated.exe`, `RustDedicated_Data/`, `Bundles/` (`shared/{assetscenes,content,monuments,items.preload,skinnables.preload}.bundle`, `maps/maps.bundle`, `items/*.json`, `AssetSceneManifest.json`), `HarmonyMods/MapExplorer.WorldProbe.dll` + `mapx-trace/`, `harmony_log.txt` (37 MB), `server/mapx-<size>-<seed>-<ts>/` identities (19 runs incl. empty `Log.EAC.txt`), `steamapps/` | **yes**, the current target build |

There is also the live steamcmd install `C:\steamcmd\steamapps\common\rust_dedicated\`, which
updates in place, with `HarmonyMods/` (parked probe, `talos/`, `RustOverlay.Calib.dll`) and a
dozen `mapx-*.log`. `C:\rustserver` (the Oxide install used by plugin-compat research) **no longer
exists**.

### staging-25675327 `Managed/` (256 DLLs), grouped

- **Game:** `Assembly-CSharp`, `Assembly-CSharp-firstpass`, `Rust.Global`, `Rust.World`,
  `Rust.Data` (2.0 MB, protobuf), `Rust.Harmony` (15 KB, mod loader), `Rust.Clans`,
  `Rust.Clans.Local`, `Rust.Friends`, `Rust.Demo`, `Rust.FileSystem`, `Rust.Localization`,
  `Rust.Platform`, `Rust.Platform.Common`, `Rust.Platform.Steam`, `Rust.Workshop`, `Rust.UI*`,
  `Rust.RenderPipeline*`, `Rust.Fbx`, `NewAssembly`.
- **Networking/backend (Facepunch):** `Facepunch.Network` (110 KB), `Facepunch.Raknet` (22 KB,
  managed wrapper over native `RakNet.dll`), `Facepunch.SteamNetworking` (20 KB),
  `Facepunch.Steamworks.Win64` (588 KB), `Facepunch.Nexus` (132 KB, cross-server), `Facepunch.Rcon`
  (19 KB), `Facepunch.Console` (31 KB), `Facepunch.Ping`, `Facepunch.Sqlite` (20 KB, save DB),
  `Facepunch.System` (88 KB), `Facepunch.UnityEngine` (135 KB), `Facepunch.Unity`, `Facepunch.Input`,
  `Facepunch.Skeleton`, `Facepunch.BurstCloth`, `Facepunch.Flexbox`, `Facepunch.GoogleSheets`,
  `Facepunch.UnwrapBaker.Settings`.
- **Modding:** `0Harmony` (2.2 MB, HarmonyX/Lib.Harmony), `Mono.Cecil*`,
  `Microsoft.CodeAnalysis(.CSharp)` (Roslyn ships in the server).
- **Serialization/compression:** `Newtonsoft.Json`, `System.Text.Json`, `LZ4`, `LZ4pn`,
  `Ionic.Zip.Reduced`, `BoomlagoonJSON`, `ZString`.
- **Web/cloud:** `websocket-sharp` (web RCON), `Fleck` (WS server, likely Rust+ companion), `Azure.*`,
  `Microsoft.Identity*`, `DnsClient`, `BouncyCastle.Cryptography`, `Discord.Sdk`, `Cronos`,
  `TimeZoneConverter`.
- **Unity:** about 100 `UnityEngine.*Module` files (incl. `PhysicsModule`,
  `PhysicsBackendPhysXModule`, `TerrainPhysicsModule`, `AIModule`, `AssetBundleModule`),
  `Unity.Burst*`, `Unity.Collections*`, `Unity.Mathematics`, `Unity.AI.Navigation`, `Unity.Splines`,
  render pipeline, TextMeshPro, InputSystem, etc.
- **Third-party UI/media (client-side leftovers):** glTFast, Autodesk.Fbx, Coffee.UIParticle,
  DryWetMidi, MP3Sharp, UniTask, etc.
- **BCL:** `mscorlib`, `netstandard`, `System.*`, `I18N.*`.
- **EasyAntiCheat:** **no managed EAC DLL.** The EAC server integration now runs through the
  **Epic Online Services SDK** (`EOSSDK-Win64-Shipping.dll`, 19.5 MB native). Per-identity
  `Log.EAC.txt` files exist but are empty for these offline runs.

### staging-25675327 `Plugins/x86_64/` native DLLs

`RakNet.dll` (300 KB, transport), `steam_api64.dll`, `EOSSDK-Win64-Shipping.dll` (EOS/EAC),
`libsodium.dll` (crypto, likely packet encryption), `RustNative.dll` (1.72 MB, terrain + noise),
`lib_burst_generated.dll` (1.08 MB, Burst AOT), `sqlite3.dll`, `ServerProfiler.Core.dll` (61 KB,
`-enableProfiler`), `Renderer.dll`, `discord_partner_sdk.dll`, `msvcp140`/`vcruntime140(_1)`,
plus client-ish leftovers (`nvngx_dlss`, `GfxPluginDLSSNative`, `GfxPluginNVIDIAReflex`,
`CChromaEditorLibrary64`, `MidiJackPlugin`, `xaudio2_9redist`).

Implication: wire compatibility means RakNet (or Steam Networking) framing, libsodium crypto and
the EOS EAC handshake, plus SilentOrbit protobuf bodies from `Rust.Data`. Archived builds keep only
two plugin DLLs, so `RakNet.dll`/`libsodium.dll` should be added to the per-build archive list if
netcode work starts.

---

## 9. `viewer/`, `rustplus-desktop/` and adjacent

- **`viewer/`** (`C:\Users\Hexay\rust-map-explorer\viewer\`) is the user's own web `.map` viewer:
  a Cargo workspace (`rustmap-format` `.map` parser with LZ4 stream and protobuf, `rustmap-assets`
  bundle reader, `rustmap-spawn` offline spawn-field, `rustmap-wasm` bindings) plus a vite/TS
  WebGL frontend (2D/3D, Playwright tests). `docs/spawn-census.md` ("every runtime system that
  places things") and `docs/spawn-field.md` are directly relevant to server spawn populations.
- **`rustplus-desktop/`** is a **third-party** WPF app (Pronwan, open source, `RustPlusDesk.sln`).
  It is a Rust+ Companion API client (pairing, smart devices, map markers). Reuse is reference
  only: it is the client side of the companion protocol that `CompanionServer/Server.cs`
  implements, useful as a test client for a reimplemented companion endpoint.
- **`server-profiling/`** (not in the brief, but relevant): `svprof`, a Rust CLI with a web-RCON
  client (`rcon.rs`), Perfetto trace aggregation, and a **client `.dem` demo reader** (`demo.rs`:
  framing from `Rust.Demo.dll`, message ids −140, `ProtoBuf.Entity` decoding, entity/RPC/position
  stats). Oxide load plugins (`WorldSim*`, `BuildSim`, `ProfSweep`).
- **`research/` findings to carry forward:**
  - `2026-09-01-plugin-compat-surface.md`: 203 top uMod plugins reference 5,174 game/Unity/Oxide
    symbols (est. ~8,800 for the whole ecosystem). 50% of plugins need 3,429 symbols to bind.
    Only 6.4% use reflection/Harmony.
  - `2026-09-02-server-hotspots.md`: cost tracks *active* entities, not count. The largest line is
    native PhysX raycasts. Allocation is ~1.4 KB/10 frames. Turrets cost about 2.2 µs/turret/frame.
    The recorded verdict: "the case for porting hot subsystems to Rust is weak", and better
    spatial indexing is the bigger win. A Rust-language server's pitch therefore has to be
    architecture (threading, spatial index, no Unity main-thread), not "no GC".
  - `2026-09-02-load-simulator.md`: synthetic load with self-verification of activation.
- Other on-disk Rust-game projects outside this brief, worth their own recon:
  - `C:\Users\Hexay\talos\`: server platform with a C# Harmony plugin, protobuf wire contract
    (`proto/`) and a Rust WS gateway.
  - `C:\Users\Hexay\RustOverlay\`
  - `C:\Users\Hexay\weedhook\rustmaps\`
  - `C:\Users\Hexay\rconSpoof\`
  - `C:\Users\Hexay\udp\`
  - `C:\Users\Hexay\RustbotRecode\`

---

## 10. What transfers directly to a Rust-language Rust-game server

### Code (lift as crates)

| asset | location | use in server |
|---|---|---|
| world generation, `(seed,size)` → world | `worldgen` lib, `default-features=false` | server boots its own world, no Unity |
| `.map` read/write, byte-exact LZ4HC + protobuf | `worldgen/src/formats/mapfile/`, `viewer/crates/rustmap-format` | load custom maps, serve the map to clients, save |
| Unity math in Mono/Burst/native regimes | `worldgen/src/{math,unity}/` | gameplay math that must agree with the client |
| `SeedRandom`, simplex/noise, GJK, OBB | `math/seed`, `unity/gjk`, `unity/obb` | placement, building, spawns |
| terrain queries (height/normal/topology/splat/biome/water) | `worldgen/src/terrain/` | movement validation, spawn filters, building checks |
| PrefabAttribute rules + env volumes | `worldgen/src/prefab/` | spawn filters, safe zones, underground/building-blocked volumes |
| mesh raycast (PhysX-exact) + convex planes | `worldgen/src/unity/physx/` | first terrain/static-mesh raycasts |
| deterministic thread pool | `worldgen/src/runtime/par` | parallel tick work with stable output |
| bundle/prefab/typetree/mesh/StringPool reader | `viewer/crates/rustmap-assets` | prefab registry, colliders, items, loot, spawn groups |
| spawn field | `viewer/crates/rustmap-spawn` | population spawning |
| web RCON client, demo reader, perf trace aggregation | `server-profiling/src/` | RCON test client, packet/entity oracle from demos, benchmarking vs vanilla |

### Tooling (extend)

- `scripts/decomp/*`: point at netcode assemblies. Pinned ilspycmd, index plus closure plus
  spec-rot over Rust doc comments.
- `scripts/native/*`: PE mapping, xrefs, constant reading. Needed for `RakNet.dll`/`libsodium`
  usage and for the remaining `RustNative` port.
- `probe/` build system plus Harmony patterns, giving a live-server oracle and bridge.
- `process-reuse/harness`: `Barrier`/`StageGate`/`WorldHash`, giving deterministic checkpoints and
  hashes of server state.
- Taskfile + gate pattern (`task gate`), and build.rs env-gated fixture tests.
- `C:\rust-builds\` per-build archive discipline plus `BUILD.txt` (buildid, protocol, hashes).

### Knowledge (read before designing)

- NATIVE-READING.md: how to read icalls, Burst and PhysX out of the shipped binaries.
- BIT-EXACT-METHOD.md: oracle hygiene, controls, residual sizing.
- DECOMP-DIFF.md: monthly update runbook, steamcmd traps.
- process-reuse README: catalogue of hidden global server state.
- plugin-compat-surface and server-hotspots: sizing the Oxide-compat problem and where server
  time actually goes.

### What does NOT exist yet (gaps for the framework)

1. Any decompile, spec or oracle for the network protocol: RakNet framing, message ids, encryption,
   auth/Steam ticket, the EOS EAC handshake, entity snapshot and `NetworkPositionTick`.
2. Physics: broadphase, character movement, rigid bodies, `CheckSphere`/`OverlapSphere`.
3. Gameplay systems: items, crafting, building stability, decay, AI/navmesh, save format
   (`Facepunch.Sqlite`, `SaveRestore`).
4. A clean-room position. NATIVE-PORT-SCOPE §3 notes that a transcription from disassembly is not
   clean-room and that EULA reverse-engineering clauses are unsettled. Snapshots are Facepunch's
   code and are not redistributable. Any public framework needs a policy here.

## 11. Recommended first moves (if this direction is taken)

1. Clone `scripts/decomp` config into a `netcode` profile: add the Facepunch.Network / Raknet /
   Rust.Data / Console / Rcon / Steamworks assemblies, and roots `Network.*`, `ServerMgr`,
   `BaseNetworkable`, `ConnectionAuth`. Commit the snapshot for 25675327.
2. Generate a per-build protobuf schema from `Rust.Data` and diff it like `snapshots/index`.
3. Write a "NetProbe" Harmony mod from the `probe/` template that logs raw send/receive bytes plus
   message type per connection to binary files. That is the packet oracle.
4. Consume `worldgen` as a dependency-free library (`default-features=false`) for world boot, and
   `rustmap-assets` (artefact boundary, not a crate dependency, per WORKER-PLAN §3B) for the
   prefab registry.
5. Settle the `RustNative` question early: either ship the DLL/.so per build or port the simplex
   family first (step 4 of NATIVE-PORT-SCOPE, ~700 bytes, offline oracle).
