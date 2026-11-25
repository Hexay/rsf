# Grass / foliage placement, CPU side (client 26140533 IL2CPP)

> Archived 2026-11-24: client-render trace record, idle since Oct 29; cited by rsf-game sources.

Traced with `tools/il2cpp/decomp.py` (Ghidra server). Decompiles live under
`out/il2cpp/26140533/trace/grass/` (untracked). Kernel references are to the 2026-10-19 DXBC dump
(`out/client/grass/dxbc/FoliagePlacement/k0_hex.asm`).

## Summary

- The 80-byte `_placements` entry is a field-by-field copy of the `FoliagePlacement` asset plus
  three runtime ints. Nothing is computed when it is filled. It is built once at init
  (`_allPlacements`). Each frame, a job copies the entries of the visible placements into
  `_placements` and puts each one's indirect-args slot at +0x48.
- `_quality` (the fade-out distance) = `grass.distance * (0.5 + 0.5 * saturate(grass.quality / 100))`.
  The fade still runs from 30 m to `_quality`. The convar defaults are quality 100 and
  distance 100, which gives 100 m. The user's cfg (quality 0, distance 100) gives **50 m**, so our
  default of 50 is right for that cfg. That is consistent with "100 m changed nothing": the
  `--grass-distance` we tried is `_quality`, not `grass.distance`.
- **There is no LOD.** FoliageGrid merges every placement's **mesh0** into one combined mesh per
  material, one sub-mesh per placement. mesh1 and mesh2 are never used, so the 30 % / 60 % LOD
  steps in our renderer are wrong.
- `grass.distance` also sets the frustum far plane to `distance - 2` m (the kernel tests it with
  a 2 m margin), the cell radius (`round(distance / CellSize)` 20 m cells), and a new uniform,
  `_maxDist = grass.distance`. `_maxDist` is not in our 2026-10-19 kernel dump.
- Seed confirmed. Entry +0x34 = `FoliagePlacement` +0x70 = Wang hash of `name.GetHashCode()`, set
  in `FoliageSpawn.Awake`. This is what `grass/data.rs::name_seed` already does. Cell seed and
  RNG are on the GPU and unchanged.
- Density = `Density * fade(d)` in the kernel. `DistanceDensity` is copied into the entry
  (+0x38), but the dumped kernel never reads it.
- The Assembly-CSharp string literals can be decrypted. I wrote
  `out/il2cpp/tools/declit.py <decomp.c>` (untracked). It parses each `%2a27ecf9` helper variant
  (an LCG per character: `k = k*mul + add`, then `byte = lo(ch) - (k>>s)` or `lo(ch) ^ (k>>s)`,
  decoded as UTF-8) and decrypts every literal passed to it in a decompile. It recovered all 17
  FoliageGrid shader property names.

## Placement entry (80 B, `FoliageGrid+%4c78cfc3`)

The ctor is `FoliageGrid+%4c78cfc3(FoliagePlacement, Int32)` at 0x1867fe340; offsets were checked
in its disassembly. "FP+x" is the raw offset in the `FoliagePlacement` object (Density = FP+0x18).

| off | type | source | kernel use |
|---|---|---|---|
| 0x00 | i32 | Filter.SplatType | splat mask (bits 0..7) |
| 0x04 | i32 | Filter.BiomeType | biome mask, -1 = any |
| 0x08 | i32 | Filter.TopologyAny | 0 rejects, -1 = any |
| 0x0c | i32 | Filter.TopologyAll | |
| 0x10 | i32 | Filter.TopologyNot | |
| 0x14 | f32 | FilterCutoff | |
| 0x18 | f32 | FilterFade | |
| 0x1c | f32 | FilterScaling | |
| 0x20 | f32 | RandomScaling | |
| 0x24 | f32 | RangeFade | |
| 0x28 / 0x2c | f32 | Range.x / Range.y | |
| 0x30 | f32 | Density | × fade(d) |
| 0x34 | u32 | FP+0x70 baseSeed | xor with cell seed |
| 0x38 | f32 | DistanceDensity | **not read** |
| 0x3c | f32 | DistanceScaling | `1 + saturate(d/_quality)*(DS-1)` |
| 0x40 | f32 | HeightOffset | `pos + normal*HeightOffset` |
| 0x44 | i32 | FP+0x78 | low 16 bits of the instance's packed id |
| 0x48 | i32 | ctor arg: indirect-args slot (0 in `_allPlacements`, set per frame) | `u1[5*slot+1]` atomic count, `u1[5*slot+4]` start |
| 0x4c | i32 | FP+0x7c | high 16 bits of the packed id |

