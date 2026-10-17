# 06 — Rust (game) server modding landscape and Rust-language interop

Web research, 2026-10-17. Confidence tags: **[V]** confirmed from a cited source, **[I]** inference or
general platform knowledge not specific to RustDedicated, **[?]** not verified, check before relying on it.

---

## 0. Bottom line

- RustDedicated is a **Unity Mono (JIT) process** [V-indirect, see §2]. Harmony, P/Invoke and
  runtime IL patching all work, and that is the whole basis of Oxide, Carbon and vanilla HarmonyMods.
- Calling a Rust `cdylib` from a Harmony mod is a well-trodden path (csbindgen, interoptopus,
  hand-written `extern "C"`). A blittable call costs roughly 10–50 ns, so per-call overhead is not
  the problem. The problems are **data marshalling across the boundary**, **Unity APIs only working
  on the main thread**, and **a native fault killing the whole server**.
- **Precedent exists:** Carbon's Mono profiler is "written in Rust" and runs inside RustDedicated,
  including a standalone build for vanilla or Oxide servers [V]. Native Rust inside this exact process
  is already shipping.
- Facepunch is moving hot paths to **Burst jobs/worker threads** themselves (player update jobs,
  occlusion, multithreaded navmesh) [V]. A native-Rust framework competes with that trend, so it
  should target what Facepunch hasn't already parallelised.
