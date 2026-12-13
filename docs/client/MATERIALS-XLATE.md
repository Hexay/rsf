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

Port gaps (`route::PORT_GAPS`): a hand-ported shader whose port lacks a layer keeps its port,
except for the materials that enable the layer's keyword, which translate. Today: Rust/Standard
Cloth and Rust/Standard Cloth (Specular setup) with `_MICROFIBERFUZZLAYER_ON` (94 + 177
materials; the animal bodies under fur are on the Specular setup). The census lists these
shaders as `ported`; `xlate-sweep` and `xlate-mesh` run their gap materials only.

## Built-in meshes

Unity's own meshes (Quad, Cube, Sphere, Plane, Capsule, Cylinder) are read from the install's
`RustClient_Data/Resources/unity default resources` (`rsf_assets::builtin::File`; never shipped)
and resolve like bundle meshes (`assets::MeshAt`). 18,375 forward-routed static slots sit on
one, 17,114 of them forward-capable; the census prints the count per shader in brackets.

A built-in mesh whose material has no translated source and no hand port is not drawn: these
are effect quads and volumes, and the fallback mapping would draw them as lit surfaces.

### Flares

Kept off. Rust/Flare (10,424 slots) and FX/Additive Billboard (6,503 slots, the `DistanceFlare-*`
materials) are quads driven by two client scripts, on the quad's own GameObject:

- `CoverageQueryFlare` turns the renderer off beyond `maxVisibleDistance` and at a visible
  fraction near zero, and every ~30 ms writes the shader's vectors
  (`_VisibleFraction_DotMin_DotMax_Rotate`, `_PShimmer_TShimmer_Seed_LightScale`,
  `_ColorMultiplier`) to it and to its first child from a GPU coverage query (32 samples, read
  back asynchronously). Billboarding, dot fade and shimmer are in the
  shader, from those vectors.
- `DistanceFlareLOD` turns the renderer on only between `minEnabledDistance` and
  `maxEnabledDistance` (100 to 600 m by default) and can fade `_EmissionColor`'s alpha.

Drawn without them a flare shows at full strength at every distance and through walls, so
draws on a node carrying either script, and on its first child, are skipped
(`prefab::components::FLARE_SKIP`, "flare script not ported" in `--tree`). Needed to turn them
on: the two distance rules, the per-draw vectors, and an occlusion estimate from our depth.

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
A mesh without a tangent stream gets (1, 0, 0, 1), as the reference does. Custom/DiscoFloorShader
still differs in `xlate-mesh` on its six gib meshes for another reason: the pass writes a negative
RT3 (about -0.08) there, which RGB9E5 cannot hold (§ Verification).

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
  constant vertex buffer (zero; white for COLOR; (1, 0, 0, 1) for TANGENT). A stream stored non-float fails the source.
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

Normals and tangents go through the blended matrix un-normalised. That is what Unity's GPU
skinning does: none of the 146 compute kernels in the install's default resources (58 of them
read 64-byte bone matrices) holds an rsq or sqrt. Unverified: that the client's player settings
select GPU skinning, and a skinned stage's object space, taken to be world space (object-space
effects on skinned shaders would show it; none of the sampled ones has any).

Blend shapes are not applied, and nothing stored needs them: no skinned slot of the install has a
renderer with a non-zero blend shape weight (census, skinned slots column). Weights a script or
clip animates at run time are not covered.

