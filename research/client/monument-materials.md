# Monument materials: spawn_square wall/curb vs vanilla (2026-10-29)

Scene spawn_square (Unity cam (30, 6.23, 45), yaw 180, noon, 1366x768). Ours
`out/state/26140533/run4/ours-shots/spawn_square.png`, vanilla
`out/fidelity/shot-foliage-doc/vanilla/spawn_square.png`; crop of both:
`out/oracle/monument/wall_vanilla_vs_ours_crop.png`.

## Verdict

The materials are not the problem. The blue tint comes from the **lighting**: our sky reflection
probe is a CPU sky with nothing in it, while vanilla's probe is a camera render of the world.
The extra bricks come from **geometry/LOD** (see § Geometry).

## Which materials

| part | material | shader | vanilla variant keywords (gputap seq) |
|---|---|---|---|
| wall slab + brick pillar | `brick_wall_b_plasterblend` (base brick_wall_c, layer plaster_a, mask brick_wall_c_mask × vertex A, factor 16, falloff 24) | Rust/Standard Blend Layer | `INSTANCING_ON _DETAILBLENDLAYER_ON LIGHTPROBE_SH _BASELAYER_ON _DETAIL_METALLICGLOSSMAP` (435/439/440) |
| wall cap | `concrete_trim` | Rust/Standard | `_MATERIALTYPE_STANDARD _EMISSIONMODE_DEFAULT _PARTICLELAYER_ON` (436/437/441/442) |
| in the scene, Blend Layer | `concrete_a_bld` | Rust/Standard Blend Layer | material lists `_DETAILLAYER_ON _DETAIL_MULX2`, but no drawn Blend Layer variant carries them |

- `_DETAILLAYER_ON`/`_DETAIL_MULX2` on concrete_a_bld and `_DETAIL_MATGLOSSMAP` on the
  plasterblend are leftover material keywords. The compiled variants vanilla drew don't have
  them (`out/state/26140533/run4/vanilla-gpu/spawn_square.json`, draw keywords). So
  `material/blend.rs:58` ignoring them is correct.
- G-buffer on the wall, ours vs vanilla capture (`out/fidelity/vanilla-20261025-1414/export/spawn_square/passdiff-replay`,
  8-bit means): diffuse (125,116,103) in both, smoothness 58 in both, occlusion 251 in both,
  F0 matches. The low texture mips (statediff "streaming") don't change these means.
- Light accumulation does differ: vanilla (153,148,139), ours (154,153,151). Per channel,
  light/albedo slopes are ours/vanilla R 1.07, G 1.20, B 1.32 on the wall. Terrain and rock
  show the same pattern. Frame-wide light accumulation: r 1.017, g 1.068, b 1.168
  (passdiff-replay `report.md`).

## Root cause 1: the reflection probe (blue, flat, low contrast)

RRP's indirect diffuse is `albedo × (SH + probe(R, mip 6)) × occ`
(`crates/rsf-game/assets/shaders/rrp_indirect.wesl:25`; vanilla `DeferredIndirectLighting`
reads `global_SkyReflection` = "Primary Reflection Probe", 64² RGBA16F cube, gputap seq 790).
SH L0 is tiny and identical on both sides (0.023, 0.033, 0.052). So the probe's colour along R
dominates the ambient light.

- **Ours**: `sky/envmap.rs:26-43` fills the cube from `scatter::color` alone. Below the
  horizon it fades from the bright horizon colour to TOD GroundColor (`scatter.rs:115-126`).
  It has no clouds, no terrain and no hills.
- **Vanilla**: the probe is a `ReflectionProbeEx` camera render (see research/il2cpp/water.md
  for the ReflectionProbeEx setup). It contains clouds and the world. Captured cube
  (RenderDoc draw 4715 t12, `out/fidelity/vanilla-20261025-1414/export/spawn_square/draws/4715/tex/ps-t12-*`;
  as exr: `out/oracle/monument/vanilla_sky_cube.exr`):

