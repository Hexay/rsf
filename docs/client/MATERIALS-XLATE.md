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

Per material (`source::Translations::routed`): the DEFERRED pass up to queue 2500 (Unity draws
later queues forward); a shader with no DEFERRED pass goes to § Forward when `route::forward`
takes it. Static and skinned draws alike (§ Skinned).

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

Our meshes are Unity's with z negated and stay so. The vertex stage gets Unity's own object space:
POSITION, NORMAL and TANGENT are read through `mirror::negate_z` (z negated back on the way in),
and the mirror S = diag(1, 1, -1) is folded into the constants (`mat_xlate::globals`):

| Unity constant | Value |
|---|---|
| `unity_ObjectToWorld` | S * world_from_local * S |
| `unity_WorldToObject` | S * inverse(world_from_local) * S |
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

Stages that compute in object space (vertex animation and projections along object axes:
Custom/CritterJellyfish, Custom/EnvironmentFishCritter, Custom/Stone Sculpture,
Nature/Cliff_Basic_Snow, the swimming / flying variants of Custom/CritterMovement,
Developer/LocalCoord) are exact for that reason; with mirrored streams they were not.
Custom/DiscoFloorShader still differs in `xlate-mesh`, for another reason: its meshes have no
tangents, where the reference feeds +x and we feed zero.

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
the sweep's RGB9E5 limit on bright emission (Custom/XMasLight, pumpkin interior) and a few steps
of normal error on Core/Liquid's low LODs and one Deferred Normals egg, and the disco floor
(§ Object space). Not covered: meshes without normals (ours get Bevy's smooth normals).

`xlate-mesh --skinned [--images]` does the same for SkinnedMeshRenderers (gate check `xskin`,
run by the `xmesh` check; `data/client-gate/xskin.toml`). The rig is posed by the install
AnimationClip whose transform curves bind most of its hierarchy, sampled part-way through; a rig
no clip binds (humanoid clips hold muscles, not transforms) has every bone turned by a fixed
angle. Reference: skinned on the CPU with Unity's matrices, drawn as above. Ours: the game's
pre-pass (§ Skinned) on wgpu. `--images` writes reference, ours and a heat map per case.

The state dump prints per scene `fallback draws N, translated draws M, forward draws K` and the
same three per shader, ratcheted by the gate's `statediff` check (`<run>.<scene>.fallback_draws`
ceiling, `.translated_draws` and `.forward_draws` floors). `pass-census --runs
out/client/gate/state` puts the per-shader counts of each run beside the install's totals.

## Skinned

Skinning happens before the draw, as in vanilla (a SkinnedMeshRenderer's DEFERRED vertex stage
has no skinning in it; it reads finished streams). `mat_xlate::skin`: a compute pre-pass
(`xlate_skin.wgsl`) writes position, normal and tangent per skinned translated draw into its own
vertex buffer, in world space with Unity's tangent sign, and the draw uses an identity object
matrix. Bind-pose streams are kept per submesh (`skin::streams`; Bevy's mesh slabs are not
bindable as compute input); the joints are Bevy's own (joint transform x inverse bind pose).
Bevy's skinning stays for our passes (shadow caster, fallback). A skinned draw without kept
streams keeps the fallback.

Unverified against vanilla: normals and tangents go through the blended matrix un-normalised;
a skinned stage's object space is taken to be world space (object-space effects on skinned
shaders would show it; none of the sampled ones has any). Blend shapes are not applied.

Animal fur: Core/Fur draws its shells in the DEFERRED pass and now does so on the animals. The
pale patches that remain between strands are the body mesh under the fur (Rust/Standard Cloth
with `_MICROFIBERFUZZLAYER_ON`, drawn by our hand-ported family, which has no fuzz layer); with
`--materials xlate` they are gone. Core/Fur's and Core/Hair's extra pass is a `UsePass` of
RRP's motion-vector shader (FURMOTIONVECTORS / WINDMOTIONVECTORS), not a colour pass; no script
type or string in the client's metadata names fur.

## Forward

`docs/client/XLATE-PASS-CENSUS.md` (`shader-oracle pass-census`) lists, per shader the install's
materials use, the route, queue, material and renderer-slot counts, the draws of the gate's last
state runs and each pass's LightMode with blend, depth write and cull (`UsePass` / `GrabPass`
records by name).

Built for the unlit and legacy vertex-lit group. A material goes forward when all of these hold:

- `route::forward`: no hand port, no DEFERRED pass, no GrabPass, and the first colour pass is
  untagged / ALWAYS or Vertex (FORWARDBASE, water and the grab-pass shaders stay on the fallback);