Animal fur: Core/Fur draws its shells in the DEFERRED pass, and the body under them (Rust/Standard
Cloth (Specular setup) with `_MICROFIBERFUZZLAYER_ON`) translates as a port gap (§ Switch), so the
pale patches the hand port left between strands are gone in `--materials auto`
(`out/client/mat/fur/{before,after}-{bear,wolf}`; a few single bright pixels remain on the
bear's rump). Core/Fur's and Core/Hair's extra pass is a `UsePass` of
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

- `forward::STAND_INS` read zero: `_HasVFog` and `_FrustumRayCorners` = no volumetric fog (the
  captures hold `_HasVFog` 1 in most scenes: the client fogs transparents from its fog volume,
  which we do not build); Unity's `unity_FogColor`, `unity_FogParams` (RenderSettings.fog is off
  in every capture and no captured draw reads them); the legacy vertex lights
  (`unity_LightColor`, `unity_LightPosition`, `unity_LightAtten`, `unity_SpotDirection`) and
  `glstate_lightmodel_ambient` = unlit (no captured draw reads them either, so their vanilla
  values need a capture of a scene with a vertex-lit material in view).
- Only the RRP camera's view; reflection probe faces draw none.
- No shadow from these materials' own SHADOWCASTER pass (ours casts, as before).

Fed from the frame: the matrices and camera of § Spaces, `_Time`, `_ScreenParams`,
`_ProjectionParams`, `_ZBufferParams`, `_WorldSpaceLightPos0`, the ambient probe, and
`unity_OrthoParams` (aspect, 1, 0, 0: a perspective camera of orthographic size 1, as captured).
Fixed, from the vanilla state captures (`out/state/<build>/run*/vanilla-gpu`):
`global_MainLightingAtten` = 1 (the ambient probe's intensity; RRP sets it in its indirect
lighting pass) and RRP's scene-fog set (`globals::SCENE_FOG_OFF`: `_SceneFogMode`,
`_SceneFogColor`, `_SceneFogParams`, `_CameraWS`, `_DistanceParams`, `_HeightParams`,
`_VolumeAttenuationDecay`, `_VolumeWorldToLocal`), zero in every draw of every capture that
reads it. The state dump writes these under their vanilla names, so the gate's statediff
compares each with the capture.

Not fed: the `TOD_*` set of the Time of Day shaders (their renderers are the sky prefab's dome,
sun, moon, stars and cloud planes, which our own sky replaces; `TOD_World2Sky` and the star,
moon and cloud values have no source in `sky::SkyFrame`), `_EnvMatrix` and the UI globals
(`_TextureSampleAdd`, `_ClipRect`, `_UIMaskSoftness*`: per-canvas values of a UI renderer).

Sort distance is to the renderer's bounds centre (`extract::sort_centre`).

What draws today is small. By route 67 forward shaders (780 materials, 17,288 slots) have every
input, but 16,927 of those slots are the flare quads (§ Flares). The gate's scenes hold no
forward draw; the wolf's night eyes (Particles/Additive (HDR)) do draw forward.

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

- Flares (§ Flares): distance rules, per-draw vectors, occlusion from our depth.
- Shadows from translated shaders (SHADOWCASTER pass; 24 of the 36 translated shaders have one),
  alpha-tested materials first: a depth-only pipeline per cascade view after Bevy's shadow pass
  (`unity_MatrixVP` = the cascade's, `unity_LightShadowBias`, the `SHADOWS_DEPTH` variant), our
  caster off for those draws, and an oracle check that reads depth back (the caster's colour
  output is constant). Vertex-animated shaders cast from their rest pose until then.
- Deferred decals (Decal/Deferred Decal, 171 materials: two or three G-buffer targets, drawn
  from a script; how it binds them is not looked up yet).
- Volumetric fog on forward draws (`_HasVFog`); legacy fog and vertex lights from a capture
  that reads them; the `TOD_*` set if the sky prefab's own renderers are ever drawn.
- Skinned: blend shape weights animated at run time; object space against a vanilla capture.
- Negative RT3 in the packed G-buffer (disco floor gibs).
- Held shaders (`route::HELD`): tessellated pumpkin (hull/domain stages), pumpkin LOD (PS reads
  an input its VS does not write).
- Rust/Standard Terrain's GeoClip variants bind a 1D texture the oracle does not build.
- Instancing variants, LOD cross-fade (`unity_LODFade`), wind and terrain globals (§ Frame
  constants), Texture3D slots, cubemap orientation against a vanilla capture.
