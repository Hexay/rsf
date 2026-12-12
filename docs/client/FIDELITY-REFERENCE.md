# Fidelity harness: what the reference renders

Part of docs/client/FIDELITY.md. This file: the reference renderer's usage, colour uploads, error
attribution; terrain, post, Terrain Blend and ocean in `shader-oracle reference`, and rsf-game's ports
checked against it. Mechanics: `tools/shader-oracle/README.md` § Reference scenes. Measured numbers:
FIDELITY-RESULTS.md.

## Vanilla reference renderer

Between real-client captures, `shader-oracle reference` renders the vanilla side offline: the
scene rsf-game drew (`--dump-passes` writes `drawlist.json`: camera and every drawn prefab submesh
and grass instance with its install mesh/material and Unity matrix; plus `inputs.json` and
`sky_cube.exr`), drawn on D3D11 with the client's own DXBC: each material's G-buffer variant,
RRP's indirect and directional deferred lighting, TOD's scattering sky, terrain, ocean, shadows
and post. Runtime values are ours, so differences are maths and pass structure.

```
rsf-game --map out/m2/proceduralmap.1000.12345.289.map --fidelity data/fidelity/tier1.toml \
  --shot-dir out/fidelity/ref/ours --dump-passes
shader-oracle reference --passes out/fidelity/ref/ours/passes/<scene> --sun-scale 3.14159 \
  --out out/fidelity/ref/reference-pi/<scene>
fidelity passes out/fidelity/ref/reference-pi/<scene> out/fidelity/ref/ours --scene <scene>
```