- Realistic offload targets are **pure compute over snapshot data**: pathfinding or flow-fields,
  stability graph solves, visibility and occlusion candidate culling, spatial indexing, compression
  and serialization of custom payloads, plugin logic over copied state. **Not** offloadable: anything
  that touches `UnityEngine.Object`, PhysX scene queries (except through Unity's batch command APIs),
  Transform hierarchy, or the network send path (RakNet is behind Facepunch's C# wrapper).

---

## 1. Modding landscape

### 1.1 Oxide / uMod
- **Hook injection is static IL patching.** Oxide.Patcher is "an IL patcher for use with adding Oxide
  support to .NET games". Hooks are defined in a `.opj` project file and injected at a chosen IL
  instruction index in `Assembly-CSharp.dll` [V].
  - https://oxidemod.org/threads/tutorial-for-oxide-patcher.18030/
  - https://umod.org/community/rust/22442-how-is-the-opj-file-created-and-updated
- Hooks are maintained per Rust update. Most survive, and broken ones get flagged for manual
  re-targeting [V] (same uMod thread).
- Every Facepunch update overwrites the patched DLLs, so Oxide must be reinstalled after each update
  [V] https://xgamingserver.com/blog/rust-built-different-update-server-admins/
- **Plugin compilation:** a separate `Oxide.Compiler` process, Roslyn-based and incremental, downloaded
  from a CDN, which compiles `.cs` plugins on demand [V].
  - https://umod.org/community/rust/47651-roslyn-compiler
  - https://umod.org/community/rust/9058-error-while-compiling-compiler-version-was-closed-unexpectedly?page=2
- **Cost model:** every injected hook calls `Interface.CallHook(name, object[] args)`, which dispatches
  by string to all plugins. That means boxing and an `object[]` allocation per call even when no plugin
  listens [I, well-known Oxide design; verify against `Oxide.Core` source]. This is the main overhead
  Carbon advertises against.
- Facepunch wiki page: https://wiki.facepunch.com/rust/Oxide

### 1.2 Carbon (CarbonCommunity/Carbon, GPL-3.0)
- Repo: https://github.com/CarbonCommunity/Carbon (older: https://github.com/Carbon-Modding/Carbon.Core)
- **Hooks are Harmony runtime patches, not static IL rewriting.** Packages include `Carbon.Hooks.Base`,
  `Community` and `Oxide`, and a generator builds patches automatically from Oxide `.opj` files [V].
- **Dynamic hooks** are patched in only when a loaded plugin subscribes: "instead of having over 800
  hooks invoking that aren't being used" [V].
  - https://wiki.facepunch.com/rust/Carbon
  - https://codefling.com/forums/topic/1066-introducing-carbon-a-high-performance-mod-framework/
- `Carbon.Startup` does in-memory patching and "publicizing" of Rust assemblies, so internals become
  public to plugins. A Preloader handles self-update [V] (GitHub README).
- **Oxide compatibility:** same folder layout, data migration, and ~99% plugin compatibility per
  community reports [V-community]. https://supercraft.host/wiki/rust/carbon_vs_oxide/
- **Performance claims:** "Harmony micro-optimizations to reduce CPU overhead and memory allocations",
  plus dynamic hooks [V-marketing; no published benchmark found]. Claims to be on Harmony 2 transpilers.
- **Mono profiler is native Rust:** "A high-speed, lightweight Mono profiler written in Rust, designed
  to profile game assemblies, Carbon, plugins, modules & extensions". Config lives in
  `carbon/config.profiler.json`. A standalone build runs on vanilla and Oxide servers, exports
  JSON/CSV/Proto, and tracks allocations since about May 2024. The docs warn the Timings flag "will
  significantly affect performance" [V].
  - https://carbonmod.gg/devs/features/mono-profiler
  - https://codefling.com/forums/topic/1428-sneak-peek-native-mono-profiling-with-carbon/
  - This is almost certainly built on Mono's native profiler API (`mono_profiler_*` callbacks), which
    is a strong precedent for Rust code attaching to RustDedicated's embedded Mono [I].

### 1.3 Vanilla HarmonyMods (built into RustDedicated)
- Every server ships with Harmony. Put a `.dll` in `<server root>/HarmonyMods/`, run
  `harmony.load <name>` / `harmony.unload <name>`, and the mod persists across restarts [V].
  - https://physgun.com/help/game-hosting/rust/how-to-load-harmony-mods-on-rust-server
  - https://shockbyte.com/en-gb/help/knowledgebase/articles/how-to-install-harmony-mods-on-your-rust-server
- Facepunch changelist 2024-05-02 ("Meta Madness"): **"Upgraded to Harmony 2"** [V].
  https://rust.facepunch.com/changelist/3981
- Mod entry interface: the community calls it `IHarmonyModHooks` (OnLoaded/OnUnloaded) [?]. Not found
  in fetched docs, so verify by decompiling `Assembly-CSharp`/`Rust.Harmony.dll` from a current server.
- Initial vanilla HarmonyMods support is commonly dated to about 2021 [?]. I found no primary source.
- **Harmony edge cases that matter here** [V] (https://harmony.pardeike.net/articles/patching-edgecases.html):
  - Methods the JIT inlines cannot be patched. Patch further up the call chain.
  - Generic methods share code across reference types.
  - `extern` methods (Unity icalls) can only be replaced by a transpiler.
  - Static constructors are triggered by reflection before the patch lands.
  - Mono rejects some IL shapes, such as dead code after a throw.

### 1.4 Implication for "framework v0"
A Harmony mod in `HarmonyMods/` is the lowest-friction delivery route: no patcher, no Oxide, and it
survives Rust updates as long as the patched signatures stay the same. Carbon has already proven the
Harmony plus dynamic-hook model at scale. The differentiator would be **typed, allocation-free hook
dispatch** and **native (Rust-language) handlers**, not Harmony itself.

---

## 2. Mono or IL2CPP?

| Side | Backend | Evidence |
|---|---|---|
| **Server (RustDedicated)** | **Mono (MonoBleedingEdge JIT)** | Ships `RustDedicated_Data/Managed/*.dll` (incl. `Assembly-CSharp.dll`) and `RustDedicated_Data/MonoBleedingEdge/etc` [V] (https://umod.org/community/rust/24288-mono-directory-and-files-missing). Oxide's IL patching and Carbon's runtime Harmony patching only work under a JIT/IL runtime [V-indirect]. HarmonyMods is a first-party feature [V]. |
| **Client** | **IL2CPP** | "the client side is IL2CPP, which is not MSIL and cannot be modified the way Oxide works", plus EAC [V] https://umod.org/community/general-support/33905-client-side-modding. Exact switch date not found [?]. |

- **Unity version:** the June 2026 "Built Different" update moved Rust to **Unity 6** [V-third-party]
  https://xgamingserver.com/blog/rust-built-different-update-server-admins/. I found no report that the
  server's backend changed with it, and Oxide and Carbon still work, so the server is still Mono [I].
- **Risk to note:** if Facepunch ever moves the server to IL2CPP, Harmony and every runtime-patching
  framework die, and native code would have to be loaded through other means. Nothing indicates this
  is planned [?].

**Implications of Mono:**
- Harmony works (MonoMod detours on JIT'd code).
- P/Invoke works. `DllImport` resolves through the platform loader:
  - Linux uses `dlopen`, which does **not** search the library's own directory for dependencies. Use
    `-Wl,-rpath=$ORIGIN` or `LD_LIBRARY_PATH` [V].
    https://docs.unity3d.com/2022.3/Documentation/Manual/PluginsForDesktop.html
  - The safest option is to resolve the full path yourself (see §3.5).
- **C# 9 function pointers** (`delegate* unmanaged[Cdecl]`) are supported by Unity, but *extensible*
  calling conventions are not [V].
  https://docs-alpha.unity3d.com/ja/2021.2/Manual/CSharpCompiler.html
  Whether Facepunch's own compiler or your mod's build exposes C# 9 is your choice. Mods are compiled
  outside Unity, so target `netstandard2.1`/`net48` with `LangVersion` 9+ [I].
- `[DisableRuntimeMarshalling]`, `LibraryImport` source generators and `NativeLibrary` are .NET 5–7+
  APIs and are **not available on Unity Mono** [I]. Use blittable signatures and manual
  `dlopen`/`LoadLibrary`.
- Mono's JIT is weaker than CoreCLR RyuJIT: no tiered PGO, weaker vectorisation. That is a genuine
  argument for moving tight numeric loops into native code [I].
- **Burst is present on the server.** Facepunch uses "Burst and parallel job execution" server-side [V]
  (see §4). Burst officially supports loading **extra Burst-compiled mod libraries** via
  `BurstRuntime.LoadAdditionalLibrary`. It needs the matching Unity Editor version to compile them [V].
  https://docs.unity3d.com/Packages/com.unity.burst@1.8/manual/modding-support.html
  Precedent: BurstsOfRain for Risk of Rain 2,
  https://thunderstore.io/c/riskofrain2/p/RiskofThunder/BurstsOfRain/v/0.1.0/.
  **This is the main C#-native alternative to Rust-language native code and should be benchmarked
  against it.**

---

## 3. Calling Rust-language code from Mono/C#

### 3.1 Binding generators

| Tool | Model | Unity/Mono fit | Notes |
|---|---|---|---|
| **csbindgen** (Cysharp) https://github.com/Cysharp/csbindgen | Generates C# `DllImport` from Rust `extern "C"` | Explicit Unity mode: `csharp_use_function_pointer(false)` emits `[UnmanagedFunctionPointer]` delegates for `[MonoPInvokeCallback]` | Cdecl by default. Maps primitives and `#[repr(C)]` structs blittably. Strings go through `ByteBuffer`. "Memory allocated in Rust must release in Rust". Production users: YetAnotherHttpHandler, NativeCompressions, MagicPhysX (PhysX 5 bindings) [V] |
| **interoptopus** https://github.com/ralfbiedert/interoptopus | Annotated Rust API (services, callbacks, slices, patterns) → C#, C, Python | C# is a "Tier 1 target". Unity is not documented on the fetched page [?] | "plain calls are near-zero overhead (1-10ns)" [V]. Generated C# may use APIs that Mono lacks, so test it [I] |
| **uniffi + uniffi-bindgen-cs** (NordSecurity) https://github.com/NordSecurity/uniffi-bindgen-cs | Mozilla UniFFI, serialises args through RustBuffer | Supports .NET Framework 4.8 config [V] | Ergonomic but **serialisation per call**, so wrong for hot paths [I] |
| Hand-written `#[no_mangle] extern "C"` + `DllImport` | — | Works everywhere | Production example: Resolution Games' *Ultimechs* runs Rust gameplay and netcode under Unity Mono/Quest [V] https://resolutiongames.com/blog/calling-rust-from-c-in-unity |

**Recommendation:** csbindgen for the raw layer (it has Unity awareness and Cysharp ships it in
production), with a thin hand-written C# facade on top. Avoid UniFFI on hot paths.

### 3.2 Per-call overhead
- interoptopus: "plain calls are near-zero overhead (1-10ns)" on .NET [V].
- Older CLR data: P/Invoke costs about 6× a managed call with security checks suppressed and 27–30×
  with them [V].
  https://learn.microsoft.com/en-us/archive/msdn-magazine/2008/may/clr-inside-out-measure-early-and-often-for-performance-part-2
  Use `[SuppressUnmanagedCodeSecurity]`. Mono mostly ignores CAS, but it does no harm [I].
- Measured examples: about 46 ns for a simple P/Invoke on .NET/Windows, and about 80 ns for a native
  callback on Mono/Linux [V-secondary] (handmade.network thread via search,
  https://handmade.network/forums/t/2265/p/11468).
- **Budget rule of thumb [I]:**
  - Assume about 20–100 ns per transition on Unity Mono.
  - At a 30–60 FPS server tick (16–33 ms), 10k crossings per tick costs ≤1 ms.
  - **Batch:** one call per system per tick over a pinned array of structs, not one call per entity.

### 3.3 Data across the boundary
- Use blittable `[StructLayout(Sequential)]` ↔ `#[repr(C)]` only. Avoid `bool` (marshals as 4 bytes
  by default; csbindgen emits `MarshalAs(U1)`), `string`, `class` and `object[]`.
- **Pinning:**
  - `fixed` gives zero-cost pinning for the duration of the call.
  - `GCHandle.Alloc(Pinned)` is for buffers the native side keeps. Long-lived pins fragment Mono's
    heap, so prefer **native-owned buffers** (allocate in Rust, expose a pointer, write from C# through
    `Span<T>`/`unsafe`) [I].
- **Unity Mono GC:** Unity's Mono uses the Boehm conservative GC, optionally incremental. It is
  non-moving [I], so pinning is cheap, but allocation churn is what hurts server tick time. The server
  exposes `gc.incremental` / `gc.buffer` launch flags, e.g. `-gc.incremental true -gc.buffer 2048`
  [V-secondary] (low.ms settings guide, https://www.low.ms/knowledgebase/rust-server-settings-guide).
  Moving per-tick scratch data into Rust-owned memory removes GC pressure entirely, which is arguably
  a bigger win than raw compute speed.
- **Unity Native Containers:** `NativeArray<T>` exposes `GetUnsafePtr()` (Unity.Collections.LowLevel).
  You can pass Unity job and Burst buffers straight to Rust with zero copies [I].

### 3.4 Callbacks and threads
- Rust → C# callbacks must be **static** methods tagged `[MonoPInvokeCallback]`. Keep the delegate
  alive (store it in a static field) or the GC collects it [V]
  https://forum.unity.com/threads/monopinvokecallback-in-unity.132510/
- **A thread created by Rust (rayon, tokio, std::thread) must not call managed code** unless it has
  been attached with `mono_thread_attach` [V]
  https://github.com/mono/mono/blob/monotouch-1-3/web/embedded-api.
  - Design rule: **native worker threads never call back into C#.** Results go into a lock-free queue
    or double buffer that C# drains on the main thread.
- Mono on Linux uses POSIX signals for GC stop-the-world and for converting null dereferences into
  NullReferenceException. Native code that installs its own SIGSEGV handler, or blocks signals on its
  threads, can conflict [I]. Don't install signal handlers, and leave Rust's default stack-overflow
  guard alone (it chains to the previous handler).

### 3.5 Library loading and hot reload
- A `DllImport`'d library is **never unloaded** by Unity/Mono [V].
  https://www.forrestthewoods.com/blog/how-to-reload-native-plugins-in-unity/
- Hot-reload pattern [V, from both sources]:
  1. `LoadLibrary`/`dlopen` a **copy** with a unique filename. Windows locks the loaded file, and
     Resolution Games copies to temp with a timestamp in the name.
  2. Get each symbol with `GetProcAddress`/`dlsym`.
  3. Cast to `delegate* unmanaged[Cdecl]` or use `Marshal.GetDelegateForFunctionPointer`.
  4. Call `FreeLibrary`/`dlclose` on reload.
- Gotchas [V]:
  - Native state does not survive a reload, so serialise it or keep it on the C# side.
  - Old versions leak OS resources; Resolution Games hit leaked TCP sockets.
  - Exported symbol names can collide with libc (an export named `close` broke sockets), so prefix
    every export.
- Rust-specific [I]:
  - `dlclose` with live thread-local destructors or running threads is undefined behaviour. Join all
    threads and drop all state through an exported `shutdown()` before unloading.
  - Build with `panic = "abort"`, or catch panics as described in §3.6.
  - Keep the ABI versioned with an exported `abi_version()`.
- **Linux:**
  - Load by absolute path (`Path.Combine(modDir, "libx.so")`) to sidestep search-path issues.
  - Link with `-Wl,-rpath=$ORIGIN` if there are sibling `.so` dependencies [V].
  - Most hosts run Linux RustDedicated, so build for `x86_64-unknown-linux-gnu` against an old glibc
    baseline (e.g. via `cargo zigbuild`) [I].

### 3.6 Safety: a panic or segfault kills the server
- A Rust panic that unwinds across `extern "C"` is UB. Newer Rust aborts at the boundary instead [V].
  - https://internals.rust-lang.org/t/unhandled-panics-in-rust-vs-in-ffi/17981
  - https://doc.rust-lang.org/reference/panic.html
  - Either outcome **takes down RustDedicated**.
- Wrap every export in `std::panic::catch_unwind` and return error codes [V].
  https://microsoft.github.io/RustTraining/csharp-book/ch14-unsafe-rust-and-ffi.html
- `catch_unwind` does not stop aborts, OOM, stack overflow or segfaults from `unsafe`/FFI bugs [I].
  Mitigations:
  - `#![forbid(unsafe_code)]` outside the FFI shim crate.
  - Fuzz the FFI surface.
  - Treat native mods as **trusted code**. The process boundary is the only real sandbox.
- **For untrusted or third-party mods, use Wasm** (§3.7). For first-party hot paths, use a cdylib.

### 3.7 Embedding Wasm (wasmtime) in the Mono process
- Wasmtime's C API is "the main entrypoint of all other language support". The .NET embedding
  `wasmtime-dotnet` (NuGet `Wasmtime`) is mostly C# P/Invoke over that C API [V].
  - https://docs.wasmtime.dev/lang.html
  - https://github.com/bytecodealliance/wasmtime-dotnet
  - It targets .NET Core/.NET 6+. **Running it on Unity Mono is unverified** [?]. Expect to fork it
    or bind the C API yourself with csbindgen.
- Host-call overhead: in one benchmark a host call cost about 25 ns over baseline (73 vs 48 ns) [V].
  https://arxiv.org/pdf/2410.22919 (cyber-physical Wasm paper). A C# → wasm → C# round trip adds the
  P/Invoke cost on each side.
- Pros:
  - Real sandbox: a trapping module doesn't crash the server.
  - Fuel and epoch interruption bound runaway mods.
  - Hot reload is trivial (drop the `Store`).
  - Mod authors can write in Rust, C, Zig, AssemblyScript and others.
- Cons [I]:
  - Copies into and out of linear memory unless you share a buffer.
  - About 10–30 MB of runtime footprint.
  - Cranelift compile time on load (cache with `Module::serialize`).
  - Wasm code runs **slower than native Rust** (roughly 1.2–2×) but usually faster than Mono JIT for
    numeric loops.
- **Alternative:** host wasmtime from a Rust cdylib instead of from C#. One P/Invoke into Rust, which
  drives many wasm mods, gives you one native dependency and keeps the C# side tiny [I].

---

## 4. Rust server performance knowledge

### 4.1 What Facepunch has already done (don't duplicate it)
- **UsePlayerUpdateJobs** (Jungle Update into the Sept 2025 "Maintenance" post) [V]
  https://rust.facepunch.com/news/maintenance/
  - Player update was restructured into batch/pipeline stages, with Burst plus parallel jobs for
    NoClip checks.
  - Entity snapshots and destroy messages moved to worker threads.
  - Server occlusion "previously consumed up to 8ms per frame". Queries are now deduplicated, run in
    parallel and cached per frame (`UsePlayerUpdateJobs 2`).
  - Level 3 is reported at about 0.6 ms/frame saved on busy servers [V-third-party].
- **NPC budget plus new navmesh** (2026) [V-secondary]
  https://mixed-news.com/en/rust-npc-per-frame-budget-facepunch-multithreaded-navmesh/
  - NPCs are processed "up to a hardcoded max time per frame". Overload slows NPC reactions instead of
    lowering FPS.
  - The new multithreaded navmesh is "at least twice as fast" and opt-in (`-useNewNavmesh`, reported).
  - Multithreaded IK saves about 1 ms with 100 players.
- The server is still "mostly single-threaded". Single-core clock speed is the limit [V-third-party].
- Networking runs on RakNet (C++) behind Garry's C# wrapper. Entities are serialised as protobuf
  messages, one copy per connection [V].
  - https://garry.net/posts/rusts-networking
  - https://wiki.facepunch.com/rust/Protobuf
  - https://wiki.facepunch.com/rust/RustRelay (official packet-forwarding feature, documented packet
    format, "FakePlayer" single-stream mode)

### 4.2 Known bottlenecks (community and host consensus)
- **Entity count** [V-secondary]
  https://space-node.net/blog/rust-entity-performance-degradation-2026
  - Healthy mid-wipe is under 200k. Noticeable degradation starts above 300k, and servers struggle
    above 500k.
  - Late-wipe lag is "nearly universal". This historically drove decay and entity-merging work [V].
    https://www.rustafied.com/updates/2014/11/11/entity-overload-bushes-ice-sheets-and-animals
- **Building stability:** historically heavy, including a recursion bug that could lock the server
  for about 10 minutes. It also slows load and shutdown [V].
  https://www.rustafied.com/updates/2014/12/8/server-performance-weapon-refactor-stability-and-building-skins
- **Decay:** keep it enabled, because it is the main limit on entity count [V-secondary].
- **AI/NPC:** diagnose with `ai.think false` / `ai.move false`, then compare `server.fps` [V-secondary]
  https://www.gameserverkings.com/knowledge-base/rust/server-performance/
- **Occlusion and visibility:** up to 8 ms/frame before the jobs rewrite [V].
- **GC:** use incremental GC plus a large buffer (§3.3).
- **Plugins:** commonly the real culprit, which is why profilers like Carbon's exist [V].

### 4.3 Convars (verify names against `find .` on a live server)

| Convar | Note |
|---|---|
| `server.tickrate` | Read at startup only. Typical value 30 [V-secondary] https://xgamingserver.com/blog/how-do-we-improve-rust-server-performance/ |
| `fps.limit` | Caps the server loop. 30–60 is common, and Facepunch says 30 is unnoticeable [V-secondary] |
| `server.entitybatchsize` | Entities streamed per batch. 100 is the common baseline [V-secondary] |
| `physics.steps` | Default 16/s [V-secondary] https://www.gamehostbros.com/guides/games/rust/configure-your-server |
| `decay.tick` (default 600), `decay.scale` | [V-secondary] https://xgamingserver.com/docs/rust/decay-settings |
| `stability.strikes` (default 10), `server.stability` | [V-secondary] https://umod.org/community/rust/4943-disabling-structure-stability |
| `-gc.incremental true -gc.buffer 2048` | Launch flags [V-secondary] |
| `ai.think`, `ai.move` | For diagnostics only [V-secondary] |
| `UsePlayerUpdateJobs 0–3` | Experimental [V] |

Many convars cited on forums are stale or invented, so always confirm against the live server [V-secondary].
Rustafied and Rusticated published no detailed public perf writeups beyond the old devblog recaps
cited above [?]. Their tuning knowledge is mostly in Discord and talks.

---

## 5. What is realistically offloadable to native code

Constraint [I, standard Unity rule]: `UnityEngine.Object`, Transform, GameObject, Physics.* (except
the `*Command` batch APIs) and most engine calls are **main-thread only**, and you can't reach them
from Rust. Native code can only work on **data the C# side extracts**. The pattern each tick:

> gather (C#, main thread) → one P/Invoke with pinned SoA buffers → Rust compute (may fan out to rayon) → apply results (C#, main thread)

The gather and apply steps must be cheap relative to the compute, or the native call loses.

| Hot path | Offloadable? | Notes |
|---|---|---|
| **Pathfinding / flow fields** | **Yes, high value** | Grid or navmesh data can be exported once (navmesh triangulation via `NavMesh.CalculateTriangulation` at startup [I]) and A*/HPA*/flow fields run in Rust. Facepunch's new multithreaded navmesh competes here, so check what's left after it ships enabled. |
| **Building stability** | **Yes, good fit** | It's a graph problem over building-block adjacency plus support values. Keep a mirror graph in Rust, update it incrementally on place/destroy hooks, and send back only changed stability values. You must reproduce `StabilityEntity` semantics exactly (decompile). Socket topology comes from game prefabs. |
| **Decay scheduling** | Partially | The math is trivial. The cost is entity iteration and damage application, which is main-thread work. Rust can compute *who* decays and C# applies it. Small win. |
| **Visibility / network culling** | **Yes for candidate culling** | Spatial hash/BVH over entity positions, per-player interest sets and occlusion pre-filtering in Rust. Actual raycast occlusion needs PhysX, which means Unity `RaycastCommand.ScheduleBatch` (job-system batch queries [V] https://docs.unity3d.com/Manual/physics-optimization-raycasts-queries.html), not Rust. Facepunch already parallelised occlusion (§4.1). |
| **Physics queries** | **No (from Rust)** | PhysX is inside Unity. You could build a separate Rust collision world (parry/rapier) mirroring static geometry for custom queries such as anti-cheat line-of-sight. That's large effort and must stay in sync. |
| **Network serialization** | **Limited** | Entity protobuf serialisation and RakNet sends are inside Facepunch's code. Custom payloads (plugin UI JSON/CUI, map data, RCON, web APIs, replays via RustRelay) can be built in Rust. Compression (zstd/lz4 via NativeCompressions-style bindings) is a clean win. |
| **AI decision logic** | Yes, for "brains" | Utility AI or BT evaluation over a sensed-state snapshot. Locomotion and navmesh agents stay in Unity. |
| **Anti-cheat analytics** | **Yes, high value** | Movement validation, aim statistics and packet-rate anomaly detection over copied ticks. Off-main-thread friendly. |
| **Plugin business logic** | Yes | Economy, stats, persistence (SQLite/Postgres via Rust), HTTP. Moves allocations off the Mono GC. |
| **Save/load, map gen post-process** | Possibly | Done at startup or on interval. Native can speed up custom data stores. |

---

## 6. Recommended architecture for the intermediate step

1. **C# Harmony mod (`HarmonyMods/`)** with typed, allocation-free hook dispatch: static generic event
   buses, no `object[]`, and patches applied only when a subscriber exists (copy Carbon's dynamic-hook
   idea).
2. **A single Rust cdylib "host"**, loaded by absolute path through `dlopen`/`LoadLibrary`, calling
   `delegate* unmanaged[Cdecl]` function pointers.
   - Exports: `abi_version`, `init(config*)`, `tick(frame_in*, frame_out*)`, `on_event(batch*)`,
     `shutdown`.
   - Every export goes through `catch_unwind`.
3. **Frame protocol:** C# writes a SoA snapshot into Rust-owned shared buffers. One `tick` call per
   frame. Rust returns a command buffer (damage, spawn, kill, message) for C# to apply on the main
   thread. Native threads never call managed code.
4. **Mods:**
   - First-party mods are Rust crates statically linked into the host.
   - Third-party mods run as **wasm modules inside the host** (wasmtime, fuel/epoch limits).
   - Hot reload swaps wasm modules, or the whole host via a copy-and-dlopen of a versioned file.
5. **Measure first:**
   - Use Carbon's standalone Mono profiler on vanilla to find the real hot paths [V].
   - Benchmark each candidate as Rust-native vs Burst (`BurstRuntime.LoadAdditionalLibrary`) vs plain
     Mono C#.
6. **Build targets:**
   - `x86_64-unknown-linux-gnu` with an old glibc baseline, plus `x86_64-pc-windows-msvc`.
   - Prefix every export (e.g. `rsf_`).
   - `panic = "abort"` in the release profile, as a backstop behind `catch_unwind` that turns a panic
     into a clean abort with logging instead of UB.

---

## 7. Open questions to verify hands-on
- Exact HarmonyMods loader interface (`IHarmonyModHooks`?) and load timing. Decompile `Assembly-CSharp`.
- Mono version string and whether C# 9 function pointers JIT correctly on Rust's Mono (quick test mod).
- Whether the Burst version and `BurstRuntime.LoadAdditionalLibrary` are usable from a HarmonyMod
  (which Burst package version ships with the server).
- `StabilityEntity` algorithm details and the current cost profile with `UsePlayerUpdateJobs 3`.
- Whether wasmtime-dotnet runs on Unity Mono, or a csbindgen binding of the wasmtime C API is needed.
