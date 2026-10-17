# 01 — Local profiling and protocol recon (prior work)

Recon of the user's existing work on the vanilla `RustDedicated` server, to inform a from-scratch
Rust-language server framework. Read-only; every number below is quoted from a file, with pointer.

Abbreviations used for pointers:

- `HOT` = `C:\Users\Hexay\rust-map-explorer\rust-seed-reversal\claude_docs\research\2026-09-02-server-hotspots.md`
- `LOAD` = `...\claude_docs\research\2026-09-02-load-simulator.md`
- `DEMO` = `...\claude_docs\research\2026-09-01-demo-composition.md`
- `COMPAT` = `...\claude_docs\research\2026-09-01-plugin-compat-surface.md`
- `AUDIT` = `...\claude_docs\research\2026-09-12-audit\06-server-profiling.md`
- `SP` = `C:\Users\Hexay\rust-map-explorer\server-profiling\` (harness crate `svprof` + Oxide plugins)

The `2026-09-30-perf` folder is **worldgen** performance (map generation, erosion, placers), not
server runtime — nothing in it bears on frame time. It is only relevant as evidence that a Rust
worldgen port exists (see §5).

---

## 0. The instrument (read this before trusting any number)

- Server ships a native profiler: `RustDedicated_Data/Plugins/x86_64/ServerProfiler.Core.dll`, gated
  by `-enableProfiler`. `profile.perfsnapshot [delay] [name] [frames≤10]` and, on newer builds,
  `profile.perfsnapshot_stream [name] [mainMB] [workerMB]` (120–200 frames per capture). Output is
  gzipped Chrome/Perfetto trace JSON with paired `B`/`E` events (`SP\docs\PLAN.md:10-19,65-68`,
  `SP\src\sweep.rs:68,102`).
- Frame names are `Assembly!Namespace::Method`, so managed vs native is readable directly. The
  profiler instruments **managed frames only**: native PhysX / RakNet / Burst time shows up as
  self-time of its managed wrapper (`PLAN.md:70-82`).
- Buckets (`SP\src\trace.rs:56-72`): `Assembly-CSharp`/`Rust.*`/`Facepunch*` → game;
  `Facepunch.Raknet`/`Facepunch.Network` → net; `UnityEngine*` → engine; `Oxide.*` → mod; plugin
  random-named assembly → plugin; BCL.
- Instrumented share of frame: **40–48%** (`HOT:18-19`). ~52–60% of frame time is unattributed
  engine/native work under the frame root (`HOT:713`).
- **Per-call profiler bias**: high-call, low-ns entries are mostly the profiler measuring itself.
  `RustNavigation.EnsureUnityNavmesh` is `return AI.useUnityNavmesh;` yet bills 25 ns × 176,943
  calls. Rule: treat <~150 ns/call as suspect (`HOT:206-241`, `LOAD:217-223`).
- **Totals are not a signal**; same nominal condition varied 4,327 → 11,563 µs/frame across repeats;
  idle baseline once read 3× the loaded run because of one 204,382 µs `TriggerParentEnclosed` call
  (`HOT:128-132, 263-266`). Only per-callsite attribution and call counts are robust.
- **Tick-driven callsites must be normalised by wall-clock, not frames** — frame count collapses
  under load (108 → 22 frames across the player ramp) (`HOT:459-466`).
- Builds: first runs on build 2585 (Apr 2025, 10-frame cap); later runs on `C:\rustprof`, an
  isolated copy of the Aug-2026 build 287, Oxide 2.0.7638, Procedural Map 4500/1234, ~110k
  baseline entities (`HOT:10, 115-117`).

---

## 1. Where vanilla frame time goes under load

### 1.1 Summary table (ordered by size of effect)

| subsystem | measured cost | shape | pointer |
|---|---|---|---|
| Building collapse cascade | **18 ms** (10 kills, 911-block base), **40 ms** (50 kills), **105.6 ms** (10 kills → 115/117 blocks collapse) in a single frame | spike; ≈ 1 ms × blocks that collapse; synchronous | `HOT:652-702` |
| NPC AI + navigation | ≈114,500 of 383,700 µs instrumented ≈ **30%** (0-turret, 205 frames) | linear in NPCs; partly budgeted | `HOT:182-204` |
| Native PhysX (raycast/sphere/overlap) | `Internal_RaycastNonAlloc_Injected` single largest line, ~1.5 ms / 10 frames over ~200 calls (old build, 0 players) | native; called from AI senses, turrets, antihack, weapons | `HOT:38, 56-59` |
| Per-player (50 fake players) | ≈394 µs/frame ≈ **7–7.9 µs/player/frame**, 11.3% of instrumented | linear + density-driven pair term | `HOT:256-295` |
| Occlusion pairs at 200 players | 85 µs/frame @50 → **1,418 µs/frame @200** (clustered 800 m footprint) | ∝ local density × n | `HOT:368-378` |
| Network write path | n^1.34 total; ~300 µs/frame combined at n=200; encryption chain ~18,300 µs (2.4% of instrumented) | superlinear only via fan-out S(n) | `HOT:390-396, 451-489` |
| Oxide hook dispatch (no real plugins) | mod bucket 2,513 µs/frame @100 players, 3,382 @200; **≈61% is zero-subscriber dispatch**, ≈93% structural | per-player hook calls ~5.8/player/frame | `HOT:531-603` |
| NPC weapon fire | ≈288 µs/frame for 40 shooters (616 shots/s), ~6.7 µs/shot in `ServerUse` | linear | `HOT:605-650` |
| Turrets | ~2.2–3.5 µs/turret/frame; 3–5% of instrumented at 119 turrets | flat then **falls** (budgeted) | `HOT:103-106, 113-181` |
| Stability convergence | drains at `stability.stabilityqueue = 9` **ms per frame** (convar help says seconds; wrong) | throughput, spread over frames | `HOT:658-662` |
| Inert entity count | +2k / +8k boxes on 72k: 18,715 / 18,984 / 17,692 µs per 10 frames — **zero** | not a cost driver | `HOT:24-52` |
| GC / allocation | **1.3–1.5 KB per 10 frames**, largest site `CSharpExtension::OnFrame` 640 B | negligible | `HOT:67-70` |
| Save, decay, upkeep | **not measured** (BuildSim has `buildsim.forcedecay`, no recorded numbers) | — | `SP\oxide\BuildSim.cs:251-263` |

### 1.2 Entity count is not the axis — active entities are

`ObjectWorkQueue` / `InvokeHandler` tick only entities that register for ticking; an inert
deployable never does (`HOT:50-52`). A calibrated world (+9,936 player-placed entities matching the
demo composition: 7,600 building blocks, 1,886 deployables, 60 turrets, 120 scientists, 178
animals, 50 vehicles) moved total instrumented cost **+1%** while turret work doubled (`HOT:84-101`).

Old-build top callsites at 72k entities, 0 players (µs per 10 frames, `HOT:36-45`; reproduced from
`SP\out\sweep.csv` key=0):

| callsite | µs | calls |
|---|---:|---:|
| `PhysicsScene::Internal_RaycastNonAlloc_Injected` | 1,503 | 206 |
| `BasePlayer::RefreshColliderSize` | 847 | 5,260 (NPCs are `BasePlayer` subclasses) |
| `InvokeHandlerBase\`1::DoTick` | 783 | 20 |
| `BaseEntity::NetworkPositionTick` | 608 | 823 |
| `Physics::CheckSphere_Internal_Injected` | 541 | 198 |
| `GameObjectEx::GetEntityFromRegistry` | 454 | 1,161 |
| `AutoTurret::TargetScan` | 415 | — |
| `AutoTurret::IsAuthed` | 311 | ~4,900 |

