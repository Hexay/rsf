# The "Primary Reflection Probe" (client 26140533)

> Archived 2026-11-24: client-render trace record, idle since Oct 29; cited by rsf-game sources.

What fills `global_SkyReflection`, the 64² RGBA16F cube that RRP's indirect diffuse
(`albedo × (SH + probe(R, mip 6))`) and specular sample. Sources: TOD/RRP C#
(`out/decomp/firstpass/TOD_Sky.cs`, `out/decomp/renderpipeline/`), the client bundles
(`rsf-assets-scan --behaviour TOD_Sky`, UnityPy on `maps.bundle`), and the gputap / RenderDoc
captures. IL2CPP was not needed: TOD and RRP ship as plain assemblies, and the capture confirms
the values that client statics could override.

## Summary

- **Owner: TOD_Sky**, not ReflectionProbeEx (that one is WaterSystem's 256 px ocean probe,
  docs/archive/il2cpp/water.md). `TOD_Sky.ReflectionProbeState.InitializePrimary` instantiates the
  scene's `Reflection.ProbePrefab` as "Primary Reflection Probe" with an infinite box
  (`TOD_Sky.cs:25-45`). It is a plain Unity **realtime `ReflectionProbe`**.
- **Scene settings** (`BuildPlayer-Procedural Map`, TOD_Sky `Reflection`): `Mode = 1` (Cubemap),
  `ClearFlags = 1` (Skybox), `CullingMask = 1084293120` = layers **16 World, 21 Construction,
  23 Terrain, 30 Tree** (rsf-physics `layers.rs`). No Default, Deployed, Water, Player, Clutter,
  Debris or the TOD dome's layers: grass, water, players and the volumetric clouds are absent.
