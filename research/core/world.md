# Core handover: World

Index and conventions: research/core-handover.md.

Branch `fix-port-world` (worktree /srv/agents/work/rf-port-world). Types: Climate, ConVar.Weather, World,
HeldEntity, BuildingBlock, BaseProjectile, DeepSeaManager, TerrainMeta/WaterSystem leftovers, Buoyancy,
Trigger*, BaseSculpture, ProceduralDynamicDungeon, MarchingCubesGenerator. Not FIMSpace, Analytics, events.

Start here
- Work list: `out/port-world/unported.tsv` (census-called, untagged on master + fix-port-*, my types);
  `bash out/port-world/queue-all.sh` = rsre queue per name → queue-all.txt / queue-rows.tsv (~40 min).
- Scripts: out/port-world/{check.sh, test.sh <filter>, trailers.sh} (trailers = one Vector-Skip per new tag).
- Tests: tests/server/unit/world_{,misc_}ports.rs (`test.sh world_`); rsf-farm/rsf-vehicle unit tests.

Files (all unwired)
- rsf-farm: weather_preset.rs (WeatherPreset scalars, Reset/Set, BiomeFogMults), climate_state.rs (`Climate`
  singleton: Awake, presets lookup, property getters/setters).
- rsf-server world/: weather_convars{,_fog}.rs (60 ConVar.Weather getters over `Option<&Climate>`),
  world_port.rs (`WorldStatics`: World names/props, MurmurHash), terrain_meta_maps.rs, water_system_port.rs.
- entity/held_port.rs (HeldEntity), building/block_port.rs (`BlockState`), guns/projectile_port.rs,
  deep_sea_sync.rs (DeepSeaManager weaver sync vars, getters, Save), deep_sea_misc_port.rs (portal bounds).
- entity/trigger_{subclass,overrides,base_misc}_port.rs: Trigger* InterestedInObject filters, TriggerParent
  active list, HurtNotChild/Notify/Comfort/Achievement overrides, TriggerBase registry + exclude mask.
- deployable/sculpture_port.rs, spawn_group/dungeon_port.rs, vehicle/engine/world_spline_port.rs,
  world/world_misc_port.rs (WorldConfig, WorldPositionGenerator, WorldItem).
- rsf-vehicle buoyancy.rs (`BuoyancyEnv: MarineEnv`: sleep/wake state machine, submerged drag swap).

Decisions
- ConVar.Weather: `ConsoleVars`/`ReplicatedVars` are string tables, not per-var getters, so the getters are
  new fns over the rsf-farm `Climate`; live replicated values unchanged.
- rsf-io `climate::Fields` (6 fields) and rsf-farm `WeatherPreset` (all scalars) duplicate; exact pass: merge.

Inline elsewhere (exact pass: tag/merge, not re-port)
- Climate.StartRainGraceCheck = metabolism/rain_grace.rs `restore` (next_check = now + 10, private fields).
- BuildingBlock.ShouldUseCastNoClipChecks = entity/cast_noclip.rs; ServerInit = building/spawn.
- BaseProjectile.SetLightsOn = npc/weapon.rs set_lights_on (my tag wraps it).

Not ported (why)
- BaseProjectile GetAttackEffect/IsSilenced/GetAIAimcone/recoilProperties/Mods*: mod `isSilencer`,
  `aiAimCone`, recoil assets not in truth. DelayedModsChanged needs ProjectileWeaponMod.Mult.
- DeepSeaManager colliders/sea floor (engine), GetWipeWeatherLerp's curve (TODO, closure), ResetTimeToNextOpening
  IsInsidePortal (static bounds not modelled). TriggerDeepSeaPortal.OnEntityEnter (teleport flow: events).
- TriggerParent jobs (Gather/Commit/RunAreSwimmingChecks/DisposeInternalState), TriggerSafeZone OBB checks,
  TriggerPlayerMovePos.FixedUpdate, Buoyancy DoCycle/jobs; MarchingCubesGenerator (mesh jobs, no server state).
- ProceduralDynamicDungeon CellInstantiate/RetireCell/CreateAIZ/UpdateNavMesh: engine/nav.
- WaterSystem GetHeightArray*: needs OceanSimulation + shore maps. TerrainMeta engine components.

TODO(exact): `git grep -c "TODO(exact)"` over the files above.