Bucket split of that capture: game 14,752 / engine 2,947 / mod 826 / net 187 µs.

### 1.3 AI and navigation (largest managed cluster on current build)

0-turret stream trace, 205 frames (`HOT:187-201`):

| callsite | µs | calls | ns/call | real? |
|---|---:|---:|---:|---|
| `TickFSMWorkQueue::RunJob` | 17,634 | 19,680 | 896 | yes — Gen2 FSM work |
| `RustNavMeshAgent::Tick` | 15,236 | 96,839 | 157 | borderline |
| `RustNavMeshAgent::TryGetAgent` | 13,755 | 176,929 | 78 | **artifact** |
| `RustNavMeshAgent::TickEnabledComponents` | 9,581 | 205 | — | unbudgeted, every frame |
| `NavMesh::CalculatePathInternal_Injected` | 8,281 | 54 | **153,000** | yes — native pathfinding |
| `NavMeshAgent::Move_Injected` | 6,820 | 7,858 | 868 | yes (native) |
| `AIThinkManager::DoProcessing` | 5,401 | 410 | — | budgeted |
| `SenseComponent::GetEyeTransform` | 5,231 | 22,363 | 234 | |
| `NPCNetworking::Tick` | 5,111 | 19,680 | 260 | |
| `BaseNavigator::UpdateMovement` | 4,910 | 5,640 | 870 | yes |
| `NPCDoorTriggerBox::TryOpenDoorFor` | 4,907 | 58,176 | 84 | suspect |

What survives the artifact correction (`HOT:230-241`): `CalculatePathInternal` at 153 µs per path
request (native, Unity NavMesh); `SenseComponent.Tick` → `Query.Server.GetPlayersAndBrainsInSphere`
+ per-candidate visibility raycasts (scales with NPC × candidate density); FSM jobs.

Budgets that hide per-unit cost (`LOAD:193-215`):

- `aithinkmanager.framebudgetms` = **2 ms** for the whole human queue; `ai.spliceupdates` halves
  frequency; `ai.sleepwake` sleeps monument NPCs.
- Gen2 FSM budget is a **hardcoded `1.0` ms literal** in `ServerMgr.Update` (no convar).
- `PersistentObjectWorkQueue.RunList`, `TickFSMWorkQueue`, `ObjectWorkQueue::RunQueue`,
  `IOEntity::GetFrameBudgetForQueue` — round-robin cursors bounded by ms budgets. Past saturation,
  added units cost *latency* (think frequency), not frame time — this is why turret marginal cost
  halved from 12.0 to 5.6 calls/turret/frame at 238 turrets (`HOT:134-152`).
- Unbudgeted, linear: `RustNavMeshAgent.TickEnabledComponents` (all agents, every frame), Gen1
  `BaseNavigator.TickMovement` / `NPCPlayer.TickMovement` via `InvokeRandomized`.
