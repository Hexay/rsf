# Rust-game server framework in Rust — research synthesis (2026-10-17)

Inputs: [01 local profiling](01-local-profiling.md) · [02 worldgen & tooling](02-local-worldgen-and-tooling.md) ·
[03 other local projects](03-local-other-projects.md) · [04 Pumpkin & peers](04-web-pumpkin-and-peers.md) ·
[05 protocol/auth/legal](05-web-protocol-auth-legal.md) · [06 modding & interop](06-web-modding-and-interop.md) ·
[07 Rust-language client](07-rust-client.md)

## Verdict

A Pumpkin-style from-scratch server is **technically feasible but capped**: it can only ever be a
*private, non-EAC, direct-connect* server (`server.secure 0`, players launch `RustClient.exe` and
`client.connect ip:port`). Server-side EAC validates via Epic using Facepunch's credentials, and the
in-game browser requires secure + encryption 2 (05). It also sits in an untested legal grey zone (ToS
bans reverse engineering "unless permitted by law"; no precedent either way).

A Harmony bridge running on vanilla `RustDedicated` keeps EAC, the browser, real players and the legal
cover Oxide/Carbon enjoy. It is not just a stepping stone — it is the product most server owners can
actually run. **Build the shared Rust crates once, ship the bridge first, grow the from-scratch server
behind it.**

## The evidence that shapes the plan

