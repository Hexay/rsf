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
   as stored (gamma): the client's SetGlobalColor is SetGlobalVector, and the 2026-10-25 capture
   uploads `TOD_SunSkyColor` (0.75, 0.839, 1), `TOD_GroundColor` = AmbientColor unconverted.
   `TOD_Fogginess` is at least 0.25 (`sky::weather` MIN_FOGGINESS: captured with
   `weather.fog 0`; the client code is untraced). Sun disc per the Sun
   material (MeshScale 0.5 of the 8 tan(MeshSize/2) quad, brightness MeshBrightness x weather x
   (1 - fogginess)).
6. Lighting (`lighting`): the Light gets TOD's colour and runtimeLightIntensity x visibility;
   Unity's finalColor (lightsUseLinearIntensity off) = GammaToLinearSpace(colour x intensity),
   and RRP's Directional Lighting PS undoes the gamma intensity (`_LightColor.w` = intensity:
   rgb / GammaToLinearSpace(w) x w), so the light is linear colour x intensity with Lambert / pi
   (`lighting::sun_linear`; captured `_LightColor0` = (51.5, 47.7, 44.5, 6) at clear noon =
   intensity 8 x (1 - fogginess 0.25), reproduced exactly); indirect diffuse = TOD's flat
   AmbientColor.linear x ambient intensity (TOD Ambient mode Color -> RenderSettings Flat ->
   RRP's `IndirectLighting.UpdateAmbientProbe`, which the client's RustCamera calls for the main
   camera every frame) **plus** the sky probe's most blurred mip (2x2 per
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

- Runtime multipliers (client IL2CPP 26140533, `RustCamera` per-frame environment update called
  from `MainCamera.Update` before TOD's LateUpdate): runtimeLightIntensity = LightIntensity (8) x
  WeatherPreset DirectionalLightMultiplier x ocean factor; runtimeAmbientMultiplier =
  AmbientMultiplier (1) x AmbientLightMultiplier x environment x ocean; runtimeReflection-
  Multiplier likewise (reflection probe intensity, `global_SkyReflection_HDR.x` =
  GammaToLinearSpace(it)). Each moves toward its target at TransitionSpeed. Environment factors
  (EnvironmentVolumePropertiesCollection "Environment Properties") have no Outdoor entry
  (default 1); ocean factors lerp toward OceanOverrides by TransitionCurveLighting (1 on land).
  So on a clear day outdoors: intensity 8, ambient 1, reflection 1. No client code overrides
  AutoExposure or adds an exposure or brightness factor (searched, medium confidence).
- No light calibration remains: the former `SUN_SCALE` (0.66) stood in for the fogginess
  factor (sun visibility = 1 - fogginess) that the 0.25 floor now supplies.
- The fogginess floor is per biome and time of day, not 0.25 (traced, docs/archive/il2cpp/sky-environment.md):
  Climate.Update eases ClampsMin.Fogginess toward the camera's dominant biome's
  `ClimateParameters.FogDensity` (Dawn/Noon/Dusk/Night), then TOD fogginess = max(weather fog,
  floor). 0.25 is tundra noon; temperate noon 0.05 (ours −0.34 EV direct sun with `weather.fog 0`),
  tundra dusk 0.55. Ported (`sky/climate.rs`). The 2026-10-27 runtime trace (data/fidelity/
  trace2.toml) matched every biome's noon floor and fitted the easing: Lerp(fog, floor, 0.5 dt) per
  frame (exp(-0.495 t), rising and falling), also ported; the floor is the dominant biome's alone.
  Not ported: DeepSea's parameters at sea.
- Reflection intensity: `global_SkyReflection_HDR.x` = GammaToLinear(Lerp(night, day
  ReflectionMultiplier, LerpValue) × weather ReflectionMultiplier) fades probe reflections
  through twilight (−2.2 EV at LerpValue 0.5; daytime 1). Ported: `SkyFrame::reflection_intensity`
  scales the RRP probe (`misc.z`) and bevy's EnvironmentMapLight; the ocean's own probe is
  unscaled, as in vanilla.
- Grading order and the LUT path are inferred (pass shaders live in `RustClient_Data`, not read).
- Post volume biome weights: `lighting::biome_post` (1 - (1 - w)^2 of the point-sampled biome at
  the camera, biome order), fitted to the 2026-10-25 capture to 5 digits, client code untraced.
  Climate fog biome weights: not rendered.
- Not rendered: volumetric clouds (VolumeClouds, Clear_VClouds), the froxel biome/atmosphere fog,
  stars, moon mesh. VolumeClouds' client side (config pick by weather-seed hash, per-frame lerp,
  every pass global, quality step counts, shadow map, wind clock, 4x4 block march) is traced in
  docs/archive/il2cpp/clouds.md. Ported from it: 8 shadow steps, the shadow eye on the R + 2500
  sphere, the seed-hash config pick, the convar colour-scale override. The runtime tracer
  (2026-10-25, tools/il2cpp/tracer) corrected two points: the march uploads `_StepCount` 64 /
  `_StepCountLow` 64 (the user's client at QualityLevel Low; ported), and
  `_VerticalProfileBottomOffset` is 0.55, not 0 (the config's BottomEnd again). Not yet: the
  server-synced wind clock, storm layers, OverrideCloudConfig / override-preset configs, the 4x4
  block reprojection.