- Regime switches on player presence: `SenseComponent` refresh 1.0 s → 0.2 s; Gen2
  `FSMComponent.RefreshInterval` 0.5 s → 0 s; `NPCNetworking.Tick` skips `SendNetworkUpdate` when
  `net.group.subscribers.Count == 0`; movement antihack batch only runs over connected players
  (`LOAD:181-191`). **Any zero-player measurement is of the idle branch.**
- Navmesh: Humanoid agent type exists only on monuments with `HasNavmesh` — **12 of 130 monuments**
  on 4500/1234; open terrain carries only the Animal agent type (`LOAD:153-158`).

### 1.4 Per-player cost

50 fake players vs 0, player-attributable deltas (`HOT:268-291`):

| callsite | µs @50p (108 fr) | calls |
|---|---:|---:|
| `AntiHack::TestAreNoClipping` | 16,294 | 21 |
| `BasePlayer::GatherPairs` | 4,422 | 108 |
| `AntiHack::AddViolation` | 3,332 | 1,050 (harness artifact) |
| `BasePlayer::CustomShouldSkipServerOcclusion` | 3,145 | 19,656 |
| `Raknet!Peer::SendTo` | 2,879 | 3,177 |
| `Raknet!Server::ProcessWrite` | 2,549 | 4,746 |
| `BasePlayer::OnReceiveTick` | 2,229 | 1,050 |
| `BasePlayer::RefreshColliderSize` | 1,554 | 2,488 |
| `AntiHack::IsColliderBlocking` | 1,361 | 588 |
| `BasePlayer::ComputeObserverShouldSkipOcclusion` | 1,047 | 19,224 |
| `BasePlayer::OcclusionLineOfSight` | 825 | 108 |
| `AntiHack::AreSpeeding` / `ValidateMoves` | 749 / 471 | 21 / 108 |

→ **≈7 µs/player/frame** defensible (`HOT:288-291`). At 100 players the top lines in
`SP\out\final.csv` (key=100) are `TestAreNoClipping` 40,990 µs/40 calls, `NetworkPositionTick`
31,059, `OnReceiveTick` 23,464/4,000 calls.

**Occlusion is density-driven, not headcount-driven** (`HOT:297-430`):

- `GatherPairs` (decompiled `BasePlayer.cs:14000`) iterates n players × k_p members of each player's
  `OcclusionGroup` (network-visibility neighbours), not n².
- Fixed 800 m footprint ramp: pairs/frame 182 (n=50, k̄=3.64) → 878 (n=100) → 3,186 (n=200,
  k̄=15.9); exponents 2.27 / 1.86, ≈n². Replicated across three bot drivers within 9%
  (3,186 / 3,484 / 3,470) (`HOT:352-397`).
- Same 200 players on a 1600 m footprint: **1,030 pairs/frame**, `GatherPairs` 386 vs 1,054
  µs/frame — 3.37× less (`HOT:399-416`). So "n²" = n × density. **The wall is clustering**
  (monuments, raids, events), not population.
- Lever: `net.visibilityRadiusFarOverride` (default 2 → 21-cell disc per layer, ≈66 groups per
  player) sets neighbourhood size for both occlusion and network fan-out (`HOT:428-430`).

Other superlinear per-player terms (call-count exponents, 50→200) (`HOT:440-453`):
`BasePlayer::ToPlayer` 2.40, occlusion triplet 2.06, `EntityComponentBase::SaveComponent` 1.69,
`BasePlayer::QueueUpdate` 1.56, RakNet write path ~1.51. Entity count, turret count and AI
population are flat or sublinear; **only per-player costs are superlinear**.

Unused Facepunch levers (`HOT:519-529`): `-disable-server-occlusion` launch flag;
`antihack.server_occlusion_disable_los 1`; `antihack.noclip_protection 0`;
`server.UsePlayerUpdateJobs 4` + `OcclusionGatherBatchPlayerCount 8` → `GatherPairsParallel`
(O(n·k) → O(n) for one term; implemented but off by default; default jobs mode 3).

### 1.5 Networking

- Decomposition (`HOT:467-480`): `ProcessWrite` is two overloads (`messages + sends`).

  | n | ProcessWrite | SendTo | messages | fan-out S |
  |---:|---:|---:|---:|---:|
  | 50 | 4,746 | 3,177 | 1,569 | 2.02 |
  | 200 (run 1) | 15,183 | 10,331 | 4,852 | 2.13 |
  | 200 (run 2) | 26,764 | 20,163 | 6,601 | 3.05 |

  Message count is linear in n; only S(n) grows → **≈ n^1.34** overall.
- Model (`HOT:481-484`): `SendTo/sec ≈ 16·n·S(n) + 16·Σ_p min(|queue_p|, updatebatch) +
  10·E_moving·S_e`. Worst case (all mutually subscribed) at n=200 = 640,000 sends/s; measured is four
  orders of magnitude below.
- Rates: `player.tickrate_sv = 16` Hz outbound player ticks; client ticks inbound at 32 Hz
  (`ConVar.Player.clientTickRate`); world entities `NetworkPositionTick` at 10 Hz. `BasePlayer`
  overrides `PositionTickRate => -1` and goes through a batched static
  `BasePlayer.NetworkPositionTick` instead (`HOT:491-495`).
