# rsf-map

Reads a vanilla `.map` (port of `WorldSerialization.Save`/`ReadWorldData`). Replaces the former
external `rustmap-format` path dependency; only what the framework consumes.

## Byte layout

```
u32 LE   version          9 or 10
i64 LE   timestamp_ms     v10 only
...      LZ4Stream        lz4net container to EOF (not an LZ4 frame: no magic)
```

LZ4Stream chunk, repeated to EOF: varint `flags` (bit 0 = compressed; bits ≥2 = multi-pass,
unsupported), varint `original_len`, varint `stored_len` (only when compressed), then
`stored_len` bytes — a raw LZ4 block, or verbatim data.

The decompressed payload is a protobuf `WorldData`:

| field | type |
|---|---|
| 1 `size` | uint32 |
| 2 `maps` | `MapData { 1 name: string, 2 data: bytes }` |
| 3 `prefabs` | `PrefabData { 1 category, 2 id: uint32, 3 position, 4 rotation, 5 scale: Vector }` |
| 4 `paths` | `PathData { 1 name, 2 spline, 3 start, 4 end, 5–12 float, 13 splat, 14 topology, 15 nodes: Vector (repeated), 16 hierarchy }` |

`Vector` = `{ 1 x, 2 y, 3 z: float }`.

## Layers

Resolution is never stored: it's recovered from the byte length (`square_res`). Layout is
plane-major, `(plane * res + z) * res + x`, `z` north.

| layer | planes | bytes/texel |
|---|---|---|
| height, terrain, water | 1 | 2 (u16 LE) |
| topology | 1 | 4 (i32 LE) |
| alpha | 1 | 1 |
| splat | 8 | 1 |
| biome | 5 (4 pre-jungle) | 1 |

Biome's plane count is in neither the file nor the name; `biome_planes` picks the candidate that
makes the length a perfect square.