- **Prefab** (`Procedural Map.sharedAssets` GameObject 153, ReflectionProbe #183): near **0.1**,
  far **100**, shadowDistance 100, HDR, box projection off, resolution 128 (overridden).
  Because `ProbePrefab` is set, `UpdateProbeProperties` does **not** copy the camera's planes:
  the probe sees 100 m and the skybox beyond.
- **Per update** (`UpdateProbeProperties`, `TOD_Sky.cs:421-440`): mode Realtime, position =
  `Components.DomeTransform.position` (the TOD dome sits on the camera), intensity =
  `RenderSettings.reflectionIntensity`, clearFlags/mask from the scene, refresh ViaScripting,
  `timeSlicingMode = TOD_Sky.ReflectionTimeSlicing` (static, default IndividualFaces),
  `resolution = ClosestPowerOfTwo(TOD_Sky.ReflectionResolution)` (static, default 64; the capture
  is 64²), background = the TOD camera's colour.
- **Cadence** (`UpdateRenderSettings`, `TOD_Sky.cs:670-682`): every `ReflectionUpdateInterval`
  (static, 1 s) `RenderToProbe` renders the *Dst* secondary probe ("Secondary Reflection Probe",
  zero-size box, importance 0) time-sliced; while it is not rendering, Src and Dst swap and the
  primary is `ReflectionProbe.BlendCubemap(Src, Dst, t / interval)` each frame. Capture evidence:
  every gputap frame starts with 42 draws into "Primary Reflection Probe" (6 faces × 7 mips)
  sampling two "Secondary Reflection Probe" cubes (`out/state/26140533/run4/gputap-raw/*`,
  seq 1-42). None of the 30 gputap frames on disk caught a secondary face render.
- **How it renders** (RRP, `CameraRenderer.Render`): the probe camera is `CameraType.Reflection`
  on the deferred path: G-buffer, **no DeferredIndirectLighting** (`SkipPass`, its RT3 is the
  G-buffer pass's own albedo × (SH + previous probe) + emission), RRP's sun light with shadows
  up to `min(shadows.maxDistance, far) = 100`, then `SkyboxPass` (clearFlags Skybox →
  `DrawSkybox`, the TOD Skybox material: no Mie lobe, halo or sun disc), forward opaque,
  transparents. No post (cameraType > SceneView).
- **Binding**: `ApplyCameraOverrides` / RustCamera's reflection update set
  `global_SkyReflection = probe.texture` and `global_SkyReflection_HDR =
  (GammaToLinearSpace(probe.intensity), 1)` (docs/archive/il2cpp/sky-environment.md § 3).
- **Mips**: Unity's own realtime-probe convolution. Against a box reduction of the captured
  mip 0, mip 1 differs by 2 %, mips 2-5 by 8-29 % (blurrier), mip 6 (1×1) by 1-5 %: **mip 6 is
  the face mean**, which is all the indirect diffuse reads. Specular reads mips ≈ 5-6 on rough
  surfaces.

- **Sky in the probe** = `Time of Day/Skybox` (`out/client/sky/dxbc/all/Time_of_Day_Skybox`):
  the scattering in the vertex shader (renormalised max-y ray, Rayleigh phase, no Mie, no halo,
  fog mix, ×Brightness, ^Contrast), below the horizon `GroundColor^Contrast` outright. The
  captured sky matches the **HDR, non-LINEAR variant** (vs-b3: `sqrt(colour)`), not HDR+LINEAR
  (vs-b4: raw), although the scene asks for ColorSpace Linear / ColorRange HDR: our raw sky
  was 0.2-0.4× the captured one, its sqrt within ~10-20 %.
- **Not in the cube despite World layer**: spawn_square's shipping containers and harbour
  walls (World + `MeshLOD` + `RendererBatch`), right next to the camera. Terrain, rocks, cliffs,
  trees and distant blocks are there. Mechanism untraced (Rust's occludee culling from
  MeshLOD's OccludeeParams, or `m_RenderDynamicObjects = false` with only batched/static
  renderers drawn).

## Captured cube (spawn_square, RenderDoc draw 4715 t12)

`out/oracle/monument/vanilla_sky_cube.exr`. Terrain, rocks, trees and distant monument blocks
within 100 m, a flat hazy sky; no clouds, grass, ocean, containers or walls. Mip 6 per face:
+X (0.30, 0.40, 0.50), -X (0.30, 0.38, 0.47), +Y (0.45, 0.71, 1.07), -Y (0.16, 0.12, 0.06),
+Z (0.39, 0.55, 0.75), -Z (0.22, 0.23, 0.23). The sky at 45° is the same on all four sides
(0.336 ± 0.002 R): no sun-azimuth dependence, unexplained. Oddity: the +Y face's upper half
repeats the +Z face's upper half row for row; not explained (time-sliced face or blend
artefact).

## Formulas

```
probe(dir) = BlendCubemap(Src, Dst, t/1s)
face       = render(cam at camera pos, 90°, near 0.1, far 100, mask World|Construction|Terrain|Tree)
pixel      = G-buffer RT3 (albedo·(SH + probe_prev(mip 6)) + emission) + sun (shadowed ≤ 100 m)
           | skybox(dir) where nothing within 100 m
mips       = Unity GGX-style convolution (mip 6 ≈ face mean)
```

## rsf-game (crates/rsf-game/src/probe, feature `probe`)

Six 64² Bevy cameras on render layer `probe::LAYER` (terrain + prefab draws on the mask's
Unity layers, minus MeshLOD objects), lit by our RRP pass without shadows; a box of half-size
100 m (= the faces' far planes) draws sqrt(sky-only cube) above and sqrt(Ground^Contrast)
below the horizon; faces x-flipped into the cube, box-filtered mips. The faces carry
`Disabled` outside PostUpdate..extraction so single-camera Update queries never see them;
`rrp::ProbeOnlyVisible` keeps probe-only visibility out of streaming and the dumps.
Offline (fidelity) all faces render every frame (deterministic, settled before capture);
live one face per frame (IndividualFaces-like). Remaining differences: no sun shadows in the
faces, box (not convolved) mips 2-5, no Src/Dst blend, the probe's previous-cube ambient
comes through our full indirect (incl. specular) term.

spawn_square result (probe faces vs captured cube, mip-6 face means, ours/vanilla):
+X 0.95/0.85/0.86, -X 0.80/0.69/0.68, +Y 0.65/0.59/0.60, -Y 1.33/1.46/2.23,
+Z 0.84/0.70/0.67, -Z 0.89/0.85/0.91 (sky-only cube before: -Y 2.1/4.2/11.8, -Z 2.1/3.3/5.0).
-Y is our grey road splat vs vanilla's brown grass under the camera.

## Open

- A vanilla capture of a secondary-probe face render (any frame where the time-sliced Dst
  renders) would show the face pass's G-buffer RT3 and shadow use directly.
- `ReflectionResolution` / `UpdateInterval` / `TimeSlicing` are statics a client convar may set;
  only the resolution is confirmed (64).