- **Encryption**: `BaseNetwork.Encrypt` early-outs at `connection.encryptionLevel == 0`, assigned
  only in the handshake path (`ServerMgr.cs:2057`). A real client at `server.encryption = 2` takes
  native EAC AES on every `Entities` and `EntityPosition` packet (`Message.EncryptionPerType[5]` and
  `[10]` true). Chain `BaseNetwork::Encrypt` → `NetworkCryptography::EncryptCopy` →
  `EACServer::Encrypt` ≈ 18,300 µs, 2.4% of instrumented at 200 players (`HOT:390-396, 497-505`).
- Harness `net` bucket is a **lower bound**: missing inbound decode + protobuf delta decode at
  32 Hz (~15–25%), RPC and voice traffic. Estimated capture 40–60% of real per-player networking
  (`HOT:507-510`).
- `combat.csv` (60 players): `Peer::SendTo` 17,905 µs / 22,079 calls in the top 6; `dens.csv`
  (200 players): `SendTo` 17,672, `ProcessWrite` 15,352 / 26,803 calls (`SP\out\*.csv`).

### 1.6 Antihack (part of the per-player bill, and a protocol constraint)

Constants measured from decompile (`LOAD:58-151`):

- `tick_max_distance` = **1.1 m** between accepted ticks; an oversized jump returns before
  `TickCache.AddTick` and the accepted position never advances → permanent rejection
  (`BasePlayer.cs:15565`).
- Speed budget `Lerp(Lerp(2.8, 5.5, running), 1.7, ducking)` → **2.8 m/s** walking.
- Noclip capsule radius `0.5 − noclip_margin` = 0.34 m, offset (0, 0.60, 0); mask
  `DefaultMask = 1503731969` (Default, Deployed, Vehicle Detailed, World, Construction, Terrain,
  Transparent, Vehicle Large, Prevent Movement, Tree).
- `terrain_kill`: `Hurt(1000, Suicide)` when `pos.y < SampleTerrainMeshHeight − 0.3`.
- `antihack.tick_buffer_server_lag_threshold` 0.3 s sheds tick validation above 300 ms frames
  (`HOT:339-342`).
- Real player shooting is client-authoritative: `CLProject`/`OnProjectileAttack`,
  `firedProjectiles`, trajectory re-simulation, **8–14 antihack raycasts per landed shot** vs 2 for
  an NPC hitscan — **not measured** (`HOT:641-644`).

### 1.7 Combat (NPC weapon fire)

40 Gen1 scientists, 60 clustered fake players, 52 frames / 1.176 s (`HOT:605-632`):
`HumanNPC::SetAimDirection` 6,015 µs / 3,583; `BaseProjectile::ServerUse` 4,882 / 725 shots;
`NPCPlayer::ShotTest` 1,151; `ModifyAIAim` 1,119. 616 shots/s, 7.4% hit. Path: `ShotTest` →
`TriggerDown` → `ServerUse` → 300 m `GamePhysics.TraceAll` → `ProcessHit` → `OnAttacked` → `Hurt`.
Aim costs more than firing. Gotchas: NPC→NPC gunfire skips damage; NPC melee cannot hit any
`BasePlayer` (`Categorize()` = "player") (`HOT:646-650`).

### 1.8 Building stability and destruction — the only real frame spike

(`HOT:652-702`) With `server.stability true`, socket-legal bases built by `SP\oxide\BuildSim.cs`
(solves `ConstructionSocket.DoPlacement`, keeps a block only if an `EntityLink` formed):

- 984 blocks queued → drained at 9 ms/frame over tens of seconds; 73 collapsed; 911 stable, mean
  stability 0.323, max 8 hops to ground.
- Destruction: `DoServerDestroy` → `BuildingManager.CheckSplit` runs an **O(N)
  `EntityLinkBroadcast` BFS per destruction with no budget check**, and each collapsing block
  re-enters it. Cost ≈ (blocks that collapse) × ~0.9–1.8 ms, synchronous in the damage frame.
- Steady-state costs are all sub-millisecond per frame; a collapse of a 117-block base is
  105 ms in one frame — two orders of magnitude worse. **The clearest algorithmic fix found:**
  batch the cascade into the existing budgeted queue (`HOT:697-699`).
- Caveat: one trial per condition; `buildsim.raid`'s Stopwatch covers only the synchronous part
  (`AUDIT:27, 409-414`).

### 1.9 Oxide overhead (the mechanism, not the plugins)

(`HOT:531-603`) `Interface.CallHook(hook, obj1, obj2)` leases a pooled `object[]` (lock + TryPop),
calls `PluginManager.CallHook` (lock + dictionary miss → null), returns the array (lock + clear
every slot) — **before knowing whether anyone subscribed**. `trace_100`, 40 frames:

| frame | calls | self µs |
|---|---:|---:|
| `Interface::CallHook` | 48,772 | 17,620 |
| `BaseArrayPoolProvider::Return` | 28,146 | 14,221 |
| `BaseArrayPoolProvider::Take` | 28,146 | 11,180 |
| `PluginManager::CallHook` | 24,386 | 8,318 |
| `OxideMod::CallHook` | 24,386 | 8,208 |
| `ExtensionMethods::TryPop` | 28,146 | 7,463 |
| `Plugin::CallHook` (reached a plugin) | **3,773** | 1,911 |

