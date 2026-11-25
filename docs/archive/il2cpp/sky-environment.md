# Sky / environment lighting multipliers and exposure (client 26140533)

> Archived 2026-11-24: client-render trace record, idle since Oct 29; cited by rsf-game sources.

Read-only trace. Decompiles under `out/il2cpp/26140533/trace/sky-env/` (untracked). TOD / RRP maths
from the server-install C# (`out/decomp/firstpass`, `out/decomp/renderpipeline`).

## Summary

- **The "land 0.5-1 EV darker" result is out of date.** It comes from the 2026-10-24 attribution,
  which ran before the 2026-10-25 input fixes (`SUN_SCALE` 0.66 replaced by fog 0.25, tundra
  grading, raw TOD colours). Now our director-mode `inputs.json` for spawn_square
  (`out/fidelity/vanilla-20261025-1414/ours-after2`) matches the vanilla capture value for value:
  sun `_LightColor0` (51.5, 47.7, 44.5, w 6), flat ambient `ambient_SHA*`, exposure 1.68179
  (= 2^0.75, the -0.75 EV clamp), all grading globals and fogginess. Only the pose and the near
  plane differ. With the captured inputs replayed (`passdiff-replay`), light_accumulation is
  +0.07 EV and post_output +0.14 EV: ours is slightly brighter and bluer, not darker. The
  remaining offline post_output -0.24 EV (`pd-after2`) comes with identical lighting inputs, so
  it is pose and content (clouds, entities), not sun, ambient or exposure.
- **Traced: the 0.25 fogginess floor.** Climate.Update builds a minimum clamp from the camera's
  dominant biome, `ClimateParameters.FogDensity`, which is a Float4 (Dawn/Noon/Dusk/Night)
  blended by time of day. Then `WeatherState.Max(ClampsMin)` runs before `Apply(TOD_Sky)`.
  Tundra noon is 0.25, which is what the capture showed. Other biomes: temperate noon 0.05,
  arid 0, arctic 0.35, jungle 0.05; tundra dawn/dusk 0.55, arctic dawn/dusk 0.75. Our constant
  `MIN_FOGGINESS` 0.25 is right only for tundra at noon. This floor sets SunVisibility
  (1 - fog), so it drives sun intensity, sun-mesh brightness and the sky fog term.
- **Confirmed: the RustCamera per-frame multipliers**, with new details:
  - A static gate flag: when it is false, all three factors are 1.
  - Client override statics: a value ≥ 0 replaces the factor.
  - Reflection: `ReflectionMultiplier × factor × ReflectionMaxClamp`, then
    `RenderSettings.reflectionIntensity = Lerp(night, day, clamp01(LerpValue))`, then
    `global_SkyReflection_HDR = (GammaToLinearSpace(probe.intensity), 1, 0, 0)` (names
    decrypted with declit).
  - Night ReflectionMultiplier is 0, so reflections fade to 0 through twilight. rsf-game never
    applies a reflection intensity.
- **Exposure: no client difference.** RRP AutoExposure is `compensation / clamp(avg_50-95%,
  2^minLum, 2^maxLum)`. No client override was found, and the captured value equals ours.
  `fx.exposure`, `fx.contrast` and the other `fx.*` entries are options-UI items (CreateTabs in
  `%b03f37…`); their effect is not traced, but their defaults have no effect on the capture.
- **No client code changes daytime sun or ambient outdoors.** The light-colour override blend in
  RustCamera converges to TOD's own colours when no environment volume applies.

## Formulas

Per frame, in this order (Climate.Update, then MainCamera → RustCamera env update, then TOD
LateUpdate):

