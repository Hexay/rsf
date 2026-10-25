# Grass, flowers and splat rocks (rsf-game `src/grass/`)

How the Rust client grows its ground foliage, and how rsf-game reproduces it. Sources: the
client's bundles (read with `rsf-assets-scan --scripts` and `rsf-shader-dump --compute/--extract`),
the server decompile's stripped client classes (`FoliagePlacement`, `FoliageGrid`, `SpawnFilter`,
`DecorSpawn`), and the DXBC of the `FoliagePlacement` compute shader and `Core/Foliage`.
Dumps go under `out/client/grass/` (never tracked).

```
rsf-assets-scan --scripts FoliagePlacement,FoliageGrid,FoliageSpawn,DecorSpawn > out/client/foliage.txt
rsf-shader-dump --compute FoliagePlacement --out out/client/grass/dxbc
rsf-shader-dump --extract "Core/Foliage" --keywords _FOLIAGE_INSTANCING_ON --out out/client/grass/dxbc
```

## Data

- Not in TerrainConfig. The "Procedural Map" scene (`BuildPlayer-Procedural Map.sharedAssets`)
  has 142 `FoliageSpawn` components, each naming a `FoliagePlacement` ScriptableObject
  (`assets/content/properties/foliage_v3/…`, `foliage_procmap_v3/…`; 274 exist in the install).
- `FoliagePlacement`: `Density` (instances per 1 m cell; the fraction is a probability),
  `HeightOffset`, `Filter` (`SpawnFilter`: splat / biome / topology any-all-not masks),
  `FilterCutoff`, `FilterFade`, `FilterScaling`, `RandomScaling`, `Range` (min, max), `RangeFade`,
  `DistanceDensity` (not read by the kernel), `DistanceScaling`, `material`, `mesh0..2` (LODs;
  artists often reuse `_LOD1` as mesh0).
- `FoliageGrid` (world prefab): `CellSize` 20, `FoliageShadows` On, `foliageCompute` =
  ComputeShader "FoliagePlacement" (kernels `CSMain`, `CSClearInstanceData`, `CSCellPop`,
  `CSClearPopulationBuffer`). Grass shadows are off unless the developer convar
  `graphics.grassShadowsEnabled` (default false) is set, so rsf-game casts none.
- Materials: grass and flowers are `Core/Foliage` (`ground_plants_*_inst`, keyword
  `_FOLIAGE_INSTANCING_ON`); splat rocks are `Rust/Standard` with `_BIOMELAYER_ON`
  (`_BiomeLayer_TintSplatIndex` 6 = Stones).

## Placement (CSMain, one thread per 1 m cell around the camera)

Per cell `(cx, cz)` (integer Unity world coords, centre `+0.5`):

1. Skip if outside the frustum (2 m margin) and farther than 2 m; skip if the hole mask has a
   value >= 0.1 at the centre or 2 texels diagonally.
2. Layers at the centre: topology (RGBA8 = the int32, point), biome (point; the first channel
   equal to the max, Jungle when `1 - sum >= max`), splats (bilinear), simplex noise at
   `0.05 * xz`: t³ kernel, amplitude 32.99, `n * 0.5 + 0.5`; corner gradient angle =
   `hash2(bits(floor x), bits(floor z)) * 2π / 2³²` (hash of the float bit patterns).
3. `seed = hash2(cx, cz)`, `hash2(x, y) = ((x * 0x5f356495) ^ (y * 0xe336beb9)) * 0x5f356495`.
4. Per placement, RNG = PCG hash split as `out(s)` then `s = s * 747796405 + 2891336453`;
   `s0 = seed ^ placementSeed`:
   - `r = out(s0) / 2³²`; `D' = Density * fade(d)`; count = `max(int(D'), 1)` if `r < D'` else 0.
   - topology any/all/not, then cutoff = `FilterCutoff + FilterFade * out(s1)`, range fade =
     `RangeFade * out(s2)`; biome mask; splat factor = saturated sum of the masked splats (1 for
     any); reject if factor < cutoff or `noise * factor` is outside `Range ± rangeFade`.
   - Instances from `s1`: x offset, z offset, scale `1 ± RandomScaling`, yaw fraction, each one
     draw; scale times `lerp(FilterScaling, 1, factor)` when FilterScaling < 1, times the fade
     shrink `saturate((fade - r/D') / (1 - r/D'))`.
   - Position = cell corner + offsets, on the terrain height, plus `normal * HeightOffset`.
5. `fade(d) = smoothstep(30 → _quality)` of camera distance; `DistanceScaling` widens (x, z
   only) by `1 + saturate(d / _quality) * (DS - 1)`.

Instance record (24 B): x, z, half y, half yaw, half normal x/z, half scale with and without
distance scaling, packed placement/sub-mesh ids. The vertex shader builds the frame from
up = `normalize(nx, 1, nz)`, X = `normalize(cross(up, (-cos θ, 0, sin θ)))`, Z = `cross(X, up)`.