- Only 15.5% of 24,386 logical hook calls reached a subscriber; 3,437 of those 3,773 were Oxide's
  own `RustCore::IOnNpcTarget`.
- `IOn*` double dispatch: `RustCore` permanently subscribes to 18 `IOn*` hooks and re-emits the
  public hook (e.g. `BaseNpc.cs:1887` `IOnNpcTarget` → `OnNpcTarget`), paying the null tax twice.
  Every shot walks `IOnBasePlayerAttacked` → `IOnBaseCombatEntityHurt` → `IOnBasePlayerHurt`.
- Per-player hot hooks: `OnPlayerTick`, `OnPlayerInput` (2 per tick per player),
  `OnPlayerViolation`, `CanNetworkTo`, `OnEntitySnapshot`. Marginal ~5.8 hook calls/player/frame
  (610/frame at 100 bots vs 27.7 idle).
- `HookCache::GetHookMethod` 11,968 calls in the turret ramp with no plugins doing real work; on a
  30-plugin server plausibly a top-three cost, **unmeasured** (`HOT:249-251`).
- Carbon (HarmonyX, lazy patching) not measured — no Carbon assemblies on the machine (`HOT:592-595`).

### 1.10 Flags not resolved

- `BasePlayer::WaitForTasks` — 78,549 µs over 119 calls (660 µs/frame) in the busy trace; reads as
  a blocking wait on job completion; unconfirmed (`HOT:245-247`). Also present in `players.csv`
  (41,267 µs / 92).
- `players.csv` top line is `ConsoleInput::Update` 262,229 µs / 29 calls, and `LogThread` 139,862
  µs appears in the idle trace — logging/console I/O on the main thread is a real stall source in
  these captures (`SP\out\players.csv`, `final.csv` key=0).
- `CompleteTrain::UpdateTick` 40,968 µs / 2,790 (train simulation) — not discussed in any doc.
- Save (`SaveRestore`), decay ticks, upkeep, vehicles, and stability recalculation during raids on
  populated servers: **not measured** anywhere.

---

## 2. Demo (.dem) reader — what it says about the client protocol

### 2.1 Source files

Server install only: `RustDedicated_Data/StreamingAssets/` (`DEMO:8-16`):

| file | bytes | seed | size | length | distinct entities |
|---|---:|---:|---:|---:|---:|
| `fresh_wipe_benchmark.dem` | 1,319,096 | 1872931641 | 4500 | 48.9 s | 8,778 |
| `benchmark.dem` | 6,103,259 | 267853072 | 4500 | 81.8 s | 27,398 |

Both are **client** demos (recorded by one SteamID) of a Procedural Map. Format reverse-engineered
from `Rust.Demo.dll` (`Reader`, `Indexer`, `MessageType`) and `Rust.Data.dll`
(`ProtoBuf.DemoHeader`, `ProtoBuf.Entity`, `ProtoBuf.BaseNetworkable`) (`DEMO:20-21`). No public
parser or corpus exists (`DEMO:140-144`).

### 2.2 Framing (`SP\src\demo.rs`)

```
[7-bit-len .NET string "RUST DEMO FORMAT"]                    demo.rs:229-232, 78-91
[i32 headerLen][headerLen bytes: ProtoBuf.DemoHeader][0u8]    demo.rs:234-238
repeat: [i32 size][i64 timeMs][size bytes payload][0u8 0u8]   demo.rs:242-258
size == -1 ends the stream                                    demo.rs:247-249
```

- `DemoHeader` fields: 1 `version`, 2 `level`, 3 `levelSeed`, 4 `levelSize`, 5 `checksum`,
  6 `localclient` (parsed at `demo.rs:129-156`); further fields `position, rotation, levelUrl,
  recordedTime, length, fileStorage, nexus` (`DEMO:28-30`). The 20 KB header of `benchmark.dem` is
  `fileStorage` (cached sign images).
- Hand-rolled protobuf: `Cur::varint` (`demo.rs:92-106`), wire-type skip for 0/1/2/5
  (`demo.rs:108-126`). No schema crate; only the fields needed are decoded.

### 2.3 Packet payloads = raw network messages

Payload byte 0 is the network message id; ids ≤ 140 are ignored, else **`id − 140` =
`Rust.Demo.MessageType`** (`demo.rs:265-269`, `DEMO:33-34`). Inference (not verified in the docs):
140 is the RakNet user-packet offset, so the demo stores server→client network messages close to
verbatim (presumably post-decryption). That makes it the strongest local evidence of the wire layout.

| type | name | payload layout (as parsed) | pointer |
|---:|---|---|---|
| 5 | `Entities` | `[u8 id][u32][ProtoBuf.Entity]` | `demo.rs:270-276` |
| 6 | `EntityDestroy` | counted only | `demo.rs:277` |
| 9 | `RPCMessage` | `[u8 id][u64 entity uid][u32 rpcId]…` | `demo.rs:278-284` |
| 10 | `EntityPosition` | `[u8 id][u64 uid][3×f32 pos][3×f32 rot]` | `demo.rs:285-293` |