1. **Weather state** (Climate.Update `0x183a85660`):
   - `WeatherState.Fade(prev, target, blend)` (as in the server), then `.Override(WeatherOverrides)`
     (the server's `weather.*` convars). DeepSea blending follows.
   - Biome: `Climate.%ddfb5574` (`0x183a8d790`) gives `(cpA, cpB, w)`. `cpA` = the ClimateParameters
     of the dominant biome at the camera (TerrainBiomeMap max type; Arid 0x58, Temperate 0x60,
     Tundra 0x68, Arctic 0x70, Jungle 0x78; Temperate with no terrain; DeepSea 0x80 at sea).
     `cpB` = the strongest other biome. `w` = their blend.
   - `t = cpA.FogDensity.FindBlendParameters(sky, out src, out dst)` (server `Climate.Value4`:
     night→dawn→noon→dusk→night on `(180 - SunZenith)/180`, ±1/9 around 0.5, the side chosen by
     the nearer of sunrise/sunset). Then `fogTarget = Lerp(src, dst, t)`.
   - `k = dt × BlendingSpeed` (BlendingSpeed default 1). k = 1 while the loading screen is up.
   - `ClampsMin.Atmosphere.Fogginess = stepTowards(cur, Lerp(cur, fogTarget, k), 3k)` (at most 3k per frame).
   - `ClampsMax.Atmosphere.Brightness = MainCamera.lightFactor (field 0xC8, the
     runtimeLightIntensity factor) × WeatherState.Atmosphere.Brightness`, or -1 with no camera.
     Same 3k step limit.
   - Fog-object density = `((WeatherState.FogMultiplier - 1) × clamp01(TOD.Atmosphere.Fogginess)
     + 1) × (underground ? 0 : 1)`. It feeds the atmosphere/biome fog, which we do not render.
     Clear FogMultiplier is 5, so at fog 0.25 this is 2.0.
   - Then `WeatherState.Max(ClampsMin)` (`0x181a36220`, verified as per-field max),
     `.Min(ClampsMax)`, `.Apply(TOD_Sky)` (`0x181a3a8d0`: copies Atmosphere
     Rayleigh/Mie/Brightness/Contrast/NightB/NightC/Directionality/Fogginess and the Clouds block).
   - So: `TOD.Fogginess = max(weatherFog after override, biome FogDensity(time))`.
2. **TOD light** (firstpass TOD_Sky):
   - `SunVisibility = (1 - Fogginess) × clamp01((LerpValue - 0.1) / 0.9)`, where
     `LerpValue = InverseLerp(105, 90, SunZenith)`.
   - `Light.intensity = SunVisibility × Day.runtimeLightIntensity`.
   - `Light.color = Day.LightColor(dayTime)`, with alpha applied.
3. **RustCamera factors** (shared generic `RustCamera<object>`). Each factor `f` steps toward its
   target at `dt × _fd282e8a` per frame. Gate = static byte at `TI_%924982ae…%f2881feb` statics
   +0x292: when it is 0, f = 1. Override = statics of `TI_%bfb8ea6e…%fa9a7062`: when the value is
   ≥ 0, f = that value.
   - Light (`%40ebebf5`, `0x1890D5AB0`): target = env factor `_0237f1bb` × `WeatherState.DirectionalLightMultiplier`
     (override +0xdc). Sets `Day/Night.runtimeLightIntensity = LightIntensity × f`, with
     LightIntensity 8 (day) / 0 (night).
   - Ambient (`%d0f48b67`, `0x1890D5D60`): target = `_af03fd28 × envFactor[slot] ×
     AmbientLightMultiplier`, applied with MoveTowards (override +0x128). Sets
     `runtimeAmbientMultiplier = AmbientMultiplier × f`, with AmbientMultiplier 1 (day) / 0 (night).
   - Reflection (`%b8cdfabc`, `0x1890D4E50`): target = `_64f0b7ca × envFactor[slot] ×
     ReflectionMultiplier` (override +0xd4). Sets `runtimeReflectionMultiplier =
     ReflectionMultiplier × f × ReflectionMaxClamp` (day 1×f×1, night 0).
     - `RenderSettings.reflectionIntensity = Lerp(night, day, clamp01(TOD LerpValue))`.
     - `probe.intensity = reflectionIntensity`.
     - `SetGlobalTexture("global_SkyReflection", probe.texture)`.
     - `SetGlobalVector("global_SkyReflection_HDR", (GammaToLinearSpace(probe.intensity), 1, 0, 0))`.
     - A TOD static +0xbc is set to 1.0 for the main camera, otherwise 0.1.
   - Sun/moon mesh (`%b168be7f`, `0x1890D6A30`): `Sun.MeshBrightness = f × base` (base 200), with
     target = `_116b187d × SunMeshBrightnessMultiplier` (Clear 2). The shader's ×(1 - fog) gives
     the captured 300.
   - Colour overrides (`%4ee5fca0`, `0x1890DC320`): three weights step toward targets
     (`_eb2d…`, `_0aa4…`, `_5c50…`), and are forced to 1 under a player-state flag.
     - `Light.color = Lerp(overrideColor, TOD light colour, clamp01(w1))`.
     - Two TOD colour blocks are lerped from override colours by `w2` and `w3`.
     - Outdoors the TOD values pass through.
4. **TOD ambient (Color mode)**: `ambientLight = AmbientColor`, `ambientIntensity =
   Lerp(Night.runtimeAmbient, Day.runtimeAmbient, LerpValue)`. In RRP
   (`IndirectLighting.UpdateAmbientProbe`), Flat mode gives
   `SH = ambientSkyColor.linear × ambientIntensity`, and `global_MainLightingAtten =
   ambientIntensity`.
5. **Unity/RRP light**: finalColor = `GammaToLinearSpace(colour × intensity)`; the RRP PS divides by
   `GammaToLinearSpace(w)` and multiplies by `w`, with Lambert/π. This is already in
   `lighting::sun_linear` and matches the capture.
6. **Auto exposure (RRP)**: histogram percentiles `filtering` (50, 95), clamped to [1, 99];
   `params1 = (lo/100, hi/100, 2^minLuminance, 2^maxLuminance)`; `params2 = (speedDown, speedUp,
   exposureCompensation, dt)`. Exposure = `compensation / clamp(avg, 2^min, 2^max)`. It is fixed
   in the editor or when type = Fixed, progressive otherwise (the speed shaping is in the compute
   shader, not read).

7. **Client clock vs EnvSync** (2026-10-27; `EnvSync::Update` 0x1826b4ed0; the four offset
   writers 0x1826b4530/4790/4a20/4c70 all compute `FromBinary(dateTime) − client DateTime`):
   - **Each sync:** a sync stores a pending `TimeSpan` offset.
   - **Each frame:** if `|offset| < 60 min`, the client adds `FromHours(offset_h × dt × 0.2)` to
     `TOD_Cycle.DateTime` and takes it off the offset. Otherwise it applies the whole offset at
     once.
   - **Meanwhile:** TOD_Time keeps running: `1440 / DayLengthInMinutes` (80 → 18) linear seconds
     per real second, mapped through `TimeCurve` (`UseTimeCurve` on). The curve keys are (0,0),
     (3.3,9), (21.7,18) and (24,24), sampled hourly and interpolated linearly, so hours run about
     0.5× between 09:00 and 18:00 and 1.1–5× at night (`rsf-assets-scan --sky`).
   - **Override:** a client-only float (≥ 0) overrides the hour every frame (whole minutes); it is
     not server-settable.
   - **Trace 2 check:** after a snap, the drift rate decayed −40 → −8 mdeg/s over 8 s
     (e^(−1.6) ≈ 0.2); a re-sent pinned noon then pulled the client back smoothly.
   - **Consequence:** under a time pinned and re-sent every P s, the client sits
     `rate(T) × P / (1 − e^(−0.2 P))` game seconds ahead: 50 s at noon, 265 s at 05:30–07:30,
     435 s at 20:30, for P = 1.
   - **Trace 3 check (2026-10-28):** a flat 99 s lead was subtracted. The client then sat 49 s
     behind at noon, 0.46° ahead at dawn and 0.92° ahead at 20:30, matching the curve's rates.
   - **Fix:** the director now sends a 70 min detour, then T, then T − lead(T).
     `fidelity::client_clock` models this, and rsf-game's live clock follows the same curve.

## Evidence

| What | Method / VA | How reached |
|---|---|---|
| Climate.Update client | `Climate::Update` 0x183a85660 | `find Climate::` |
| Biome pick | `Climate::%ddfb5574` 0x183a8d790 | callee of Update; TI `Climate.ClimateParameters`, TerrainBiomeMap calls |
| Max / Min / Apply | `WeatherPreset::%cb1362b5` 0x181a36220 (per-field max), `%ededed06` 0x181a31910, `%35dcaee7` 0x181a3a8d0 | callees, field offsets from `WeatherPreset__Fields` / `TOD_AtmosphereParameters__Fields` (Fogginess +0x2c, Brightness +0x18) |
| Camera light factor getter | FUN_18012f1c0 (MainCamera instance field 0xC8, else -1) | callee in Update |
| RustCamera env methods | 0x1890D5AB0 / 0x1890D5D60 / 0x1890D4E50 / 0x1890D6A30 / 0x1890DC320 | `constructedGenericMethods.tsv` `RustCamera`1[System/Object]` entries taking `(TOD_Sky, WeatherPreset)` |
| `global_SkyReflection(_HDR)` names | rc_0x1890D4E50.c | `declit.py` |
| GammaToLinear on HDR.x | icall slot 0x19170A3C0 in 0x1890D4E50 | as given |
| Data | `rsf-assets-scan --sky` (Climate FogDensity per biome, TOD Day/Night multipliers, presets) | run read-only |
| Inputs equal to capture | `ours-after2/passes/spawn_square/inputs.json` vs `ours-replay/...` | diff script (scratchpad) |

## Differences vs our code

1. `crates/rsf-game/src/sky/weather.rs:12-15, 179`: `MIN_FOGGINESS` 0.25 should become
   `max(fog, FogDensity[dominant biome at camera](FindBlendParameters))`, eased by
   `Lerp(cur, target, dt)` with a 3·dt step limit (instant on load). The data is already read
   (`crates/rsf-assets/src/sky/weather.rs:92` `fog_density`); the point-sampled camera biome is
   in `lighting::biome_post`. Expected sun-term effect (`intensity ∝ 1 - fog`):
   - With `weather.fog 0`: temperate noon floor 0.05, so vanilla 7.6 vs our 6 = **ours -0.34 EV**
     on direct light. Arctic noon 0.35: ours +0.22 EV. Arid noon 0: ours -0.42 EV.
   - Tundra between noon and dusk (floor up to 0.55): **ours up to +0.74 EV** too bright.
   - With the Clear preset and no override (fog 0.35), the floor matters only where FogDensity
     > 0.35 (tundra/arctic around dawn/dusk, arctic night).
   - The same floor feeds `sun_mesh_brightness` (`sky/state.rs:157`) and the sky scatter fog
     (`state.rs:169`).
2. Reflection intensity is never applied. `sky/state.rs` has no reflection multiplier;
   `rsf-assets` reads `reflection_multiplier` but nothing consumes it, and
   `tools/shader-oracle/src/refscene/globals.rs:67` hard-codes HDR (1, 1). Add
   `refl = Lerp(night.refl, day.refl, clamp01(lerp)) × weather.ReflectionMultiplier` and scale
   the specular probe and the probe diffuse term by `GammaToLinearSpace(refl)`. Effect: 0 by day
   (LerpValue = 1 whenever the sun is up). At LerpValue 0.5 (sun ~7.5° below the horizon) the
   probe terms are ×0.21 (-2.2 EV). At night they are 0.
3. Sun and ambient chain (`sky/state.rs:126-130`, `lighting/mod.rs:46-56`): equivalent to the
   client outdoors. Exposure (`lighting/exposure.rs`): equivalent; vanilla sits on the same 2^0.75
   clamp.
4. Not rendered, possible distant-land effect only: atmosphere/biome fog. Its density is
   `FogMultiplier` scaled by fogginess (above), plus SpatialBiomeFog fed by FogAmbientIntensity
   (temperate/tundra noon 2.5) and FogLightBoost (tundra 1.2). Its in-scatter brightens distant
   terrain in vanilla. It is a candidate for the `distant` and far-terrain bias, not for near land.

## Open questions

- Is the second biome (`cpB`, `w` from `%ddfb5574`) used for the fog floor? In the decompile only
  `cpA`'s FogDensity feeds ClampsMin. The Lerp chain at Update lines ~592-600 is garbled by
  Ghidra; confirm in the disassembly before porting.
- Which flag is the gate (`%924982ae…` statics +0x292), and what are the override statics
  (`%bfb8ea6e…` +0xd4/+0xdc/+0x128)? They are probably client convars. Running declit on their
  registration code would name them.
- What are the defaults of the `fx.*` options (exposure, contrast, saturation, …), and what volume
  parameters do they drive? The capture says neutral, but this is not traced.
- What sets the colour-override targets (`_eb2d…`, `_0aa4…`, `_5c50…`) and the environment
  factors (`_0237…`, `_af03…`, `_64f0…`)? These are EnvironmentVolume paths; they only matter
  indoors, in caves, or at sea.
- The progressive-exposure speed curve (compute shader `KAutoExposureAvgLuminance_progressive`)
  has not been read. Ours (`exposure.rs`) brightens at speedDown and darkens instantly.
