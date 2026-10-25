# Client benchmark (`rsf-game --bench`)

Facepunch ships client benchmark scenes in `Bundles/maps/maps.bundle` (`BuildPlayer-*Benchmark`;
inventory: `research/14-client-benchmark-scenes.md`). `--bench <scene>` reads one from the player's
install and runs it with no server, writing one JSON report per run. No vanilla numbers yet: reports
compare our runs against each other.

Scenes: `monument` (others to come: BaseRaid, Biome, PlayerModel, Clothing, Firework).

## Run

```
task bench:monument -- [--bench-secs 2] [--bench-only harbor] [--bench-points 10m,250m]
task bench:compare -- out/bench/<build>/a.json out/bench/<build>/b.json
task bench:tracy -- [same flags]        # Tracy capture + top-zones table
```

Report default: `out/bench/<client build>/<scene>-<unix secs>.json` (`--bench-out` overrides). Schema
and comparison: `tools/bench` (`report.rs`, `compare.rs`).

## Monument scene

- Terrain: the scene's `TerrainMeta` textures + Unity TerrainData (CraggyIsland, 1024 m), decoded to
  `.map` layers by `rsf_assets::terrain_meta` (heights re-based to the map's −500..500 m range) and
  wrapped by `Map::from_layers`, so the normal world path renders it.
- Camera points, seconds per point (10) and the TOD clock come from `MonumentBenchmarkScene` and
  `TOD_Sky` in the scene. Weather pinned clear, `Time<Virtual>` paused.
- Items: every `assets/bundled/prefabs/autospawn/monument/*.prefab` (vanilla's GameManifest filter
  is IL2CPP, unread). Each is spawned at the origin; `load_secs` = spawn to loading idle (prefabs,
  texture streaming settled, pipelines compiled; 180 s timeout → `failed`).
- Per point: settle (idle, ≤30 s), drop 30 frames, measure `--bench-secs`. Frame stats p50/p95/
  p99/max/low1 (mean of the slowest 1 %), GPU span medians (`--gpu-timings`), scene counts.

## Reading results

- Wall frame times swing ±30 % with other sessions' load on this machine; trust GPU spans and
  counts for regressions, and A/B interleaved runs for wall time.
- Benchmark with the normal build. `--features tracy` (bevy `trace_tracy`) instruments every system
  and pass and costs a little; use it to find *where*, not *how much*.

## Profiling

- Tracy: viewer/tools must match `tracy-client-sys` (0.30.1 → Tracy 0.14.1). `tracy-capture -o
  x.tracy` before the run, `tracy-csvexport x.tracy` after; zone names contain commas (parse the
  last 9 CSV columns from the right). Open `.tracy` files in `tracy-profiler`.
- samply needs xperf (Windows Performance Toolkit) on Windows.