The `u32` after the Entities id is skipped (likely an update sequence number; `Cur::u32le` is dead
code, `AUDIT:202`). The RPC id is presumably a `StringPool` id for the RPC name; the parser only
counts RPCs per uid and decodes nothing after the id.

### 2.4 `ProtoBuf.Entity` (`demo.rs:158-223`)

- Field 1 = `BaseNetworkable` (always present): sub-field 1 `uid` (varint), sub-field 3
  `prefabID` (varint) (`demo.rs:194-209`).
- Component sub-messages by field number (`demo.rs:159-176`): 2 `baseEntity`, 3 `basePlayer`,
  4 `worldItem`, 5 `resource`, 6 `buildingBlock`, 7 `environment`, 8 `corpse`, 10 `parent`,
  11 `keyLock`, 12 `codeLock`, 13 `entitySlots`, 14 `buildingPrivilege`, 15 `storageBox`
  (higher field numbers exist; not enumerated).
- Entities are re-sent as they update → count distinct `uid` (`DEMO:37-38`).

### 2.5 The same Entity protobuf is the save format

`C:\Users\Hexay\rust-map-explorer\viewer\tools\sav_dump.mjs:9-58` reads `.sav` files: magic
`SAVR`, optional `J` (74) + varint-length JSON header, optional `D` (68) + 4 bytes, 4 bytes, then
repeated `[u32 len][ProtoBuf.Entity]` with field 1 → sub-field 3 `prefabID` and field 2
(`baseEntity`) → sub-field 1 position `{1:x,2:y,3:z}` as fixed32 floats. **Network snapshot and
save use one schema** — a from-scratch server gets save/load and network serialization from one
codec, and can read vanilla `.sav` files.

### 2.6 String pool / prefab ids

- `prefabID` → path via `StringPool.toString`, dumped live with `worldsim.dumpstringpool`
  (**31,405 entries**) (`DEMO:40-41`, `SP\oxide\WorldSim.cs:120-130`).
- Prefab ids are **a build-time table, not a hash**: six hashes × six path spellings matched zero
  ids (`research\memory-notes\rust-asset-bundles.md:15-22`). Offline alternative: scan
  `content.bundle` for Unity's serialised `(string, uint)` pairs (`stringpool.rs` in the viewer
  crate; 74/74 monument ids). A server must ship the exact table for the client build, so the
  framework is pinned to Facepunch's monthly build.
- Server bundles are stripped of renderers but keep the same CAB ids; prefabs live in
  `shared/assetscenes.bundle` (30 scenes, 15,964 prefab paths) (`rust-asset-bundles.md:109-152`).

### 2.7 Composition result (useful for synthetic load and for sizing entity stores)

(`DEMO:45-76`) built vs fresh wipe: building 7,886 / 0; deployable 2,537 / 139; natural 13,583 /
7,392; other 3,260 / 1,019; ai 44 / 57; vehicle 33 / 63. 10,270 player-placed entities;
167 tool cupboards ≈ 167 bases ≈ 47 blocks/base; walls:foundations 4.8:1. Bubble covers ~10.1% of
map natural content, so a busy full server is plausibly 10k–100k player entities (scale is an
assumption, `DEMO:90-121`). Baseline procedural 4000 map: 72,063 entities; 4500: ~110,000.

### 2.8 What the demos cannot tell you

- Camera flythrough of a static world: 27,964 entity messages for 27,398 entities (1.02 each); 147
  player entities, zero with any position sample; 99 RPC targets in 81.8 s (`DEMO:124-138`).
- **Server→client only.** No client→server messages (ticks, input, RPCs from client), no handshake,
  no auth/EAC exchange, no encryption layer, no RakNet reliability framing. Server demos (`.sdem`)
  exist but have no player (`DEMO:142-144`).

### 2.9 Protocol facts gathered elsewhere (fake-connection work)

`SP\oxide\WorldSimBots.cs:236-264` constructs a `Network.Connection` with: `guid`, `userid`,
`ownerid`, `username`, `active`, `connected`, `state = Connected`, `globalNetworking`,
`authLevel = 0`, `encryptionLevel = 2`, `authStatusSteam / EAC / Nexus / CentralizedBans /
PremiumServer = "ok"`, `connectionTime`, `ipaddress` (must contain `:`). That field set is the
server's view of the handshake outcome. Also: `ConnectedPlayersUpdate` calls `EnterGame()` only when
`EACServer.IsAuthenticated(connection)`; a player is `IsReceivingSnapshot` until the snapshot queue
drains (`LOAD:45-57`).

### 2.10 Verdict for a from-scratch server

Evidence **for** feasibility: the outbound world-state layer is protobuf (`Rust.Data.dll`'s
`ProtoBuf.*` generated classes — schemas are recoverable by decompile), message ids are a small enum,
the demo reader decoded two real recordings end-to-end, and save files share the codec.

Hard unknowns (none investigated locally):

1. RakNet transport (Facepunch fork, `Facepunch.Raknet` + native) — reliability, ordering, packet
   ids < 140.
2. Handshake / auth: Steam ticket validation, **EAC** (`EACServer.IsAuthenticated`, `EACServer::
   Encrypt`), Nexus, centralized bans. Whether the client accepts `server.encryption 0` and
   `server.secure false` (no EAC) is the gating question.