## Shading (Core/Foliage deferred pass)

- Albedo = `_BaseColorMap.rgb` times `_BaseColor` gamma-encoded in the shader (`cb0[299].yzw`,
  confirmed by the shader oracle, `out/oracle/FINDINGS.md`); rsf-game multiplies by
  `encode(serialized _BaseColor)` (about 0.37 on ground plants), which matched the captures, in
  grass and prefab foliage alike (`material::base_color_multiplier`). Unity's documented upload
  (Color properties linearised; `_BaseColor` is a plain Color, no `[HDR]`/`[Gamma]`; evidence
  against the calibration: `out/oracle/FINDINGS.md` § Core/Foliage) would give the serialized value
  (about 0.11): prefab ground plants used that until 2026-10-23 and rendered near black on
  spawn_square (ΔE 15.9 → 12.6 with the switch). alpha =
  `saturate(map.a * edge)` clipped at `_OpacityMaskClip + 0.001`; edge = view-angle mask
  `saturate(|V·N| * 1.5 * (1 + 2c) - c) * 0.75 + 0.25`, c = `_EdgeMaskContrast`.
- `_TintEnabled`: albedo and translucency times `lerp(_TintColor1, _TintColor2, h)`,
  h = `frac(sin(dot(pivot.xz, (12.9898, 78.233))) * 43758.5453)`.
- Roughness = `_Roughness * translucencyMap.a`; F0 = `0.08 * _Specular`; occlusion =
  `lerp(1, vertex alpha, _VertexOcclusionStrength)` (default 0: full strength turns tall grass
  black); translucency = map × `_Translucency`.
- Wind: Unity terrain-style smooth triangle waves (1.975, 0.793, 0.375, 0.193) over the scene's
  wind zones, plus the player displacement texture.

## rsf-game

- `rules`/`layers`/`place`: the kernel on the CPU, per 16 m chunk on rayon threads; chunks
  within the fade distance (`--grass-distance`, default 50) stream around the camera
  (`stream`). Placement is camera-independent: each instance keeps `r`, density and its index,
  and the vertex shader applies the distance fade, shrink and distance scaling per frame.
- `render`: one `GrassDraw` per (chunk, placement), drawn instanced in the transparent 3D phase
  (alpha-tested, depth-writing) through bevy_pbr's mesh-pipeline view bindings, so lights,
  shadows received, fog and tonemapping match the rest of the scene.

## Results (2026-10-19, map 1000/12345)

- Load 2.1 s on a rayon thread (142 placements, 13 materials, 202 LOD meshes, 8.9k vertices);
  ~40-55k instances within 50 m.
- Frame time (1280x720, `--screenshot --frames 300`): hill 7.55 → 6.30 ms mean (noise), beach
  8.15 → 8.41 ms.
- Against run1's vanilla frames (live, same binary, `--no-grass` vs grass): beach_sea ΔE mean
  37.3 → 35.3, SSIM 0.398 → 0.448, edge F1 0.510 → 0.515; spawn_square flat (31.9, 0.28).
  Patches (beach grass, heather, tall grass by the wall) sit where vanilla's do; ours are
  denser and taller. hill_slope/beach_inland: the harness can't align vanilla's frames at any
  heading 230-260 / 100-130 (NCC < 0.2), so only visual comparison.

## Not reproduced (assumptions)

- Traced since (research/il2cpp/grass.md): `_quality` = `grass.distance × (0.5 + 0.5 ×
  saturate(grass.quality / 100))` (the user's `client.cfg` → exactly 50 m, so `--grass-distance`
  is `_quality`, not `grass.distance`); vanilla has NO grass LOD: every placement draws mesh0 at
  all distances, so the 30 % / 60 % LOD steps (`grass/stream.rs`) are wrong; the 80-byte
  `_placements` entry is a field-for-field copy of FoliagePlacement; seeds confirmed. Not ported:
  the deep-sea biome bit and the shader's `_maxDist` (absent from our kernel dump).
- Vanilla's vertex shader also bends and squashes grass by the player displacement texture
  (`grass.displacement`; FoliageDisplacement quads, the player's sits in the nested player model)
  and, past 35 m, by `saturate((d - 35) / 40)` (flat at 75 m: 85.5° bend, height x 0.6): not
  ported, so grass right at the camera stands where vanilla's is pushed down. The `_BaseColor` upload (serialized vs linearised) is
  calibrated, not read; see Shading.
- Instances also grow on terrain under map prefabs (rock outcrops): vanilla's hole/placement mask
  source is runtime-built and not reproduced.
- Wind zones and the displacement texture are not read: a fixed gentle sway. Translucency and the
  hole mask's real source (ours: the map's alpha layer) are approximations.
- `DecorSpawn` (rocks, sticks from `ResourceFolder` prefabs, `PatchCount`/`PatchSize`/clusters)
  is a separate CPU system in IL2CPP code: not drawn.
