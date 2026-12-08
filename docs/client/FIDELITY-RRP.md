# rsf-game RRP path (deferred lighting, shadows)

Part of docs/client/FIDELITY.md: the rsf-game side the harness compares. Results vs the reference:
FIDELITY-RESULTS.md § RRP deferred path vs the reference, § RRP shadows.

## RRP deferred path (rsf-game, default)

`crate::rrp` replaces bevy_pbr lighting for opaque geometry; `--lighting pbr` keeps the bevy_pbr
forward path for A/B. Opaque RustSurface materials, grass (`grass/render/deferred.rs`) and the
terrain write Rust's G-buffer (`rrp_gbuffer.wesl`: RT0..RT3 bit-packed into bevy's Rgba32Uint
deferred target, RT3 emission as RGB9E5); one fullscreen pass (`rrp_lighting.wesl`) adds
emission + RRP's indirect (SH + sky probe, `pfgd_ggx`/`EnvBrdfLut` from resources.assets) + the
directional sun (Lambert/pi, `lighting::sun_linear`) into the HDR target before bevy's forward
pass (sky dome, water, transparents), which post then reads. Sun shadows: § RRP shadows.
`--no-sun-shadows` and `--terrain-forward` remain for A/B; comparisons use the default path.

## RRP shadows

`rrp/cascades.rs` (fit), `rrp/shadow.rs` (systems, constants), `rrp_shadow.wesl` (sampling),
`rrp/caster.rs` + `rrp_caster.wesl` (caster bias), `rrp/caster_cull.rs` (per-cascade culling).
Sources: RRP decompile (`Shadows.cs`, `DirectionalShadowCascade.cs`), the client's serialized
RustRenderPipelineAsset, the sun's Light and NGSS_Directional in `BuildPlayer-Procedural Map`,
and the Directional Lighting PS variant `_SHADOW_FILTER_HIGH _SOFT_CASCADE_BLEND` (client
26140533). Working notes, asm excerpts and cb offsets: `out/fidelity/shadows/SPEC.md` (untracked).

- Settings (asset, not code defaults): max distance 1000 m, fade over the last 10 %, 4 cascades at
  ratios 0.1/0.25/0.5 (slices 100/250/500/1000 m), a 4096² atlas = 2048² per cascade (bevy's
  `DirectionalLightShadowMap` 2048, one array layer each), cascade fade 0.497 with soft blend,
  filter High. Light: bias 0.05, normal bias 0.4, near plane 0.2; NGSS softness 0.01, penumbra
  clamp [0.07, 0.30]; TOD's `ShadowStrength`.
- Fit (Unity native, reconstructed): minimal sphere around each frustum slice, ortho box of its
  diameter snapped to whole texels in light space, near plane 0.2 m past the sphere, depth range
  = diameter. bevy still renders the casters (depth clamp = vanilla's pancaking): we overwrite
  its `Cascades` after `UpdateDirectionalLightCascades`. Its caster culling already ignores the
  near plane (everything toward the sun stays), so no frustum override is needed.
- Caster culling after bevy's: Unity's blend culling (a caster inside the previous cascade's
  sphere x `shadowCascadeBlendCullingFactor` 0.303 leaves cascade i) and casters under 2 texels
  across. Frames are bit-identical with and without it; it removes ~14 % of caster instances.
- Caster bias as vanilla's ShadowCaster VS (b5211): RustSurface and terrain materials use
  `rrp_caster.wesl` as their prepass vertex shader, which bevy runs only for shadow views (the
  camera's prepass is the deferred one); in directional shadow pipelines on the RRP path it moves
  the vertex in along its normal by 0.4 x 4 texels x sin θ and 0.10 m away from the sun, with
  rasterizer bias (constant -1, slope -1: `SetGlobalDepthBias(1, 1)` flipped for reverse Z). No
  receiver bias remains and no acne appears.
- Sampling: distance fade, first sphere (shrunk by 4 texels) containing the point, soft blend into
  the next cascade over the outer half of each sphere, last cascade fades at its rim; PCSS = 16
  gathers (blocker count, mean depth of all 64 texels), penumbra = mean - receiver depth clamped,
  32 compare taps at softness x penumbra (radii doubled: RRP's are in atlas UV); shadow =
  lerp(1, s, strength), applied to the direct terms.
- Deviations: a Vogel disk and interleaved-gradient rotation replace NGSS's Poisson table
  (Facepunch code, not copied) and the blue-noise texture. Not ported: the material-id 9 shadow
  cap, `_ShadowBiasScale` (the caster depth bias ramps to it above `global_ViewModelFeetPosition`
  + 1 m; assumed 1), grass casters (vanilla preset 3 has grass shadows).
- Unverified (until a vanilla capture): whether the IL2CPP client overrides the asset from
  `graphicssettings.shadowqualitypreset` (preset 3 = 600 m), Unity's exact sphere/z range (z range
  scales PCSS penumbra, though the 0.07 floor dominates at these ranges), D3D compare function and
  depth-bias state.

`shader-oracle reference` renders vanilla's shadow from the dump's `sun_shadow` cascades and
`casts_shadows` draws (tools/shader-oracle/README.md § Reference scenes).
