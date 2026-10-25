# 14 — Facepunch's client benchmark scenes

Client build 26140533 (`appmanifest_252490.acf`), read 2026-10-24. Facepunch assets: extracted
copies only under `out/bench/<build>/` (gitignored), never tracked.

## Where they live

- All six are scenes in `Bundles/maps/maps.bundle` (scene bundle, 33 scenes), nodes
  `BuildPlayer-<Scene>` + `BuildPlayer-<Scene>.sharedAssets`:
  `BaseRaidBenchmark`, `BiomeBenchmark`, `ClothingBenchmark`, `FireworkBenchmark`,
  `MonumentBenchmark`, `PlayerModelBenchmark`. No `HitDetection` scene: `HitDetectionBenchmark`
  sits in `ClothingBenchmark`.
- Player build scenes (`globalgamemanagers`) are only `Bootstrap` and `CodeStrippingScene`; the
  benchmark scenes load from the bundle like maps.
- Scripts: `\Assets\Benchmark\*.cs`, `\Assets\Benchmark\Scripts\{BenchmarkScene,Benchmarking,Building}.cs`,
  `\Assets\Scripts\Client\BenchmarkInfo.cs` (IL2CPP source paths in `out/il2cpp/meta-strings.txt`).
  Server decompile has field shells only.
- Every scene carries a full copy of the in-game "Main Camera" (RRP passes, TOD_Camera, post
  volumes) and a `Sky Dome` (TOD_Sky: 26 Apr 1983 10:00, lat -10 lon -25, `TOD_Time`
  DayLengthInMinutes 80, ProgressTime 1). No Animator, PlayableDirector, AnimationClip or camera
  path anywhere in these scenes: motion is scripted (vantage points, `FlyingSpeed`).

## Per scene (serialized fields; `BenchmarkScene` base = Title, Ident, MaxNumberOfFrames, MaxNumberOfSeconds)

| Scene | Components (GameObject) | Config |
|---|---|---|
| BaseRaidBenchmark | `BaseRaidBenchmarkScene` ("BaseRaidBenchmark") | Ident `<runtimeControlled>`, 10 s. TerrainConfig `Terrain4`; WorldSetupPrefab `BaseRaid World Setup` (sharedAssets: WorldSetup + 37 procgen steps, no rivers); PlayerPrefab `player.prefab`, ClientPrefab `system/client.prefab`, SoundManagerPrefab `system/sound_manager.prefab`. Runs: `gunfight100` (100 players, BaseCount 5, BaseJsons [5446, 21709, 26172, 39164], no middle base); `baseRaid100` (same + SpawnBaseInMiddle, MiddleBase `Base26172+Spawns`). Camera starts (0,10,-950). |
| BiomeBenchmark | `BiomeBenchmarkScene` ("BiomeBenchmark") | Ident/Title `runtime-controlled`, 60 s. BiomesToTest -1 (all), IslandWidth 300, IslandHeight 1000, IslandGap 50, FlyingSpeed 16, StreamingPause 4 s, Debug* 0. TerrainConfig `Terrain4`; WorldSetupPrefab `BiomeBenchmark World Setup` (40 steps incl. river layout/mesh/terrain/texture/objects). Islands are generated at run time, one per biome, flown over. |
| ClothingBenchmark | `ClothingBenchmarkScene` ("Benchmark-Dressing"), `HitDetectionBenchmark` ("Benchmark-HitDetection"), Ground mesh | Dressing: `playermodel;dressing` "Dressing Every Frame", 30 frames, ChangeClothingEveryFrame 1, `player_model.prefab`. Hit detection: `playermodel;hit_detection`, 360 frames, `player_model.prefab` + `player_collision.prefab`. Camera (-7.35, 2.25, 3.62). |
| FireworkBenchmark | 5x `FireworkBenchmarkScene` (`Firework_Benchmark-N`) + `batching`, `lod`, `sound_manager` | Idents `fireworks;10/50/100/250/500`, fireworkCount = N, 20 s each. shellTypes: fireworkshell{blue,champagne,green,orange,red,violet,pattern}. Camera (0,150,-200). |
| MonumentBenchmark | `MonumentBenchmarkScene` ("Benchmark_Monument") + Terrain (`TerrainMeta` config `Terrain4`, terrainData `CraggyIsland` from `CraggyIsland_Nexus.sharedAssets`), Water System | Ident `monument`, 10 s per point. vantagePoints = nested chain 10m/100m/250m/500m/1000m; world pos (-7.07,10,7.07), (-75.4,35.9,75.4), (-246.1,100.6,246.1), (-587.6,230.0,587.6), (-1270.6,488.8,1270.6), all rot (x,y,z,w) = (0.0500, 0.9160, -0.1206, 0.3794) (looking down at origin). Coroutine pulls prefabs from `GameManifest`, spawns each monument at origin, logs per-name timings, destroys (ISIL `MonumentBenchmarkScene_NestedType__DoMonumentBenchmark_d__6`). |
| PlayerModelBenchmark | `Benchmarks - Anim` (6), `Benchmarks - Idle` (6), `Benchmarks - Baseline` (1, inactive), BackgroundPlane | All 1000 frames, ModelCount 100, `player_model.prefab`. LodLevel 0-3 = LOD, 4 = culled, 5 = invisible; Anim set has UseRandomAnims 1. Idents `pm_100_{lod0..lod3,culled,invis}[_anim]`, `pm_baseline` (0 models). Camera (-2, 1.8, 0). |

