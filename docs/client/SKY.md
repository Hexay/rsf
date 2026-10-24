# Sky, sun, ambient, exposure (rsf-game)

rsf-game's sky and lighting reproduce vanilla's "Time of Day" (TOD_Sky) setup and the Rust Render
Pipeline's post chain, from data read out of the player's client install. Code:
`crates/rsf-assets/src/sky/` (readers), `crates/rsf-game/src/sky/` (clock, weather, sun/moon,
scattering, dome), `crates/rsf-game/src/lighting/` (lights, ambient, reflections, post),
`crates/rsf-game/assets/shaders/rust_sky.wesl`, `rust_post.wgsl`.

Sources for the maths: the TOD C# (`Assembly-CSharp-firstpass`, decompile with `ilspycmd` into
`out/decomp/firstpass/`), Rust.RenderPipeline (`out/decomp/renderpipeline/`), Climate/WeatherPreset
in Assembly-CSharp, and the disassembly of `Hidden/Time of Day/Scattering` and `Time of Day/Sun`.
Never copy them into tracked files.

## Data read (`rsf_assets::sky::load`, `rsf-assets-scan --sky`)

| Data | Where | Used for |
|---|---|---|
| TOD_Sky (World lat -10 / lon -25 / UTC 0, Atmosphere, Day/Night gradients, Sun, Moon, Light.MinimumHeight, Fog/Ambient modes) | section `BuildPlayer-Procedural Map` | sun/moon position, light colour/intensity, ambient, sky inputs |
| TOD_Time.DayLengthInMinutes (80) | same | client clock between EnvSync updates |
| Global post Volumes (`main_base_RRP`, `main_biome_temperate_RRP`, ...) | same; profiles in content.bundle | auto exposure range, grading, Hable curve |
| Climate (weather chances, WeatherPresets, per-biome fog) | `BuildPlayer-AssetScene-world` | weather schedule; fog params (read, not yet rendered) |
| WeatherPreset x10 (Clear: Rayleigh 1.05, Mie 0.95, Brightness 1.45, Contrast 1.05, Directionality 0.7, Fogginess 0.35, sun mesh x2) | content.bundle | atmosphere over TOD's own values |

## Pipeline

1. Clock (`sky::clock`): EnvSync `dateTime` (DateTime.ToBinary) when joined, then advancing at the
   client's day length; fidelity scenes' clock offline; `--time <h>` (on 2024-06-01) otherwise.
2. Weather (`sky::weather`, port of Climate.Update): one preset per 18 game hours by
   `World.Seed` (the map file's seed), 6 h SmoothStep fade, then the server's replicated
   `weather.*` convars override (negative = none), as WeatherPreset.Apply puts them on TOD_Sky.
3. Sun/moon (`sky::celestial`, port of TOD_Sky.UpdateCelestials): Schlyter's orbital formulas at
   the sky's latitude/longitude. The light never sinks below `(1 - MinimumHeight) * 90` degrees
   zenith.
4. Colours (`sky::state`): gradients evaluated at sun zenith / 90 (alpha premultiplied),
   day/night lerp (zenith 105 -> 90), light intensity = LightIntensity x weather x visibility.
5. Sky dome (`rust_sky.wesl`, `sky::scatter`): the scattering pass's per-pixel maths (TOD's
   two-sample O'Neil model with the GPU differences: renormalised clamped ray, night
   brightness/contrast, halo power 1/HaloSize, ground blend, no HDR->LDR). TOD colours go in
   linearised (Shader.SetGlobalColor does that in a linear project). Sun disc per the Sun
   material (MeshScale 0.5 of the 8 tan(MeshSize/2) quad, brightness MeshBrightness x weather x
   (1 - fogginess)).
6. Lighting (`lighting`): sun = gamma_to_linear(colour x intensity) (lightsUseLinearIntensity off),
   x pi for Bevy's Lambert; indirect diffuse = TOD's flat AmbientColor x ambient intensity (TOD
   Ambient mode Color, as `GlobalAmbientLight`) **plus** the sky probe's most blurred mip (2x2 per
   face, as the environment map's diffuse map): Rust's deferred pixel shaders (Rust/Standard and
   Core/Foliage DXBC, the `ambient_SHA*` block) add `texCUBElod(probe, R or lerp(N, R), 5..6)` to the
   SH before multiplying by albedo (RRP's main camera runs the same term in its
   `DeferredIndirectLighting` pass instead: `docs/client/FIDELITY.md` § Vanilla reference renderer).
   Without that term shadowed and vertical surfaces (foliage,
   walls) went near black. Reflections = the sky cubemap (no Mie/halo, as the Skybox material).
7. Post (`rust_post.wgsl`, `lighting::grade`): auto exposure (histogram 50-95 %, -0.75..5 EV,
   compensation 1) measured by reading back our own frames and inverting the curve; post exposure
   +0.5 EV, white balance, LogC contrast, lift/gamma/gain, saturation, Hable "Custom" curve
   (ToneMapping mode 4). Bevy tonemapping is off; the camera renders HDR.

## Approximated or missing

- `runtimeLightIntensity` / `runtimeAmbientMultiplier` are set by IL2CPP client code; the sun and
  ambient scales (`lighting::SUN_SCALE` 0.13, `AMBIENT_SCALE` 4) are calibrated against the
  tier-1 frames (2026-10-19, `out/fidelity/sky-a*`): with them the sky patches of beach_sea and
  spawn_square land within about 15/255 of vanilla. Sky patches do not constrain the ambient;
  after the probe term (2026-10-23) ambient 6 instead of 4 moved spawn_square only 0.03 EV, so 4
  stays.
- Grading order and the LUT path are inferred (pass shaders live in `RustClient_Data`, not read).
- Biome weights of the post volumes (temperate only) and of climate fog: runtime code.
- Not rendered: volumetric clouds (VolumeClouds, Clear_VClouds), the froxel biome/atmosphere fog,
  stars, moon mesh.
