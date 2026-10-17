# protoschema — per-build ProtoBuf schema from Rust.Data.dll

Reads the generated SilentOrbit codecs in a build's `Rust.Data.dll` with Mono.Cecil and writes the
canonical IR `data/schema/<build>/schema.json` (derived interface facts; checked in). Step 5 of
`research/11-parity-tooling.md`; design in `research/09-protobuf-pipeline.md`. The Rust side is
`tools/protogen` → `crates/rsf-proto` (see `docs/proto/PROTO-PIPELINE.md`).

```
protoschema extract <server-or-archive-dir> [--build <id>] [--out <schema.json>]
protoschema diff <old schema.json> <new schema.json>
```

- `extract` accepts an install root, an archive root or a Managed dir. The build id follows rsre's
  rules (`tools/rsre/README.md`, "Build id"); the source file is linked from `tools/rsre/BuildInfo.cs`.
- `diff` prints a protocol changelog: messages, fields (any attribute), enum values, wrappers.
- Nothing is loaded or executed; Cecil only reads IL. Unity/Facepunch dependencies are resolved from
  the same Managed dir, and only for enum detection.

## What counts as a message

- **class / struct**: every non-interface type implementing `SilentOrbit.ProtocolBuffers.IProto`.
- **external**: a static `XSerialized` class with `Serialize(BufferStream, T)` for a foreign value type
  T (Unity `Vector2/3/4`, `Color`, `Ray`, `Facepunch.Nexus.Uuid`). T's members may be properties.
- **wrappers**: value types decoded via `ReadUInt64` that hold exactly one `ulong` (`NetworkableId`,
  `ItemId`, `ItemContainerId`).
- **enums**: only those some field references.

## Extraction rules (all asserted — an unrecognised shape fails the run)

From `Deserialize(BufferStream, T, bool)`:
- Arms are the code between consecutive `ValidateFieldOrder(ref last, <no>, <repeated>, ctx)` calls.
  Each known field has one read arm. Fields < 16 sit in the first-byte switch and also get a skip arm
  for a wrong wire type; fields ≥ 16 are matched on `key.Field` and read only when
  `key.WireType == <wire>` — otherwise nothing is consumed. One repeated default arm skips unknowns.
- The reader call plus the target member's CLR type give the type (`DecoderTypes.Map`); repeated ⇔
  `List<T>` ⇔ `ConsumeRepeatedElement`.
- The `if (!isDelta) { … }` preamble's constant stores are field **defaults** (proto2 `[default=…]`,
  e.g. `AppCameraRays.timeOfDay = 1`, and the zeroing of external vectors).

From `Serialize` and `SerializeDelta`, one block per value write — `[guard] [WriteByte tag…]
[GetRange(N)] [writer] [length back-patch]`:
- The tag bytes must spell (field, wire) from the decoder.
- `GetRange(N)` is the reserved length-prefix width (`reserve`).
- The guard (from the field's first load after the previous write to the tag) classifies presence:
  `"Required by proto specification."` → required; a load of `previous` → `changed`; any conditional
  branch → `nonDefault`; none → `always`. A non-zero default must appear in the `nonDefault` guard.
- A nested `SerializeDelta`'s last argument is `previous.F` (`deltaPrev: field`) or the loop element
  itself (`self`, every repeated message).

## schema.json

`{build, assembly, sha256, messages[], enums[], wrappers[]}`, sorted ordinally by name, fields by
number. Per field:

| key | meaning |
|---|---|
| `no`, `name`, `wire` | field number, CLR member name, wire type |
| `type` | `int32 int64 uint32 uint64 sint32 sint64 sfixed32 sfixed64 float double bool string bytes pooledBytes enum message` |
| `ref` / `wrapper` | the enum or message type / the id wrapper of a `uint64` |
| `repeated`, `required` | `required` fields are always written and throw when null |
| `ser` | Serialize presence: `always`, `nonDefault` (≠ default / non-null), `each` (repeated) |
| `delta` | SerializeDelta presence: `always`, `changed` (≠ previous, and non-null), `nonDefault`, `each` |
| `reserve` | length-prefix width for a nested message (1, 2, 3 or 5) |
| `deltaPrev` | `field` or `self`, for nested messages |
| `default` | present when a non-delta decode resets the field: the literal (`0`, `1`, `null`, `zero`) |
| `emit` | write position in Serialize/SerializeDelta (asserted equal); set on every field of a message whose writers are not in field-number order, else absent. 25675327: `ItemOwnershipAmount` (3, 1, 2), `DemoShot` (8 last) |