| Finding | Source | Consequence |
|---|---|---|
| Cost tracks *active* entities; inert entities ~free; GC ≈ 0 | 01 | "No GC" is not a selling point; win structurally |
| Largest single cost is already native (PhysX raycasts, NavMesh) | 01 | Porting hot paths "for speed" alone is weak |
| ~61% of Oxide dispatch is unsubscribed hooks; Carbon only patches subscribed ones | 01, 06 | Zero-cost dynamic hooks are table stakes, not a differentiator vs Carbon |
| Building collapse: unbudgeted 105 ms single-frame spike | 01 | First native module with a measurable win |
| Per-player cost scales with local *density* (3,470 vs 1,030 pairs/frame) | 01 | Interest management / visibility prefilter is the scaling lever |
| Net message = `byte0 - 140`, protobuf payloads; Facepunch publishes generated ProtoBuf classes (Rust.Polyfill) and RustRelay docs | 05, 07 | Payload layer is public; `.proto` → `prost` per build |
| Handshake, encryption levels, live transport (RakNet vs Steam Networking) undocumented | 05 | First unknowns to close; `server.netprotocol` answers transport |
| Protocol, prefab ids, item defs churn monthly (first Thursday) | 05 | A per-build extraction/codegen pipeline precedes everything (Pumpkin's `pumpkin-data` lesson, 04) |
| Server is Mono; client IL2CPP | 06, 07 | Server decompiles cleanly — the oracle for every port |
| P/Invoke measured ~4 ns over managed in-process (web estimate was 20–100 ns); Unity APIs main-thread only; unguarded native panic kills server | 06, [spike](../docs/spike/INTEROP-SPIKE.md) | Bridge = per-tick snapshot in, command buffer out; `catch_unwind` every export |
| Vanilla needs a real Steam ticket per connection | 07 | Bot swarms only against our own server (dev auth mode) |

## What already exists locally

- `rust-seed-reversal/worldgen` — bit-exact worldgen + `.map` writer for build 25675327 (still needs
  `RustNative.dll` for base layers) (02).
- `viewer/crates/rustmap-assets`, `rustmap-format` — bundle/prefab/stringpool/collider reader, `.map` I/O (02).
- GJK/OBB, Unity-exact float modes, bit-exact PhysX mesh raycast; PhysX 4.1 source in `C:\Users\Hexay\src\PhysX` (02).
- `probe/` Harmony mod template + decomp pipeline (`task decomp:snapshot/diff/rot`, ilspycmd pinned) (02).
- `server-profiling` (`svprof`) — RCON driver, perfsnapshot aggregation, `.dem` reader, load plugins (01).
- `sapling` (Bedrock server: per-shard thread + `bevy_ecs`, handler-trait plugins, message passing) and
  `acacia-raknet` (sans-IO RakNet) — an architecture and transport you've already built (03).
- `talos` — Harmony plugin ↔ Rust gateway over WS (out-of-process pattern) (03).
- Method: decomp first → capture live → score offline bit-exact → control that must fail (02).

## Architecture

```
                 ┌───────────── shared crates (build once) ─────────────┐
                 │ rsf-data     per-build codegen: stringpool, prefabs,  │
                 │              items, RPC ids, .proto → prost           │
                 │ rsf-proto    message framing + codecs (net and .sav)  │
                 │ rsf-world    worldgen (existing), .map, terrain query │
                 │ rsf-physics  GJK/OBB/raycast (existing), later broadphase
                 │ rsf-assets   rustmap-assets (existing)               │
                 └───────┬───────────────┬────────────────┬──────────────┘
                         │               │                │
          Track A: bridge │   Track B: bot │  Track C: server│
     Harmony mod (C#) ⇄ cdylib │ headless client │ from-scratch (private)
     dynamic typed hooks       │ azalea-shaped   │ sapling/Pumpkin-shaped
     snapshot in / cmds out    │ load + diff     │ sync tick, async net
     wasm host for 3rd party   │ testing         │ ECS data plane
```

Tick model for C (from 04): fixed-rate synchronous tick (ingest → simulate → build outbound); network,
disk and plugins async on Tokio; batch work on Rayon; channels, not shared locks; gameplay systems named
after the C# methods they port so they stay diffable against the decomp.

Plugin model for A and C: first-party modules linked natively; third-party as wasmtime components
receiving coarse events only (never per-entity-per-tick); Oxide-compatible hook names as the migration lever.

## Roadmap

**Phase 0 — close the unknowns, build the data pipeline (weeks)**
1. On the staging server: read `server.netprotocol`; test `RustClient.exe` and EAC launch against `server.secure 0`.
2. Enable RustRelay locally; capture decoded packets + stringpool/manifest dumps.
3. Extend decomp snapshot to `Facepunch.Network`, `Facepunch.Raknet`, `Rust.Data`, `ServerMgr`, `Network.*`;
   archive `RakNet.dll`/`libsodium.dll` per build.
4. `rsf-data`: Polyfill → `.proto` → `prost`; verify byte-identical round-trip against `.dem`/`.sav`.
5. Harmony packet-capture mod (both directions, pre-encryption) — the netcode oracle.

**Phase 1 — Track A bridge MVP**
- Typed allocation-free hooks patched on subscribe; csbindgen cdylib with `init/tick/on_event/shutdown`;
  hot reload via copy-and-load; `catch_unwind` on every export.
- First native modules where 01 shows structural wins: budgeted building collapse, stability mirror
  graph, density-aware visibility prefilter. Measure with `svprof` against vanilla and Carbon.

**Phase 2 — Track B headless client**
- `rsf-proto` + forked `ruknet`/`acacia-raknet`; join, decode entities, send ticks.
- Differential tests vs RustRelay/packet captures; swarm load tests against Track C with dev auth.

**Phase 3 — Track C server, milestone ladder**
1. *Spectator server:* client connects, loads a worldgen map, sees static entities.
2. Movement + server-authoritative player state. 3. Items/inventory/loot. 4. Building + stability.
5. Combat + hit validation. 6. NPC AI/navmesh. 7. Saves (`.sav` shares the entity protobuf).
Gameplay parity is the long tail and drifts monthly — the same lesson Pumpkin is still living (04).

## Risks

- **Monthly churn** — mitigated only by automation (decomp diff + codegen + oracle re-capture within hours).
- **Legal** — keep private; ship no Facepunch code/data, extract from the user's install at runtime;
  porting from disassembly is not clean-room (02); legal advice before anything is public. Carbon is
  GPL-3.0 — never copy its code.
- **Carbon competes with Track A** — differentiator must be Rust-language mods + measured wins, not hooks.
- **Physics parity** — unsolved by every peer; Track C needs PhysX-equivalent queries eventually.
- **Asset leakage** — `viewer/web/public/prefabs/` holds baked game meshes; never deploy that bundle (07).
- **Secret hygiene** — a `talos.cfg` with a JWT sits in a steamcmd `HarmonyMods/` folder (02).

## Direction change (2026-10-17, supersedes the track order below)

- **Goal:** something cool, private (non-EAC, direct-connect) servers are fine; reach gameplay
  parity, then approach Facepunch to make it official.
- **Bridge (Track A) stopped.** Wasm hooks cost ~0.5 µs vs a direct C# call, plugin code isn't
  the bottleneck, and the wins profiling found are algorithmic — C# Harmony does them as well.
  Kept: the WIT/wasmtime mod host (moves into the server's plugin system) and Harmony as the
  capture oracle against vanilla.
- **Build Track C (server) and Track B (headless client) together;** swarms of headless clients
  are the server's test and load harness.

Milestone 1 scope and architecture decisions: `docs/design/M1.md`.

### Phase 0 desk findings (reports 08–11)

- Network protocol **2634** (289 is the save protocol); insecure via `+server.encryption 0`
  (`server.secure`/`server.eac` don't exist on this build). Vanilla always validates Steam tickets.
- Transport: RakNet by default (Facepunch fork ≈ stock 4.x; protocol 6, MTU 1400) — adapt
  `acacia-raknet` behind a Rust profile (10).
- Handshake, message ids (+140), encryption levels, minimum spawn set: (08).
- Protobuf: extract schema from `Rust.Data.dll` with Cecil; own Rust codegen, not prost — delta
  encoding, padded length prefixes, unpacked repeats, strict-decode limits (09).
- Parity tooling plan and build order: (11).
- Open: does `RustClient.exe` join a non-secure server, and does the client choose transport from
  the server's `pt` query tag — both need a real client.

## Decisions (settled 2026-10-17; 1, 2 and 4 superseded above)

1. **Track order:** bridge first (Track A).
2. **MVP goal:** mod API end to end — a Rust-written mod handles player-connect / entity-spawn /
   take-damage, sends chat, spawns an entity, hot-reloads. Perf modules come after, on the same API.
3. **Mod ABI:** C# loads one Rust host cdylib; the host runs mods as wasmtime components with a
   versioned WIT API. First-party perf code links into the host natively.
4. **Coexistence:** vanilla + HarmonyMods only for the MVP; hooks designed not to collide with Oxide IL
   patches or Carbon Harmony patches; coexistence test in phase 1b.
5. **Hook API:** Oxide event names and semantics (cancel/modify), as typed WIT records — not `object[]`.

Still open (defaults assumed unless changed): private repo; Windows dev + Linux target from day one;
new workspace here, reusing `worldgen`/`rustmap-assets` by path dependency only when Track C needs them.
