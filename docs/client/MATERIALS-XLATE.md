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
shader-oracle fills its reference with) and one entry per texture slot: the material's 2D texture
decoded as stored (`Role::Color`: no normal-map repacking) with its own sampler state, else Unity's
default texture by name.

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
| `unity_WorldTransformParams.w` | -1, or +1 under a negative determinant (our tangent w is negated) |
| `_ProjectionParams.x` | 1 (no y flip) |

World positions and normals come out in Unity space, which is what the packed G-buffer stores.
Clip positions equal Bevy's own, so front faces are counter-clockwise as for Bevy (clockwise under
a negative determinant) and the cull mode is the material's. A shader that reads the object-space
position directly sees it mirrored: such shaders are held.

Not fed (zero, as in the oracle's sweep): spherical harmonics and ambient constants (RRP's
lighting adds indirect light), lightmaps, `unity_LODFade`, per-instance data. `_ProjectionParams.z`
and `_ZBufferParams` use a stand-in far plane (TODO in `globals.rs`).

## Drawing

Render world, `mat_xlate::cache` and `render`: after Bevy's deferred prepass, for the RRP camera
and each probe face.

- Pipelines: one per (source, mesh vertex layout, winding). Streams the mesh lacks come from a
  constant vertex buffer (zero; white for COLOR). A stream stored non-float fails the source.
- Constant buffers are kept by what changes them: nothing (written once per source), the view,
  the draw, or both; view and draw buffers are rewritten once a frame.
- Bind groups: per (source, view, draw); rebuilt when texture streaming replaces an image.
- Vulkan and DX12 + DXC; binding numbers and backend rules are `rsf-shader-xlate`'s (README).

Every `ViewVisibility` draw is drawn in every deferred view (no per-view culling yet).

## Verification

`shader-oracle xlate-sweep [--sample N] [--shader NAME] [--all]`: for each unported shader with a
DEFERRED pass, sampled materials are drawn twice over the oracle's quad, the original DXBC on
D3D11 and the translated pass through this path's pipeline and pack pass, and compared per
G-buffer term after decoding the packed texel (the reference quantised to vanilla's formats), plus
a `raw` column comparing the unpacked float targets. Gate check `xlate`
(`data/client-gate/xlate.toml`): per shader `ran`, `matching`, `terms_ok` floors and a `not_run`
ceiling. Known non-matches are format limits: RGB9E5 on bright emission (Lightbulb, pumpkin
interior), negative RT3 clamped (disco floor).

The sweep proves pass, variant, constants and packing. It does not exercise the in-game matrices,
culling or vertex feed; `globals.rs` unit tests cover the mirror algebra, and the state dump
prints per scene `fallback draws N, translated draws M`, ratcheted by the gate's `statediff`
check (`<run>.<scene>.fallback_draws` ceiling, `.translated_draws` floor).

## Queue

- Skinned draws: a skinning pre-pass (skinned positions, normals and tangents into a vertex
  buffer the translated VS reads). Core/Skin, Core/Hair and Core/Fur translate and match in the
  sweep but are almost only used skinned, so animal fur stays on the fallback until then.
- Forward and transparent passes (FORWARD_BASE and friends): most fallback materials are on
  shaders without a DEFERRED pass. Needs light constants and blend state from the pass.
- Shadows from translated shaders (SHADOWCASTER pass); vertex-animated shaders (critters) cast
  from their rest pose through our caster until then.
- Held shaders (`route::HELD`): tessellated pumpkin (hull/domain stages), pumpkin LOD (PS reads
  an input its VS does not write), LocalCoord (object-space projection: needs un-mirrored streams).
- Rust/Standard Terrain's GeoClip variants bind a 1D texture the oracle does not build.
- Instancing variants, LOD cross-fade (`unity_LODFade`), per-view culling, the real far plane.
- 3D, cube and array textures a material binds itself (only 2D is loaded; others get defaults).