| face (mip 6 mean) | vanilla | ours | note |
|---|---|---|---|
| +Y | (0.45, 0.71, 1.07) | (0.09, 0.18, 0.42) | vanilla's cloud-lit zenith is brighter and whiter |
| -Y | (0.16, 0.12, 0.06) brown | (0.34, 0.49, 0.66) | vanilla shows the terrain under the camera |
| +Z (the wall's R) | (0.39, 0.55, 0.75) | (0.40, 0.66, 1.06) | lower half: vanilla (0.27,0.33,0.41), ours (0.55,0.85,1.17) |
| -Z (grazing ground's R) | (0.22, 0.23, 0.23) grey | (0.46, 0.75, 1.13) | vanilla shows the hill ahead |

**Experiment, done with only this input swapped.** `shader-oracle reference` was run on the
same dump (`ours-replay/passes/spawn_square`) twice: A with our `sky_cube.exr`, B with
vanilla's cube (`out/oracle/monument/{A,B}`, crop `A_vs_B_present_crop.png`). Wall
light/diffuse G/R and B/R:

| run | G/R | B/R |
|---|---|---|
| A (our probe) | 1.35 | 1.92 |
| B (vanilla's probe) | 1.17 | 1.40 |

The wall's present colour goes from (105,117,131) to (99,98,98), and the brick edge from
(82,90,104) to (66,57,55). Terrain and curb move the same way. The whole blue cast on the
wall and curb, and the flattened grime, is the probe term.

The fix is not a constant. Vanilla's below-horizon colour depends on what is in view: brown
ground, grey hill, blue-grey distance. The probe needs to be rendered from the scene: terrain,
large prefabs and the cloud sky into a 64² cube at the camera, then box/GGX mips.
ReflectionProbeEx's culling mask, update cadence and convolution are untraced
(research/il2cpp/water.md § Open questions). This is a feature, not a one-line fix, so it is
**not changed here**. Earlier notes flagged "probe without clouds" (docs/client/FIDELITY.md
§ Real-capture comparison); the bigger missing term is world geometry below the horizon.

## Root cause 2: geometry LOD (the extra protruding bricks)

The wall pieces are children of `assets/bundled/prefabs/autospawn/monument/harbor/harbor_2.prefab`.
The component dump is `out/oracle/monument/harbor2.txt`, lines 20243–20385. Each piece has a
`MeshLOD` (Xyz) with states 1 m → LOD0, 35 m → LOD1, 300 m → culled.

| piece | LOD0 | LOD1 |
|---|---|---|
| wall_plaster_125_pillar | 324 idx | 48 idx |
| wall_plaster_125x600 | 600 idx | 120 idx |

- **Vanilla**: draws LOD1 for all four pieces at 4.5–9.6 m (gputap seq 435/439/440: 48, 48, 120×2).
- **Ours**: draws LOD0. LOD0's modelled protruding bricks are the red brick patches vanilla doesn't show.
- **Likely cause (not traced)**: the user's `client.cfg:257` has `mesh.quality "11"`, while
  `graphics.lodbias` is 1. If MeshLOD distances scale by mesh.quality/100, 35 m becomes 3.85 m,
  and every piece is past it, as captured.
- **Why it can't be confirmed**: the client's MeshLOD/LODComponent bodies are obfuscated, and
  the server decompile's `LODUtil` is stripped.
- **Our side**: `crates/rsf-game/src/lod.rs:123` divides by `--lod-bias` only.
  `tools/fidelity/src/clientcfg.rs` maps `graphics.lodbias` and nothing maps `mesh.quality`.

A global `--lod-bias 0.11` was tried
(`out/oracle/monument/wall_vanilla_vs_lodbias011_crop.png`). It is too blunt:

- The pieces switch, but our LOD1 draws come out **untextured flat grey**.
- Grass and the wall cap disappear too, because the bias also scales LODGroups, MeshCull and grass.

**Not changed.** Two things are needed first:
1. A per-component `mesh.quality` factor applied to MeshLOD/RendererLOD only, which needs
   confirming in the client.
2. A fix for the LOD1 material/texture loss.

A vanilla capture with `mesh.quality 100` settles (1): the pillar at 4.5 m should then draw 324 indices.

## Reproduce

`out/oracle/monument/tools/`:
- `vanprobe_exr.py <tex dir> 12 <out.exr>` turns a captured cube into `sky_cube.exr`.
- `probe.py` / `ourprobe.py` print face means.
- `exrcmp.py 002-Deferred_Lighting <runA> <runB>` prints light/diffuse per region.
- `present.py` prints present.exr region colours.

Copy a passes dir, replace `sky_cube.exr`, then run
`target-state/release/shader-oracle.exe reference --passes <dir> --out out/oracle/<name>`.
