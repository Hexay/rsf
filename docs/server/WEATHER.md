# Weather (Climate's WeatherState)

`crates/rsf-io/src/climate.rs` (engine-free), server side `metabolism/weather.rs` +
`metabolism/rain_grace.rs`. Citations: build 26139947 `Climate.cs`, `WeatherPreset.cs`,
`EnvSync.cs`, `ConVar/Weather.cs`.

## Model

- `Climate.Update`: slot = `Cycle.Ticks / 18 h + World.Seed`; previous/target/next seeds =
  `GetSeedFromLong(slot + 0/1/2)` (three Wanghash); each picks a preset (`GetWeatherPreset`:
  chance roll over the `weather.*_chance` convars, Clear while `weather.rain_grace_active`, then
  `GetRandom` among that type); `WeatherState` = SmoothStep fade previous → target over the slot's
  first 6 h, then `Override` by the `weather.*` override convars (≥ 0). Mono's double
  intermediates are kept (chance sums, SmoothStep).
- Getters: `GetFog` (Fogginess), `GetRain` (× `Lerp(1, 0.5, arid)` × (1 − arctic)), `GetSnow`
  (rain × arctic), `GetWind`, `GetClouds`, `GetThunder`. Readers: WaterCatcher (`Env::climate`),
  PlayerMetabolism wetness, planters. DeepSea portals/weather are not modelled.
- State is computed at read time from the live TOD clock (vectors confirm vanilla's Update sees
  the same frame's ticks).
- Presets: truth `weather.json` (tools/truth `WeatherDump.cs`: `Climate.WeatherPresets` in list
  order, the read fields as hex bits, the prefab's chances). Without it (or without a restored
  EnvSync clock) only the overrides apply, as before.
- Rain grace: EnvSync.Load → `RestoreRainGracePeriod` from `rainGraceStartTicks` while inside
  `weather.rain_grace_period` game hours (sets the convar), then `CheckRainGracePeriod` every
  10 s sim time clears it. The convar's default is truth convars.json's (`True`); vanilla saves it
  in cfg. The small map's save is 0.44 h into its grace period, so det runs are Clear (fog 0.35).
- `env.time` sets `Cycle.Hour` (date kept): `TodClock::set_hour`.

## Checks

- Vectors: `data/vector-probes/io-climate.toml` + `data/scenarios/io-climate.txt` (catchers
  called through grace on/off, every chance forced, several hours, overrides);
  `SYSTEM=io-climate FRAMES=1400 CAP=60 PER_SHAPE=60 VEC_OUT=data/vectors/io-climate
  tools/vectors-run.sh`; `cargo test -p rsf-io --test vectors` (`vector::climate::ClimatePort`
  re-runs Update from the recorded ticks, seed, convars and overrides; skips without
  weather.json, `RSF_WEATHER=<file>` points at a staged one). 2026-11-13: GetFog/GetRain/GetSnow
  51/51 and CollectWater 17/17 bit-exact (seeds, picks, blend, state, return).
- World check (2026-11-13, lockstep, `rsf.end` at 1400, ours with `+rsf.truth` holding
  weather.json): both catchers' water (9336, 4640) equal vanilla's det-end.sav
  (`out/vectors/io-climate-1`).