3. Client→server messages (tick protobuf at 32 Hz, input, RPCs) — absent from demos.
4. Per-build drift: StringPool ids, protobuf fields, RPC ids all change with monthly builds.

---

## 3. Plugin compatibility surface

Method (`COMPAT:5-17`): 203 most-downloaded uMod Rust plugins (356,438 LOC, 34k–671k downloads),
each compiled with Roslyn against the real `RustDedicated_Data\Managed` (211 assemblies), every bound
symbol attributed to its declaring assembly. Gotcha: exclude `Oxide.References.dll` or 76% of
diagnostics are bogus `CS0433` (errors 9,756 → 2,319) (`COMPAT:19-21`,
`claude_docs\memory\managed-dir-roslyn-gotcha.md`).

### 3.1 Size

| bucket | types | members |
|---|---:|---:|
| GAME (`Assembly-CSharp` etc.) | 839 | 3,048 |
| UNITY | 86 | 389 |
| OXIDE | 135 | 661 |
| HARMONY | 8 | 8 |
| **total** | **1,068** | **4,106** → **5,174 unique symbols** |

(`COMPAT:27-35`) Full-bind coverage curve (`COMPAT:37-46`): 10% of plugins ← 996 symbols; 25% ←
2,331; 50% ← 3,429; 75% ← 4,452; 90% ← 4,948; 100% ← 5,174. Reference-weighted: top 500 symbols =
62% of references, top 1,000 = 75% — but partial coverage runs no plugin. Not saturating; Chao1 for
the full 1,710-plugin ecosystem ≈ **8,800 symbols** (`COMPAT:52-53`).

### 3.2 Hooks

900 distinct Oxide-convention hook names declared. Head (`COMPAT:68-69`): `OnEntitySpawned` (67
plugins), `OnPlayerConnected` (44), `OnEntityKill` (43), `OnEntityTakeDamage` (33). Hot-path hooks by
call volume (from §1.9): `OnPlayerTick`, `OnPlayerInput`, `OnPlayerViolation`, `CanNetworkTo`,
`OnEntitySnapshot`, `OnNpcTarget`, and the `IOn*` internal family (18 subscribed by `RustCore`).

### 3.3 Shim-hostile features are rare (`COMPAT:55-66`)

| feature | corpus | maintained (2025+) |
|---|---:|---:|
| reflection by string name | 3.0% | 5.5% |
| `BindingFlags.NonPublic` | 2.5% | 3.6% |
| `[HarmonyPatch]` | 3.0% | 5.5% |
| IL transpilers | 0.5% | 0.9% |
| runtime `.Patch()` | 0.0% | 0.0% |
| **any** | **6.4%** | **10.9%** |

### 3.4 Reading (`COMPAT:71-79`, `HOT:581-596`)

- Blocker is **surface breadth, not metaprogramming** — ~5k symbols (Bukkit-API order of
  magnitude), far smaller than `Assembly-CSharp`.
- The number bounds the *interface*, not the *work*: declaring `BaseCombatEntity.Hurt` is trivial;
  matching damage/protection/wounded/hook-firing semantics is the cost.
- A port keeps hook names + signatures (the real contract) but **need not reproduce the dispatch
  mechanism**: empty-subscriber-slice check or compile-time-eliminated branch recovers the ~61% null
  tax and the `IOn*` doubling.
- Limits: 12% sample, Apr-2025 assemblies vs 2026 plugin releases, 1,297 unresolved-type errors,
  symbols behind unbound expressions missed (5,174 is a lower bound), overloads collapsed.

---

## 4. Conclusions and open questions the user already reached

### 4.1 Conclusions (stated in the docs)

1. **"Rewrite hot subsystems in Rust for speed" is weak on evidence** (`HOT:72-82, 154-162`):
   the largest single line is already native PhysX; managed costs are scan-shaped and
   constant-factor; GC is ~1.4 KB per 10 frames, so "no GC" is not a live argument; engine
   work-queue budgets already cap worst cases.
2. **Entity count is not the scaling axis; active entities and players are**
   (`memory-notes\server-cost-is-not-entity-count.md`).
3. **The only superlinear costs are per-player**, and the dominant one (occlusion + network
   fan-out) is driven by **local player density / subscriber-neighbourhood size**, not population
   (`HOT:414-430, 486-489`).
4. **The single measured frame spike is building collapse** (105 ms), and its fix is algorithmic
   (budgeted batching), not linguistic (`HOT:684-699`).
5. **The first argument *for* a port**: Oxide dispatch is ~61% pure tax and ~93% structural; a
   port keeping hook names but with zero-cost unsubscribed hooks recovers it (`HOT:581-590`).
6. Delivery vehicle for any native acceleration inside vanilla: `Rust.Harmony.dll`
   `HarmonyLoader.LoadHarmonyMods()` loads every `*.dll` in `<server>/HarmonyMods` at startup with
   no allowlist/signing, before Oxide (`SP\docs\PLAN.md:105-113`).
7. A from-scratch plugin host must target ~5k symbols for the popular head, ~9k ecosystem-wide
   (`COMPAT:71-75`).

### 4.2 Open questions (explicit or implied)

