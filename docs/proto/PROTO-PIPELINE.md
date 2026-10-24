# ProtoBuf pipeline — wire-identical Rust codecs per game build

Step 2a of the parity tooling (`research/11-parity-tooling.md` §5, design `research/09-protobuf-pipeline.md`).
Every `IProto` message in a build's `Rust.Data.dll` becomes a Rust struct whose decode, encode and
delta encode reproduce the game's bytes and exceptions. Results below are from 2026-10-17.

```
Rust.Data.dll ──protoschema (C#, Cecil)──▶ data/schema/<build>/schema.json ──protogen (Rust)──▶ crates/rsf-proto/src/generated/
                                                   │                                          │
                                         protoschema diff (changelog)             tests/sav_gate.rs (byte-exact on a real .sav)
```

| Piece | Path | Rules live in |
|---|---|---|
| Schema extractor + differ | `tools/protoschema/` (+ `.Tests`) | `tools/protoschema/README.md` |
| Schema per build (checked in) | `data/schema/<build>/schema.json` | same README, "schema.json" |
| Code generator | `tools/protogen/` | this file, "Codegen" |
| Runtime + generated code | `crates/rsf-proto/` | this file, "Wire rules" |
| .sav capture | `tools/proto-sav.ps1` | its header |

## Regenerating for a new build

1. `protoschema extract <install-or-archive>` → `data/schema/<build>/schema.json` (≈2 s). Any IL shape the
   extractor does not recognise fails the run with the type and IL offset; fix the extractor, never the JSON.
2. `protoschema diff data/schema/<old>/schema.json data/schema/<new>/schema.json` — the protocol changelog.
3. `cargo run -p protogen -- data/schema/<build>/schema.json` — clears and rewrites `generated/`
   (440 files, ≈18.6k lines for 25675327), then rustfmt. Output is deterministic: two runs hash identically.
4. Capture a `.sav` from that build (`tools/proto-sav.ps1 -ServerDir <install>`; boots on a throwaway
   identity and ports 28925-28927, copies the 6th autosave to `out/proto-sav/<build>.sav`, kills the
   server, deletes the identity), then run the gate with `RSF_PROTO_SAV` set.

## Wire rules the runtime reproduces

Reader (`reader.rs`, `message.rs`):
- u32 varints: at most 5 bytes, the 5th ≤ 0x0F; u64: at most 10, the 10th ≤ 1. Bool bytes must be 0/1.
- String/bytes lengths are checked against the remaining buffer (`ReadLength`); nested-message lengths are
  not — overrunning surfaces as `ReadPastLimit` / `EndOfStream`. Strings decode lossily (U+FFFD).
- Top-level `Deserialize(stream)` stops at end or a 0x00 key byte (`Message::decode`); saves read entities
  by exact length (`decode_exact`), where 0x00 is just field 0 and is skipped as unknown.
- Known field < 16 with the wrong wire type: order-checked, then skipped. Known field ≥ 16 with the wrong
  wire type: **neither read nor skipped** (its payload is parsed as the next key). Unknown fields: skipped.
  All three count in `Reader::unknown_fields`.
- `Limits::NONE` (default, saves/demos) vs `Limits::rpc()` (4096 field ops, field-order validation,
  non-finite floats rejected — what the server applies to inbound RPC/Tick/Ready). Repeated-element
  budget is separate (`repeated_elements`). Validation off means `last` is not even updated.
- Merge semantics: a null class sub-message gets a fresh **non-delta** decode; a set one is merged with the
  caller's `delta`. Value-type sub-messages (Unity vectors, Half3 …) merge in place; their non-delta decode
  resets them first. Fields with a proto2 default are reset to it on non-delta decode (`begin_merge`),
  e.g. `AppCameraRays.timeOfDay = 1`, `SpawnOptions.respawnState = 1`. Lists append, never clear.

Writer (`writer.rs`, generated `encode`):
- Keys are the precomputed bytes. int32 and enums are sign-extended to 10-byte varints. Ids
  (`NetworkableId`, `ItemId`, `ItemContainerId`) are plain u64 varints.
- Nested messages reserve `reserve` bytes (1, 2, 3 or 5) and back-patch the length, padding a short varint
  with continuation bytes (`83 80 80 80 00` = 3 in 5). A body too long for a reserve < 5 is `ReserveOverflow`.
- Presence: scalars skip their default; strings/bytes/messages are written when non-null (`""` is written);
  `required` fields always, `RequiredMissing` when null; enums and some ints are written unconditionally.
- Unity `Vector2/3/4` and `Color` compare with Unity's approximate `==` (squared distance < 9.99999944e-11,
  in f32), so a vector of magnitude < ~1e-5 is "default" and not written. A `Ray` is written only when
  both origin and direction are non-default. Strings over 128 KiB of UTF-8 fail (`StringTooLong`).