`--sun-scale` multiplies the reference's `_LightColor` (default 1; `loop.sh` passes 3.14159 for
RRP's Lambert/pi). [unverified: whether pi is still right since rsf-game's sun became Lambert/pi,
docs/client/SKY.md step 6.] Post: split toning's grey is uploaded raw (`loop.sh --raw-color
_SplitToningShadows,_SplitToningHighlights`; § Terrain and post in the reference). `--only <shader or
material name>` draws one family or material (the depth-agreement mask drops what the missing draws
uncover); the per-class lines compare our `light_accum.exr` (else `hdr_prepost.exr`) and `gbuffer0.exr`
with the reference.

### Colour uploads

From the client binary (26140533, static IL2CPP analysis; `out/il2cpp/26140533`): `Shader.
SetGlobalColor` and `SetGlobalVector` are one function (identical-code folding), so globals are
linearised only by explicit code. The client's terrain texturing loop applies `GammaToLinearSpace`
to the splat base colours and again to the overlay colours `Get*OverlayConstants` already returned
`.linear` (linearised twice: rsf-game and the reference do both).

Material Color uploads (settled by the real capture, FIDELITY-RESULTS.md § Real-capture
comparison): HDR-flagged Color properties (m_Flags 0x10) are uploaded **as serialized**, the rest
linearised. Core/Foliage ground plants: ps `cb0[299].yzw` = (0.1195, 0.1330, 0.2060) = serialized
`_BaseColor`; `_Translucency` (0.251, 0.201, 0.114) = serialized (64/255); both HDR. `_TintBase1`
(1, 1, 0.787) and Rust/Standard `_Color`/`_SpecColor` (0.0331 = lin 0.2): not HDR, linearised. So
`base_color_multiplier` is the upload (not a calibration), foliage `_Translucency` is raw, and the
oracle's default follows the flag (`values::uploads_raw`). Client-set globals (TOD_*, split toning)
arrive raw unless client code linearises them (terrain splat colours).

### Error attribution

`fidelity attrib <scenes.toml> <run> [--reference-fov 90] [--far-m 300] [--scenes a,b]
[--passes <dir>] [--out <dir>]` splits each scene's vanilla-vs-ours ΔE by what our frame shows
there. Ours must be rendered with `--dump-passes` (default `<run>/ours/passes/<scene>/`).
Classes (`tools/fidelity/src/attrib/classes.rs`): our G-buffer shaders write a class id into
bevy's lighting-pass-id target, unused on the RRP path (`class.exr`: 1 standard, 2 Terrain
Blend, 3 prefab foliage, 4 terrain); grass is a foliage G-buffer tag over a non-foliage id (the
grass pass writes no id); sky = the dome's depth; water = the ocean plane hit in front of the
opaque depth (the ocean writes no depth); land past `--far-m` = distant. The map is projected
with compare's own resize and FOV zoom. Per class: area, ΔE mean and share, bias ours − vanilla
(L*, C*, a*, b*, EV), SSIM, and ΔE after removing the class's mean Lab offset and after removing
it per 48 px tile. The per-tile remainder is content (texture, structure, placement: grass blades,
waves and texels that don't coincide); only the removed part ("shade") is what a rendering fix can
win. Outputs `<out>/attrib.md|json` and per scene `.classes.png`, `.de.png` (class borders),
`.de_local.png` (content residual), `.dl.png` (L* bias, red = ours brighter). Results:
FIDELITY-RESULTS.md § Error attribution.

## Terrain and post in the reference

Terrain: the reference reads the dump's `.map` (`drawlist.json terrain_map`) and the install's
TerrainConfig and sets what C# sets (TerrainMeta.BindShaderProperties + the per-splat/biome
colour, overlay and UV-mix constants), binds the map textures as the client builds them
(control/biome/alpha, and the height map's half-resolution normal texture, rsf-physics
`terrain::normal_texture`), and draws the full-resolution "terrain" mesh with `Terrain.v3`'s
G-buffer pass and `ShadowCaster`. Terrain Blend prefabs render with the same globals.
`--terrain-forward` is not needed for comparisons.

Post: RRP's `Post FX Stack` LUT bake ("Color Grading Custom") and "OverlayUber" on the reference
frame, with rsf-game's exposure and grading values (inputs.json), into an 8-bit sRGB back
buffer: `fidelity passes` row `post_output` (vs our scene PNG). `--post-input ours` runs it on our
`hdr_prepost.exr` instead (post maths only): spawn_square SSIM 0.999, -0.01 EV, ΔE 0.4 with split
toning's grey uploaded raw; with Unity's documented linearisation (0.5 -> 0.214) vanilla would sit
0.64 EV below ours. Split toning follows auto exposure, so no light calibration absorbs it, and
our frames are within ~0.2 EV of the vanilla screenshots: the upload is raw (`loop.sh` passes
`--raw-color _SplitToningShadows,_SplitToningHighlights`).

rsf-game's terrain follows `Terrain.v3`'s G-buffer pass (`rust_terrain.wesl`): layer UVs from
the terrain corner, the UV-mix second tiling faded by eye distance, per-layer metallic and F0
(`SpecularReflectivity` x 0.08, overlays to 0.04), diffuse x (1 - metallic)(1 - max F0), normals in
the frame of the map normal texture. The grass layer's metallic 0.35 darkens terrain ~0.1 EV; the
reference says that is vanilla's maths. Splat colours are linearised (§ Colour uploads;
raw splat colours measured worse against the vanilla screenshots).

## Terrain Blend

rsf-game's Terrain Blend (rocks, cliffs) follows its G-buffer PS: base, detail and a
secondary detail (`_SecondaryDetail_*`; each detail's occlusion is its albedo's alpha; with
`_UVSec` 1 both details' normals are in a screen-derivative UV1 tangent frame, the secondary
whatever its own UV set), then the terrain meld: the full terrain splat stack at the fragment
(`rust_terrain_splat.wesl`, shared with the terrain; bindings 130..138, `terrain/binding.rs`)
replaces diffuse albedo (x (1 - metallic)), specular (terrain F0), smoothness, occlusion and the
normal by w = min(|k x source x (factor + 1)|^falloff, 1), k = saturate(N . direction) with
`_TerrainLayer_BlendDetail`, else the composite splat height; source = vertex alpha, vertex red or
`_TerrainLayer_BlendMask`.r per keyword (`material/terrain_layer.rs`). Not ported: the variant
without a blend keyword (height above terrain; draws no meld), shore wetness, wetness layer.

Oracle (`sweep --sample 10 --set _TerrainLayer_BlendFactor=-1`: the meld needs the scene's
terrain): 8/10 exact (the two misses are `_SHOREWETNESSLAYER_ON`). Specular-setup overlays scale
the specular colour (shared detail code with Standard, 4-Way, Blend Layer).

Meld globals (traced, docs/archive/il2cpp/terrain-meld.md): the meld reads
`_Layer<i>_{Factor,Falloff,Smoothness,SpecularReflectivity,Metallic}`, which Terrain Blend
materials don't carry and the server decompile never sets. The client's TerrainTexturing
republishes the terrain material's `_Layer<i>_{Metallic,Factor,Falloff,Smoothness,
SpecularReflectivity}` and `_LayerFallback_{Albedo (raw),Metallic,Smoothness}` as same-named
globals, raw. The reference does exactly that (`refscene/terrain/mod.rs layer_globals`) and
rsf-game's meld carries the terrain metallic (`rust_surface.wesl terrain_meld`). Negative result:
before the trace the reference melded with all of them 0 (F0 0, metallic 0, hard layer blend),
which read as "+0.65 EV G-buffer F0" on hill_slope and made vanilla frames seem to prefer
metallic 0; with the traced globals Terrain Blend surfaces are ours / reference 1.00 on diffuse,
F0, smoothness and occlusion (hill_slope, spawn_square).

## Ocean in the reference

The dump's `drawlist.json` carries `ocean` (the WaterSystem's material, the globals the client's
water code sets: Beaufort-blended look, octave scales, attenuations; the camera-centred grid) with
`ocean_waves.bin` (rsf-game's displacement/slope arrays at the frame's wave clock, 0 in fidelity
mode) and `ocean_shore.bin` (shore map + terrain height). After the sky, the reference draws
`Nature/Water/Ocean` at water.quality 1 / reflections 0, tessellated (VS/HS/DS/PS, `d3d/tess.rs`,
`refscene/ocean/`): WATER_DEPTH_NORMALS into `_WaterSurfaceTexture`, then FORWARD over the
lit opaque + sky frame, which is also its RGBM pre-fog background. Export pass "Water Forward"
(rt0 frame, rt1 surface); `opaque_hdr`/`pre_post_hdr` read it, post runs on it, and the
`water` row compares it on our water pixels (`mask = "water"`, attrib's ocean-plane class).
Inputs (`refscene/ocean/globals.rs`; client code traced in docs/archive/il2cpp/water.md):
`_Water_PrimaryLighting` = the TOD light's colour.linear × intensity; `_Water_AmbientLighting` =
TOD's linear ambient colour in the client, SH band 0 in the reference (back faces / underwater
only); `_Water_ReflProbe` = the water system's own 256 px probe of the sky dome (reference: the
sky reflection); tessellation ranges (50, 100, 200, 300) × multipliers (16, 5, 3, 2) at
water.quality 1; no fog, cloud shadow, interaction, tropical shore or river water height. The
math port: docs/client/WATER.md.

What is left on the water class is input and content: vanilla's evening water is brighter and
whiter towards the sun with no sun term in its shader, so its probe carries clouds and sun glow
ours lacks; waves and foam do not coincide.

## Reference findings

- Our sky (rust_sky.wesl) matches vanilla's Scattering pass exactly above the horizon.
- Foliage: with the raw `_BaseColor` upload (`--raw-color _BaseColor`, = `base_color_multiplier`)
  the reference gives foliage diffuse and light 1.00 / 1.00, so RRP's foliage lighting
  (Lambert/pi, translucency, EnvBRDF indirect) is reproduced and the multiplier compensates
  nothing in the lighting; transmission adds little (direct/albedo 0.27 foliage vs 0.32 standard).
- Backlit rock looked darker in the reference than in ours only on the bevy_pbr path (bevy's
  env-map diffuse + flat ambient); RRP's SH + probe indirect matches (ours/ref 1.01).
- Not drawn by the reference: transparent passes other than the ocean, local lights, bloom (off in
  tier 1), the foliage instancing variant, shore wetness on terrain; the probe is box-mipped, not
  GGX-convolved.