Runtime `FoliagePlacement` ints: +0x70 is the seed; +0x80 is the placement index (FoliageSpawn.Awake
order); +0x88 is the master-mesh (material) index; +0x8c is the sub-mesh index. +0x7c is set by the
mesh builder to `combined.triangles[GetIndexStart(sub)]`, the first vertex of that sub-mesh, and is
only set for sub-mesh > 0.

## Per-frame flow

1. **Init** (FoliageGrid %23c234ff, 0x1867abd20; the only one of its 8 near-identical copies that
   is referenced):
   - one entry per placement goes into a NativeArray, which is uploaded to `_allPlacements`
     (GraphicsBuffer, stride 0x50);
   - `_placements` (stride 0x50) and its NativeList are created;
   - an IndirectDrawIndexedArgs buffer is created;
   - `_quality` is set (formula above);
   - the `_placementPopulations` buffer is bound for kernels CSCellPop and CSMain.
2. **Mesh build** (%3a2c083f, 0x1867defd0):
   - placements are grouped by `material` (IndexOf);
   - for each placement, `CombineInstance{mesh = mesh0, subMesh 0, identity}`;
   - `Mesh.CombineMeshes` runs per material, with one sub-mesh per placement;
   - it logs a warning when mesh0 has more than one sub-mesh.
3. **Update** (0x1867d9fa0):
   - cell radius `r = round(grass.distance / CellSize)` (CellSize = 20), giving a (2r+1)² cell
     window around the camera's cell;
   - frustum planes come from `GeometryUtility.CalculateFrustumPlanes`;
   - it schedules FoliageReadbackJob (CSCellPop per-cell counts via AsyncGPUReadback, `ushort[142]`
     per cell) and FoliageCollectJob.
4. **FoliageCollectJob.Execute** (0x1867ff000):
   - for each cell in the window whose readback is current and whose AABB passes the frustum
     test, it sums the per-placement counts and marks (master mesh, sub-mesh) bits;
   - `computeBounds` = the union of those cells' XZ rectangles;
   - for each used sub-mesh it writes the args (index count, start index, base vertex,
     startInstance = running total) and appends that placement's `_allPlacements` entry with
     +0x48 = args slot.
5. **LateUpdate** (0x1867c9110):
   - the list goes to `_placements`, plus `_placementsLength`;
   - frustum far plane = camera + forward·(grass.distance − 2), sent as
     `unity_CameraWorldClipPlanes`;
   - `_HoleShadowMaskParams` comes from TerrainHoleRenderer statics;
   - `_botLeftWS` = computeBounds min, with **w = DeepSeaManager flag** (the kernel then forces
     biome bit 0x20);
   - `_cameraWS` is the camera position (w 0);
   - `_bounds` = (2·ext.x, 2·ext.z, …);
   - `_maxDist` is set;
   - `Dispatch(CSMain, ceil(2·ext.x·0.125), ceil(2·ext.z·0.125), 1)`;
   - one `Graphics.RenderMeshIndirect` per master mesh.

## Quality convars (class `%f484ec…+%b4875e71`, statics; cctor 0x1862e7bc0)

