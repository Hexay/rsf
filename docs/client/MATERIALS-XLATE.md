# Translated materials (`mat_xlate`)

Opaque static meshes whose shader nobody ported by hand draw their G-buffer texels with vanilla's
own DEFERRED pass, translated at load by `rsf-shader-xlate` (docs/client/POST.md describes the
translator). No per-shader code: a shader is covered when its pass translates and its inputs are
ones the path feeds. Code: `crates/rsf-game/src/mat_xlate/`, `crates/rsf-shader-xlate/src/gpu/`.

## Bridge

Chosen: **vanilla vertex + pixel stage into four intermediate targets, then one pack pass.**

- The translated VS reads the mesh's streams by input semantic and Unity's constant buffers; the
  translated PS writes vanilla's four targets in vanilla's formats (RT0 and RT1 `Rgba8UnormSrgb`,
  RT2 `Rgb10a2Unorm`, RT3 `Rgba16Float`), over the view's own depth.
- One fixed WGSL pass (`assets/shaders/xlate_gbuffer_pack.wgsl`) packs them into Bevy's
  `Rgba32Uint` deferred target in the layout `rrp_gbuffer.wesl` reads: x = RT0's stored bytes,
  y = RT1's, z = RT2 as 10/10/10/2, w = RT3.rgb as RGB9E5. Texels the pass left cleared are skipped.

Rejected: our vertex stage + translated pixel stage. Every VS -> PS interface differs per shader
and variant (which TEXCOORDs carry what), so it needs a generated or hand-written adapter per
shader, which is the per-shader code this path exists to avoid. It would also keep our vertex
maths for shaders that move vertices (critters, foliage).

Cost of the choice: four screen-sized targets and one fullscreen pass per deferred view.

## Switch

`mat_xlate::route`: a shader translates when it has a DEFERRED pass, maps to `Family::Fallback`
(no hand port) and is not in `route::HELD` (each entry says why). `--materials auto|ported|xlate`
forces either path for A/B: `ported` turns the path off, `xlate` sends every shader with a
DEFERRED pass through it, hand-ported families too. Only with `--lighting rrp`.

Per draw (`load::state`): static draws only (skinned draws keep our fallback), and only materials
whose queue is at most 2500 (Unity draws later queues forward).

## Loading

Loader thread, `mat_xlate::source`: the material's enabled keywords pick the pass variant
(`find::pass_blobs`; renderer keywords such as LIGHTPROBE_SH and instancing are never enabled),
translated once per shader and keyword set and cached on disk by `rsf-shader-xlate`. A `Source`
holds the pass, the material's constants (`rsf_shader_xlate::material::Constants`, the code
shader-oracle fills its reference with) and one entry per texture slot: the material's texture
when its class fits the slot's dimension (Texture2D, Cubemap, Texture2DArray), decoded as stored
(`Role::Color`: no normal-map repacking) with its own sampler state, else Unity's default texture
by name. Texture3D has no uploader and gets the default; cubemap face order is as stored and
unverified against vanilla.

A translated draw's entity keeps its `MeshMaterial3d<RustMaterial>` (shadow caster, state dump,
texture streaming) but on a copy of the material. When the render world has built the source's
pipeline and first bind groups it reports back, and the copy gets `flag::XLATE_DRAWN`, which
discards in our deferred prepass. A source that fails (validation error, unreadable vertex
stream, missing default) is logged once and its copy keeps drawing our fallback.

## Spaces

Our meshes are Unity's with z negated and stay so; the mirror S = diag(1, 1, -1) is folded into
the constants (`mat_xlate::globals`):

| Unity constant | Value |
|---|---|
| `unity_ObjectToWorld` | S * world_from_local |
| `unity_WorldToObject` | inverse(world_from_local) * S |
| `unity_MatrixVP` | clip_from_world * S |
| `unity_MatrixV`, `unity_MatrixInvV` | view_from_world * S, S * world_from_view |
| `_WorldSpaceCameraPos` | S * camera |
| `unity_WorldTransformParams.w` | Unity's: +1, or -1 under a negative determinant |
| `_ProjectionParams.x` | 1 (no y flip) |

World positions and normals come out in Unity space, which is what the packed G-buffer stores.
Clip positions equal Bevy's own, so front faces are counter-clockwise as for Bevy (clockwise under
a negative determinant) and the cull mode is the material's.

### Tangents