Delta (`encode_delta`, `merge_delta`):
- Per field, from the IL: `changed` (≠ previous), `always` (ids, bools, some int64s, required messages,
  Ray, IProto structs), `nonDefault` (class sub-messages, bytes), and repeated elements.
- Nested class messages diff against `previous.F`; a null `previous.F` is `DeltaPreviousMissing` (an NRE
  in C#). **Repeated message elements are diffed against themselves**, so only their always-written
  fields survive — a generator quirk reproduced on purpose.
- `merge_delta` is `NetRead.ProtoDelta`: merge into a copy of the baseline with `isDelta = true`.

## Codegen (`tools/protogen`)

- One module per CLR namespace (`global`, `protobuf`, `protobuf_nexus`, `unityengine`, …), one file per
  top-level type with its nested types, flattened names (`Item/InstanceData` → `ItemInstanceData`).
  Name collisions fail generation.
- Types: class sub-message `Option<Box<T>>`, value message `T`, string `Option<String>`, bytes
  `Option<Vec<u8>>`, repeated `Vec<T>`, enums `struct E(pub i32)` with associated consts (any int32 is
  kept), ids `struct NetworkableId(pub u64)`. `Default` is all-zero — the C# `new T()`, not the proto2
  defaults, which apply only through decode.
- Every generated file names the schema path, build and DLL sha256 in its header.

## Verification (2026-10-17)

| Check | Result |
|---|---|
| protoschema on 25675327 | 499 messages (486 class, 7 struct, 6 external), 2206 fields, 7 enums, 3 id wrappers; 493 IProto types as report 09 counted |
| protoschema unit tests | 13/13 (PlayerTick, Item, Vector3, CreateBuilding, AppCameraRays, enums, diff, determinism) |
| rsf-proto unit tests | 16/16 (varint limits, bool, lossy strings, keys, padding, PlayerTick round trip + delta bytes, strict limits, Unity epsilon, wire-mismatch desync, self-delta, proto2 defaults) |
| **Gate**: `.sav` from 25675327 (6th autosave) | **856/856 entities byte-exact**, 0 unknown fields, 0 out of field order; 54 distinct Entity sub-messages present |
| Gate: first autosave of the same build | 876/876 byte-exact |
| Client demos (unknown, older build) | 37,236 / 37,237 Entities packets decode; 0 byte-exact; 1,743 unknown fields; 1 `InvalidBool` in `ModularCar` (Entity.62) |

Non-finite floats occur in real saves (5 entities per save); they decode under `Limits::NONE` and
round-trip, and would be rejected under `Limits::rpc()` — as in the game, which never limits save loads.

The demos use 1-byte length prefixes where 25675327 reserves 5 (e.g. `baseEntity`), carry fields the
schema lacks, and disagree on a `ModularCar` bool: they come from a build before the padded-prefix
generator, or from a non-vanilla server. Builds 24983602 and 25129933 already use padded prefixes
(Entity.baseEntity reserves 5 in both), so the recording build is older than both or modded [inferred]. They are a decode smoke test only.

## Schema changelog

`protoschema diff` 25675327 → 25902425 (live steamcmd build) and 25675327 → 26139947 (staging,
Unity 6000.3, network protocol 2635; the generated code's current target): **1 change** —
`+ ProtoBuf.LivestockAnimal 30 decayStarted: bool ser=nonDefault delta=always`.

The generated codecs target one build. Older captures stay decodable while the diff is additive:
with the 26139947 codecs, 25675327's `out/corpus/2026-10-19-vanilla-gather-realclient` (163,255)
and `out/tap/25675327-realclient` (79,428) are still 100 % byte-exact. A breaking change would need
the old schema regenerated into a checkout of that build's commit; nothing selects codecs at runtime.
For scale, 25129933 (protocol 288) → 25675327 adds 5 messages (`CritterAnimal`, `LivestockAcquaintance`,
`LivestockAnimal`, `LivestockNeed`, `PersistentTimer`), Entity fields 301/316, and 4 fields elsewhere.
Build 24253458 (protocol 287) predates `ValidateFieldOrder` in the generated code; the extractor rejects
it ("Deserialize has no ValidateFieldOrder"), as designed.

## Not verified

- Delta encoding beyond `PlayerTick`: a real client's 2193 + 9170 ticks re-encode byte-exact
  (docs/net/TAP.md, 2026-10-18; the first tick of a session is a full `Serialize`, a null-previous
  `WriteToStreamDelta`). No other delta-encoded message has been captured.
- Messages that never reach a save: only 54 of 218 Entity sub-messages (and their children) were
  round-tripped on real data; the rest rely on the IL-derived schema plus the shared codegen paths.
- Unity's `==` assumes f32 arithmetic in Mono; borderline vectors (|v|² ≈ 1e-10) could differ if Mono
  evaluates in double. Mono's UTF-8 replacement may differ from Rust's for some invalid sequences.
- `Ray` presence (both halves non-default) is hard-coded from the decompile, not re-derived from IL.
