# Parity tooling plan — acacia/bdsre methods mapped onto Rust (2026-10-17)

Source inventory: acacia (Bedrock client/bot crates), bdsre (BDS decompiler/indexer), sapling
(Bedrock server built on both). Detail of what each tool does is in the Explore report this was
written from; this doc is the Rust-side plan.

## What changes because the Rust server is Mono

| Bedrock (native, stripped) | Rust (Mono, full metadata) |
|---|---|
| bdsre: pattern xrefs, RTTI, entt hashes, r2ghidra pseudo-C, `.pdb` name porting | `ilspycmd -p` gives real C# with real names; Mono.Cecil gives exact xrefs |
| `port`: fingerprint labels across builds | key by full method name, diff decompiled bodies |
| minecraft-data `protocol.json` (third-party, needs overrides) | protobuf classes in `Rust.Data.dll` are the schema itself (report 09) |
| java-truth: run Mojang's jar headless | headless load fails on Unity calls — run truth dumps **inside** the real server via Harmony (the `probe/` pattern) |
| BDS strict movement → `CorrectPlayerMovePrediction` | Rust AntiHack (noclip/speed/fly) violations with strict thresholds = server's own movement verdict |
| behaviour packs (`actiontest`) | Harmony instrumentation mod printing the server's view |
| mitm proxy over RakNet/NetherNet | phase 1: in-process Harmony tap on the network layer (no transport needed); phase 2: real proxy once our transport crate works |

## Tools, in build order

Naming: `rsre` (Rust-server RE) for the static side, by analogy with bdsre. .NET-metadata tools are
C# (.NET 9 + Mono.Cecil); everything consuming their output is Rust.

### 1. `rsre decomp` — full decompile + method index per build
- `ilspycmd -p` of Assembly-CSharp, Rust.Data, Facepunch.Network, Rust.Global, Rust.World, … into
  `out/decomp/<build>/` (gitignored — Facepunch's code).
- Index: `out/decomp/<build>/methods.json` = full method name → body hash, file:line.
- `rsre diff <old> <new>`: added / removed / changed methods and types, filterable by namespace.
- Generalises rust-seed-reversal's `decomp:snapshot/diff` (worldgen-only today).

### 2. `rsre xref` — Cecil queries (bdsre `refs/callers/uses` equivalent)
- `callers <Type.Method>`, `callees`, `reads/writes <Type.field>`, `convars` (all `[ServerVar]`
  with defaults), `rpcs` (all `[RPC_Server]` handlers → the client→server RPC surface),
  `subclasses <Type>`, `strings <regex>`.
- Answers scope questions fast: "what touches `health`", "every RPC a client can send".

### 3. Port ledger — `#[port("BaseCombatEntity.Hurt")]` on every ported Rust fn
- `rsre ledger`: joins ledger tags with the method index; on update, lists ported methods whose
  C# body changed. Same role as `decomp:rot`, keyed by method instead of quoted text.
- Coverage report: ported / total per subsystem.

### 4. `truth` — in-server data extractor (Harmony mod, java-truth pattern)
- Runs inside the real server after load; dumps JSON per build: items + blueprints, loot tables,
  building grades + protection, prefab manifest + StringPool, convars + defaults, decay/upkeep
  tables, damage/protection properties, NPC/spawn populations.
- `rsf-data` codegen consumes it (Pumpkin's `pumpkin-data` lesson: never hand-edit generated data).
- Complements `rustmap-assets` (bundle-side data that needs no running server).

### 5. Protocol codegen + strict decoder (acacia codegen pattern)
- Generate Rust codecs from `Rust.Data.dll` (report 09 picks the method); `overrides.json` with a
  reason + evidence per entry, failing loudly if the target moves.
- `decode_strict`: reject trailing bytes, unknown enum values, out-of-range lengths.

### 6. `tap` — packet capture on vanilla (acacia-mitm role)
- Harmony on the network send/receive path (exact targets from report 08/10), both directions,
  pre-encryption. JSONL: `t, conn, dir, msg, raw`.
- `capcheck`: decode → re-encode every captured message, fail on any byte diff.
- `capdiff`: vanilla vs ours for the same headless-client script (missing/extra messages, order,
  cadence, field values).
- Free extra source: RustRelay (official spectator stream).

### 7. Oracles and regression (physics loop pattern)
- Instrumentation mod: prints the server's own view (inventory, health, entity state, per-tick
  player state) on command — the `actiontest` equivalent.
- Movement: headless client fuzzes inputs against vanilla with strict AntiHack, records violations;
  offline replay against our movement code; `hyp`-style env toggles; pinned mismatch counts in CI.
- FakeServer: replay a recorded vanilla session to test the headless client offline.

### 8. Evidence ledger
- `docs/truth/<subsystem>.md`: each rule CONFIRMED / WRONG / MISSING with source (DECOMP file:line,
  TRUTH dump, TAP capture, ORACLE run) and confidence — sapling's `block-rules.md` discipline.

## Order and why

1. `rsre decomp` + index — everything else reads it.
2. `truth` extractor + protobuf codegen — unblock the data and wire layers of server and client.
3. `tap` + `capcheck` — validate the codecs on real traffic before building on them.
4. `rsre xref` + port ledger — needed once porting gameplay starts in earnest.
5. Oracles / FakeServer — once the headless client can join.