World-space tangent frames are Unity's own, so the stage needs Unity's handedness sign, and
nearly every RRP vertex stage builds the bitangent from `tangent.w` alone (no
`unity_WorldTransformParams`). Bevy's `ATTRIBUTE_TANGENT` carries the opposite sign, so static
meshes with tangents also carry `ATTRIBUTE_UNITY_TANGENT` (`mesh::channels::unity_tangents`:
the same xyz, Unity's w, Snorm16x4, 8 bytes a vertex), which is what TANGENT reads.

### Object space

Position, normal and tangent reach the stage mirrored (z negated). A stage that only carries them
to world space is exact. One that computes in object space is not: `xlate-mesh` shows it for
Custom/CritterJellyfish, Custom/EnvironmentFishCritter, Custom/Stone Sculpture,
Nature/Cliff_Basic_Snow, Custom/DiscoFloorShader and the swimming / flying variants of
Custom/CritterMovement (vertex animation and projections along object axes), and all of them match
once fed un-mirrored streams. They stay translated (the motion or projection is mirrored, not
missing); Developer/LocalCoord, where the mirror shows as reversed lettering, is held.

### Frame constants

Per view (`globals::ViewConstants`): `_ProjectionParams`, `_ZBufferParams` from the view's far
plane (`view::VANILLA_FAR` for the main camera, `probe::FAR` for probe faces; our projection is
infinite, so only the constants carry it), `_WorldSpaceLightPos0` and the ambient probe
(`ambient_SH*` and `unity_SH*`) from `RrpInputs`, `_Time` and friends.
`global_DeferredIndirectLightingActive` is 1 in every view, probes included, because our lighting
pass adds indirect light there too.

Zero: `unity_LODFade` (no sampled DEFERRED variant reads it, and no state capture holds a value),
`_NonUniformlyScaledVertexNormals`, `global_ReflectionProbeRenderingFlag`, wind (`windx_*`),
terrain globals (`Terrain_*`, `Splat*`, `_Layer*`), lightmaps, `unity_SpecCube*`,
`unity_ProbeVolume*`, per-instance data. `xlate-sweep` writes the list per shader to
`<out>/unfed.md`.

## Drawing

Render world, `mat_xlate::cache` and `render`: after Bevy's deferred prepass, for the RRP camera
and each probe face.

- Pipelines: one per (source, mesh vertex layout, winding). Streams the mesh lacks come from a
  constant vertex buffer (zero; white for COLOR). A stream stored non-float fails the source.
- Constant buffers are kept by what changes them: nothing (written once per source), the view,
  the draw, or both; view and draw buffers are rewritten once a frame.
- Bind groups: per (source, view, draw); rebuilt when texture streaming replaces an image.
- Vulkan and DX12 + DXC; binding numbers and backend rules are `rsf-shader-xlate`'s (README).

A view draws the entities of its own camera's `VisibleEntities` (frustum and render layers), not
every `ViewVisibility` draw: that set also holds what only a shadow cascade or another camera sees.

## Verification

`shader-oracle xlate-sweep [--sample N] [--shader NAME] [--all]`: for each unported shader with a
DEFERRED pass, sampled materials are drawn twice over the oracle's quad, the original DXBC on
D3D11 and the translated pass through this path's pipeline and pack pass, and compared per
G-buffer term after decoding the packed texel (the reference quantised to vanilla's formats), plus
a `raw` column comparing the unpacked float targets. Gate check `xlate`
(`data/client-gate/xlate.toml`): per shader `ran`, `matching`, `terms_ok` floors and a `not_run`
ceiling. Known non-matches are format limits: RGB9E5 on bright emission (Lightbulb, pumpkin
interior), negative RT3 clamped (disco floor).

The sweep proves pass, variant, material constants and packing on the oracle's own quad and
matrices. `shader-oracle xlate-mesh [--sample N] [--shader NAME] [--size N]` proves what rsf-game
feeds: for renderers of the install on each translated shader (MeshRenderer -> MeshFilter mesh,
submesh = material slot), two poses (rotated with uneven scale; the same with a negative scale).

- Ours: rsf-game's sources compiled into the oracle (`mesh/channels.rs`, `convert.rs`,
  `mat_xlate/globals.rs`, `mat_xlate/streams.rs`): its mesh streams, mirrored transform, Bevy's
  projection, view and draw constants, stream table and winding, through the same pipeline and
  pack pass as the sweep, depth-tested.
- Reference: the original DXBC on D3D11 with the Unity-space mesh, Unity's matrices and
  render-texture projection, the pass's cull mode, front faces turned over by a negative scale.
- Both sample bilinearly from the top mip (two rasterisers' UVs differ in the last bits).
- Every constant the reference variant reads must equal ours, except the matrices that hold the
  mirror and `_ProjectionParams`; a difference fails the case.

Gate check `xmesh` (`data/client-gate/xmesh.toml`), same keys as `xlate`. Its non-matches are
§ Object space, plus the sweep's RGB9E5 limit on bright emission (Custom/XMasLight, pumpkin
interior) and a few steps of normal error on Core/Liquid's low LODs and one Deferred Normals egg.
Not covered: the reference feeds +x for a missing tangent where we feed zero; meshes without
normals (ours get Bevy's smooth normals); skinned renderers.

The state dump prints per scene `fallback draws N, translated draws M`, ratcheted by the gate's
`statediff` check (`<run>.<scene>.fallback_draws` ceiling, `.translated_draws` floor).

## Skinned

Not built; skinned draws keep our fallback. Decided route: skin before the draw, as vanilla does
(a SkinnedMeshRenderer's DEFERRED vertex stage has no skinning in it; it reads finished streams).
A pre-pass writes position, normal and tangent per skinned translated draw into its own vertex
buffer, in Unity world space with Unity's tangent sign, and the draw uses an identity
`unity_ObjectToWorld`. That buffer is ours alone, so it also sidesteps § Object space. Bevy's
skinning stays for our own passes (shadow caster, fallback); the joint matrices are the same.
Inputs it needs kept: the bind-pose streams and joints of meshes on translated shaders (Bevy's
mesh slabs are not bindable as compute input).

What it unblocks, from `XLATE-PASS-CENSUS.md`: Core/Skin, Core/Hair and Core/Fur are used almost
only skinned. Pale animal fur is this gap and no other: Core/Fur draws its shells in the DEFERRED
pass, which matches on the static fur meshes in `xlate-mesh`; the animals' renderers are skinned.
Core/Fur and Core/Hair also have a pass tagged ALWAYS (opaque, no depth write, no cull) whose role
is unverified.

## Forward

Not built. `docs/client/XLATE-PASS-CENSUS.md` (`shader-oracle pass-census --out <file>`) lists,
per shader the install's materials use, the route, queue, material and renderer-slot counts and
each pass's LightMode with blend, depth write and cull. Shaders on the fallback have no DEFERRED
pass; by their first pass they are mostly unlit (ALWAYS: additive and alpha-blended effects,
decals, UI) or legacy vertex-lit (Vertex: flares, particles), with a small FORWARDBASE group
(Unity's Standard, glass, refraction) and the water and grab-pass shaders.

`shader-oracle xlate-forward [--sample N] [--shader NAME]` translates the first forward pass of
each of those shaders and compares it with the original DXBC on the oracle's quad: what the
blender receives (colour weighted by the pass's source factor, alpha where the destination factor
reads it) and the raw output. Lighting constants are zero on both sides, so it proves the
translation and the material constants, not lit results. Gate check `xfwd`
(`data/client-gate/xfwd.toml`: totals). Every pass that runs matches; the ones that do not run
are shadow-sampling FORWARDBASE variants naga cannot read (comparison and plain sampling of one
texture; SPIR-V passthrough is the route for them), 1D textures the oracle does not build, and
passes with hull or geometry stages.

Plan: one more node after the lighting pass, into the HDR target before post; pipeline state
from the pass (`RenderState`: blend, depth write and test, cull, colour mask; material-driven
values resolved per material); draws ordered by queue, then back to front; the unlit group first
(it needs no light constants). FORWARDBASE needs the main light, ambient probe, fog and shadow
constants; the grab-pass and refraction shaders need a copy of the target.

## Queue

- § Skinned, then § Forward, in that order.
- Shadows from translated shaders (SHADOWCASTER pass); vertex-animated shaders (critters) cast
  from their rest pose through our caster until then.
- Un-mirrored object-space streams for the shaders of § Object space and for LocalCoord: a
  Unity-space copy of the mesh drawn with `world_from_local * S` (checked in `xlate-mesh`: every
  one of them then matches), built only for renderers on those shaders.
- Held shaders (`route::HELD`): tessellated pumpkin (hull/domain stages), pumpkin LOD (PS reads
  an input its VS does not write), LocalCoord (above).
- Rust/Standard Terrain's GeoClip variants bind a 1D texture the oracle does not build.
- Instancing variants, LOD cross-fade (`unity_LODFade`), wind and terrain globals (§ Frame
  constants), Texture3D slots, cubemap orientation against a vanilla capture.