The convar names are inferred from the defaults and from how each value is used. The convar
names themselves were not decrypted.

| static | default | use |
|---|---|---|
| +0x31 bool | true | gate on Update/LateUpdate/_quality (grass on) |
| +0x68 f32 | 100 | `saturate(x*0.01)` → `_quality` (grass.quality) |
| +0x6c f32 | 100 | metres: `_quality`, `_maxDist`, far plane −2, cell radius (grass.distance) |
| +0x00 f32 | 0.3 | not traced (not used by FoliageGrid) |
| +0x38 i32 | 8 | not traced |

## Evidence (VAs, 26140533)

- Shader-ID statics cctor `FoliageGrid+%37c294d9+%5107c464`, 0x1867fde90. The IDs sit at these
  offsets: 0x14c `_quality`, 0x1ec `_maxDist`, 0x1d4 `_placements`, 0x50 `_allPlacements`, 0x74
  `_placementsLength`, 0x210 `_placementPopulations`, 0x20c `_totalPlacementCount`, 0x48
  `_populationBufferLength`, 0x38 `_botLeftWS`, 0xbc `_cameraWS`, 0x34 `_bounds`, 0x98
  `_instanceData`, 0x124 `_IndirectArgsBuffer`, 0x19c `unity_CameraWorldClipPlanes`, 0x1f0
  `_HoleShadowMaskParams`, 0x10c `_PreviousVP`, 0x170 `_NonJitteredVP`.
- `_quality` SetFloat: FoliageGrid %001cb68f, 0x1867ab6f0 (39 call sites), and the init at
  0x1867abd20.
- `_maxDist` = `movss xmm2,[statics+0x6c]` → `ComputeShader.SetFloat` at 0x1867c9b7b. The
  dispatch constant 0.125 is at 0x18FEE6328.
- Seed: `FoliageSpawn::Awake` 0x18591a580.
- String decrypt helper example: `%2a27ecf9::%872e4048` 0x1866652a0 (mul −0xf386eaf, add
  −0x12e308c7, `- (k>>16)`).
- Watch out for decoys: FoliageGrid/FoliagePlacement have many same-size copies. Check
  `out/il2cpp/tools/ripref.py --call` before trusting one. Of the ~6 kB builders, only 0x1867defd0
  and 0x1867ad7d0 are called.

## Against GRASS.md and our code

- **Confirmed**:
  - the kernel semantics in GRASS.md §Placement, which the entry layout matches field for field;
  - 50 m for the user's cfg;
  - the seeds (`data.rs`);
  - `DistanceDensity` is unused.
- **Wrong**:
  - the LOD steps at 30 % / 60 % (`stream.rs` `LOD_STEP`, `lod_for`): vanilla always draws mesh0
    at every distance;
  - the "not found" CPU fill (now found);
  - "set by obfuscated code" (now read: `_quality` formula above).
- **Our code**: `--grass-distance` is `_quality`. It should be derived from grass.quality and
  grass.distance (defaults 100/100 → 100 m; user's cfg → 50 m).
- **Missed**:
  - the DeepSea biome override;
  - the far-plane clip at `grass.distance − 2` (no effect while `_quality ≤ distance`, which
    always holds since the factor is 0.5–1).

## Open questions

- Whether the current build's CSMain reads `_maxDist`. The binary sets it, but the 2026-10-19
  dump's cbuffer has no such field. Re-run `rsf-shader-dump --compute FoliagePlacement` on this
  install and diff it against k0_hex.asm.
- FP+0x78 (low 16 bits of the packed id): no writer found in the live code. FP+0x7c's role in the
  vertex shader is unread.
- Whether the rounding helper at 0x1808fcd00 is FloorToInt or RoundToInt, which decides
  `r = floor(d/20 + 0.5)` versus round.
- The convar name strings: running `declit.py` over the ConsoleGen registration would settle
  grass.quality / grass.distance (and +0x00 / +0x38) without inference.