- its pass state has a wgpu equivalent (`forward::ForwardState`: blend factors and ops, colour
  mask, depth write and test, each constant or driven by a material float);
- the pixel stage writes one target (Decal/Deferred Decal writes G-buffer targets from a script);
- every global in the pass's layouts has a value or is in `forward::STAND_INS`
  (`source::Translations::source`; the reason is logged once per shader otherwise).

`render::draw_forward` runs after Bevy's transparent pass, into the HDR view target with the
view's depth, before post: draws sorted by queue, and past queue 2500 the farthest first. The
fallback copy of the material gets `flag::XLATE_FORWARD_DRAWN` and discards in our colour passes.

Stand-ins, each one a difference from vanilla until fed:

- `forward::STAND_INS` read zero: RRP's fog set (`_HasVFog`, `_SceneFog*`, `_CameraWS`,
  `_FrustumRayCorners`, `_DistanceParams`, `_HeightParams`, `_Volume*`) and Unity's
  (`unity_FogColor`, `unity_FogParams`) = no fog; the legacy vertex lights (`unity_LightColor`,
  `unity_LightPosition`, `unity_LightAtten`, `unity_SpotDirection`) and
  `glstate_lightmodel_ambient` = unlit. Whether RRP fills the legacy light arrays at all is
  unverified.
- Sort distance is to the draw's transform origin, not the renderer's bounds centre.
- Only the RRP camera's view; reflection probe faces draw none.
- No shadow from these materials' own SHADOWCASTER pass (ours casts, as before).

Fed from the frame: the matrices and camera of § Spaces, `_Time`, `_ScreenParams`,
`_ProjectionParams`, `_ZBufferParams`, `_WorldSpaceLightPos0`, the ambient probe.

What draws today is small: most renderers on these shaders (Rust/Flare, the screen and glow
quads) use Unity's built-in Quad / Sphere / Cylinder meshes, which the prefab loader does not
resolve, so they produce no draw on any path. The gate's scenes hold none; the wolf's night eyes
(Particles/Additive (HDR)) do draw forward.

`shader-oracle xlate-forward [--sample N] [--shader NAME]` translates the first forward pass of
every shader without a DEFERRED pass and compares it with the original DXBC on the oracle's quad:
what the blender receives (colour weighted by the pass's source factor, alpha where the
destination factor reads it) and the raw output. Light, ambient and fog constants are fixed
non-zero values on both sides, so lit and fogged terms are compared too (the translation and the
material constants, not rsf-game's feed). `<out>/globals.md` lists what the routed passes read
with rsf-game's answer (fed, stand-in, none) and the verdict per shader by the rule above. Gate
check `xfwd` (`data/client-gate/xfwd.toml`: totals). Every pass that runs matches; the ones that
do not run are shadow-sampling FORWARDBASE variants naga cannot read (comparison and plain
sampling of one texture; SPIR-V passthrough is the route for them), 1D textures the oracle does
not build, and passes with hull or geometry stages.

Not built: FORWARDBASE (main light, ambient probe, fog and shadow constants), the grab-pass and
refraction shaders (a copy of the target), shaders drawn by scripts rather than the queue.

## Queue

- Unity's built-in meshes (Quad, Sphere, Cylinder from the player's default resources) in the
  prefab loader: most forward renderers hang on them (§ Forward).
- Forward globals: the fog set and the legacy lights from a vanilla capture, then the shaders
  `globals.md` lists with one missing global (`global_MainLightingAtten`: the lit particle
  group; `unity_OrthoParams`: FX/Additive Billboard).
- Rust/Standard Cloth with `_MICROFIBERFUZZLAYER_ON` (animal bodies) through translation, or the
  fuzz layer in the hand port (§ Skinned).
- Shadows from translated shaders (SHADOWCASTER pass), alpha-tested materials first;
  vertex-animated shaders (critters) cast from their rest pose through our caster until then.
- Skinned: blend shapes; normal handling and object space against a vanilla capture.
- +x for a missing tangent stream (disco floor).
- Held shaders (`route::HELD`): tessellated pumpkin (hull/domain stages), pumpkin LOD (PS reads
  an input its VS does not write).
- Rust/Standard Terrain's GeoClip variants bind a 1D texture the oracle does not build.
- Instancing variants, LOD cross-fade (`unity_LODFade`), wind and terrain globals (§ Frame
  constants), Texture3D slots, cubemap orientation against a vanilla capture.