## Base JSONs (`Benchmark.Building`)

TextAssets in `BuildPlayer-BaseRaidBenchmark.sharedAssets`, extracted to
`out/bench/26140533/BaseRaidBenchmark.<name>.json`. Shape: `{Id, BuildingEntities[{NetId, ResPath,
ParentNetId, Pos, RotEuler, SkinID, Grade, Model}], SpawnMarkers?[{Pos, RotEuler, Type}]}`; root
`Pos` is world space on the source server's map (footprints ~15-25 m), parented entities local.
Grade -1 = none (deployables).

| Name | Bytes | Entities | Grades | Notes |
|---|---|---|---|---|
| Base5446 | 163063 | 381 | metal 328, twig 4, none 49 | 38 prefabs |
| Base21709 | 339048 | 789 | metal 471, none 318 | industrial: 86 large boxes, 63 storage adaptors, 25 conveyors |
| Base26172 | 196193 | 458 | metal 249, hqm 54, none 155 | 3 auto turrets, 15 embrasures |
| Base26172+Spawns | 200150 | 458 | same | + 18 SpawnMarkers, Type -1 (all flags) |
| Base39164 | 280721 | 665 | stone 250, metal 257, twig 15, hqm 11, none 132 | at x~-1910, z~-1314 on source map |

## Launch path (partial)

- `+autobench` on the command line enables `BenchmarkTimer` (bootstrap phase timings; shared
  `Bootstrap.Start`, server decompile `Bootstrap.cs:230`).
- Class `Benchmarking` holds `runBenchmarkScenes`, `RunAsync`, `RunSingleSceneAsync`,
  `RunBenchmarkScene(scene)`, `RunBenchmarksInScene`, `RunDemoBasedBenchmark(demoName,
  benchmarkLabel)`, `Report`; `Facepunch.BenchmarkData`/`BenchmarkTimer`/`BenchmarkUrl`,
  `CompleteDemoBenchmark` suggest results upload. Literals `benchmark`, `benchmark/` (likely the
  output folder). The console command / CLI switch that starts a scene run was not found: client
  string literals are mostly obfuscated (ISIL shows encrypted strings), and the ISIL dump in
  `out/il2cpp/isil` has no `Benchmarking` file.
- `BenchmarkInfo` overlay prints title/subtitle, FPS, frame ms, alloc MB, GC, RAM, tasks,
  skins, invokes every 0.25 s.

## Tooling gaps (rsf-assets)

- No scene-hierarchy dump: `--prefab` walks catalog prefabs only. The throwaway scanner
  (scratchpad `benchscan`) walks root Transforms of a `BuildPlayer-*` section.
- `--behaviour` (`prefab_dump::compact`) cuts arrays at 6 items and prints PPtrs as `@file:path`
  without resolving them (TextAsset names, Transform world pose).
- No TextAsset (class 49) reader/extractor.
- No typed readers for Terrain (218), TerrainData (156), TerrainCollider (154); Camera (20),
  Light (108) fields come only through the generic type-tree reader.
- Script logic: IL2CPP; `out/il2cpp/isil` dump is partial and literals are obfuscated, so run
  order/timing logic of `Benchmarking`/`BaseRaidBenchmarkScene`/`BiomeBenchmarkScene` is unread.