- `BasePlayer::WaitForTasks` 660 µs/frame — real stall or accounting artifact? (`HOT:245-247`)
- Oxide cost with ~30 real plugins (unmeasured) and Carbon's cost (not installed) (`HOT:249-251,
  592-595`).
- Real-client networking: AES + inbound decode + RPC/voice missing from the harness; harness captures
  40–60% of per-player networking (`HOT:507-510`).
- Real player gunfire (client-authoritative projectiles, 8–14 antihack raycasts/hit) (`HOT:641-644`).
- Extrapolation past 200 players; whether bots resemble players (tick/send rates varied up to 5×
  between captures) (`HOT:431-436`).
- `net.visibilityRadiusFarOverride` sweep to isolate S(n) — proposed, not run (`HOT:486-489`).
- `UsePlayerUpdateJobs 4` A/B — free algorithmic win, not run (`HOT:526-529`).
- Save cost, decay/upkeep, vehicles, trains (`CompleteTrain::UpdateTick` visible), stability during
  live raids — unmeasured. ~52–60% of frame unattributed.
- Harness correctness debts (`AUDIT:17-33`): `combat` class measures nothing; `analyze` writes the
  replicate index as `entities` for classes-mode files (`players.csv` is all `-1`); verify verdicts
  not carried into samples; `Verify()` consumes its window; teardown misses `buildsim.clear`; global
  `server.stability false` side effect. Treat `players.csv`/`cmp.csv`/`dens.csv` keys with care.

---

## 5. Other local assets relevant to a from-scratch server

- **Worldgen port** (`rust-seed-reversal`, crate `worldgen`): bit-exactness work against the game's
  generator. The four base terrain layers are x86-64 in `RustNative.dll` (`GenerateHeight/Biome/
  Topology/Splat`), callable via FFI; `generate_height` must run first per process
  (`claude_docs\memory\rust-worldgen-is-native.md`). `generate` reproduces a full `.map` at 4500 in
  46–51 s (vs game 298.5 s upper bound) (`2026-09-30-perf\README.md:11-15`). A server framework
  needs a map; this is a candidate source, with the licensing caveat that shipping Facepunch's DLL or
  a disassembly-derived transcription is not clean-room (`docs\deploy\NATIVE-PORT-SCOPE.md:109-124`).
- **PhysX parity**: Unity 6000.3 ships PhysX 4.1 (public source, `NVIDIAGameWorks/PhysX` branch
  `4.1`). `raycast_triangleMesh` compiled from source via `worldgen/physx/shim.cpp` reproduces the
  game's hits cell-for-cell with the transcription; pose quaternion must be renormalised
  (`PxQuat::getNormalized`) — 94.86% → 98.11% exact at 4500 (`research\memory-notes\
  physx-raycast-transcribed.md`). Implication: server-side physics queries (antihack, building
  placement, projectiles) can match vanilla by linking real PhysX 4.1 rather than writing a new
  engine.
- **Unity asset reader** (viewer crate `rustmap-assets`): UnityFS bundles, type trees, prefabs,
  meshes (56,066/56,066 meshes AABB-verified), string pool scan (`rust-asset-bundles.md`). Server
  bundles keep colliders (MeshCollider + Transform) — exactly what a server needs for collision.
- **Decompile workflow**: `ilspycmd` pinned `--version 9.0.0.7889`, one type at a time, always
  against the managed dir of the matching build (`claude_docs\memory\decompile-the-server.md`).
- **Build pinning gotcha**: steamcmd exits 0 on failed updates; check `buildid == TargetBuildID`
  and `StateFlags 4` in the appmanifest (`research\memory-notes\steamcmd-anon-update-denied.md`).
- **Harness reuse**: `SP\src\rcon.rs` is a working web-RCON client (`ws://host:port/password`, JSON
  `{Identifier, Message, Name:"WebRcon"}`, `rcon.rs:21-34`); `SP\src\trace.rs` folds Perfetto traces;
  `SP\oxide\WorldSimBots.cs` is a validated fake-player driver (gates: `ActivePlayerInd != -1`,
  `!IsBot` (userID ≥ 10,000,000), awake, not receiving snapshot, `authLevel 0`, `follow` ratio).
  These form a ready differential-benchmark rig: run the same load against vanilla and the new
  server and compare.

---

## 6. Implications for the framework design (synthesis, not from the docs)

- The win is **architectural, not "Rust is faster than C#"**: density-aware interest management
  (S(n) neighbourhoods), budgeted/batched destruction cascades, parallel per-player work (vanilla
  runs most per-player work on the main thread; the parallel occlusion path exists but is off),
  zero-cost hook dispatch, and no main-thread console/log I/O.
- Physics queries dominate the native share — plan on PhysX 4.1 (or a compatible query layer) and
  measure against the vanilla raycast oracle already built.
- Protocol is the gating risk: outbound entity state is tractable (protobuf + small message enum +
  shared save codec), but transport (RakNet fork), handshake/EAC/encryption and client→server
  messages have no local evidence yet. Next recon should target `Facepunch.Network`,
  `Facepunch.Raknet`, `Network.Message.Type`, `ServerMgr` handshake (`ServerMgr.cs:2057` region),
  and `ProtoBuf.PlayerTick`.
- Plugin compat: ~3.4k symbols to run half the popular plugins; consider a hook-name-compatible API
  in Rust first, and a C# shim (hosted CLR) as a separate, later layer.
