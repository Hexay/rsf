using System;
using System.IO;
using HarmonyLib;
using UnityEngine;

namespace Rsf.Truth
{
    /// <summary>
    /// Entry point; inert unless RSF_TRUTH=1. Postfixes ServerMgr.Update and dumps once
    /// Bootstrap.DedicatedServerStartup has finished (Rust.Application.isServerStarted set at the
    /// end of Bootstrap.StartServer, isLoading cleared after it). See docs/truth/TRUTH-EXTRACTOR.md.
    /// </summary>
    public sealed class TruthMod : IHarmonyModHooks
    {
        private const string HarmonyId = "dev.rsf.truth";
        private static Harmony _harmony;
        private static bool _done;

        public void OnLoaded(OnHarmonyModLoadedArgs args)
        {
            if (Environment.GetEnvironmentVariable("RSF_TRUTH") != "1" && !PhysicsOracle.Armed && !MortarOracle.Armed && !DropOracle.Armed && !SceneDump.Armed && !PxPruner.Armed && !MoveOrderOracle.Armed && !ColliderPoseOracle.Armed && !LiveSpawn.Armed && !ConvexOracle.Armed) return;
            try
            {
                _harmony = new Harmony(HarmonyId);
                _harmony.Patch(AccessTools.Method(typeof(ServerMgr), "Update"), postfix: new HarmonyMethod(typeof(TruthMod), nameof(UpdatePostfix)));
                if (Environment.GetEnvironmentVariable("RSF_TRUTH") == "1") MapSpawnDump.Arm(_harmony);
                if (LiveSpawn.Armed) LiveSpawn.Arm(_harmony);
                if (Environment.GetEnvironmentVariable("RSF_TRUTH") == "1" && (MonumentTriggerDump.Selected || MonumentZoneDump.Selected || ZiplineDump.Selected || MapPrefabDump.Selected || MapSceneDump.Selected)) MonumentTriggerDump.Arm(_harmony);
                if (Environment.GetEnvironmentVariable("RSF_TRUTH") == "1" && MapDoorDump.Selected) MapDoorDump.Arm(_harmony);
                Debug.Log("[rsf-truth] armed");
            }
            catch (Exception ex) { Debug.LogError("[rsf-truth] load failed: " + ex); }
        }

        public void OnUnloaded(OnHarmonyModUnloadedArgs args)
        {
            try { _harmony?.UnpatchAll(HarmonyId); }
            catch (Exception ex) { Debug.LogError("[rsf-truth] unload failed: " + ex); }
        }

        private static Out _watching;
        private static Func<Out, bool> _tick = WatchDump.Tick;
        private static DateTime _started;

        private static void UpdatePostfix()
        {
            if (_watching != null)
            {
                try
                {
                    if (!_tick(_watching)) return;
                }
                catch (Exception ex) { _watching.Errors["watch"] = ex.ToString(); }
                Finish(_watching);
                _watching = null;
                return;
            }
            if (_done || !Rust.Application.isServerStarted || Rust.Application.isLoading) return;
            if (DropOracle.Armed && !DropQuiet.Ready()) return;
            _done = true;
            if (Environment.GetEnvironmentVariable("RSF_TRUTH") == "1")
            {
                try { Dump(); }
                catch (Exception ex) { Debug.LogError("[rsf-truth] dump failed: " + ex); }
            }
            // before the oracles: they write the .done a script stops vanilla on
            if (PxPruner.Armed)
            {
                try { PxPruner.Run(); }
                catch (Exception ex) { Debug.LogError("[rsf-truth] pruner dump failed: " + ex); }
            }
            if (PhysicsOracle.Armed)
            {
                try { PhysicsOracle.Run(); }
                catch (Exception ex) { Debug.LogError("[rsf-truth] physics oracle failed: " + ex); }
            }
            if (MortarOracle.Armed)
            {
                try { MortarOracle.Run(); }
                catch (Exception ex) { Debug.LogError("[rsf-truth] mortar oracle failed: " + ex); }
            }
            if (SceneDump.Armed)
            {
                try { SceneDump.Run(); }
                catch (Exception ex) { Debug.LogError("[rsf-truth] scene dump failed: " + ex); }
            }
            if (DropOracle.Armed)
            {
                try { DropOracle.Run(); }
                catch (Exception ex) { Debug.LogError("[rsf-truth] drop oracle failed: " + ex); }
            }
            if (MoveOrderOracle.Armed)
            {
                try { MoveOrderOracle.Run(); }
                catch (Exception ex) { Debug.LogError("[rsf-truth] move order oracle failed: " + ex); }
            }
            if (LiveSpawn.Armed)
            {
                try { LiveSpawn.Run(); }
                catch (Exception ex) { Debug.LogError("[rsf-truth] live spawn oracle failed: " + ex); }
            }
            if (ColliderPoseOracle.Armed)
            {
                try { ColliderPoseOracle.Run(); }
                catch (Exception ex) { Debug.LogError("[rsf-truth] collider pose oracle failed: " + ex); }
            }
            if (ConvexOracle.Armed)
            {
                try { ConvexOracle.Run(); }
                catch (Exception ex) { Debug.LogError("[rsf-truth] convex oracle failed: " + ex); }
            }
        }

        private static void Dump()
        {
            _started = DateTime.UtcNow;
            // HarmonyLoader loads from a byte array, so Assembly.Location is empty; cwd is the server root.
            var o = new Out(Path.Combine(Directory.GetCurrentDirectory(), "HarmonyMods", "rsf-truth"));
            o.Run("items", ItemDump.Items);
            o.Run("blueprints", ItemDump.Blueprints);
            o.Run("building", BuildingDump.Building);
            o.Run("decay", BuildingDump.Decay);
            o.Run("conditional", BuildingDump.Conditional);
            o.Run("stringpool", PrefabDump.StringPoolTable);
            o.Run("prefabs", PrefabDump.Manifest);
            o.Run("entities", PrefabDump.Entities);
            o.Run("scriptables", ScriptableDump.Scriptables);
            o.Run("components", ComponentDump.Components);
            o.Run("convars", ConvarDump.Convars);
            o.Run("damagetypes", WorldDataDump.DamageTypes);
            o.Run("protection", WorldDataDump.Protection);
            o.Run("loot", WorldDataDump.Loot);
            o.Run("lootfill", WorldDataDump.LootFills);
            o.Run("itemloot", ItemLootDump.ItemLoot);
            o.Run("spawns", WorldDataDump.Spawns);
            o.Run("terrain", WorldDataDump.Terrain);
            o.Run("shore", ShoreDump.Shore);
            o.Run("safezones", SafeZoneDump.SafeZones);
            o.Run("missionpoints", MissionPointDump.MissionPoints);
            o.Run("missions", MissionDump.Missions);
            o.Run("conversations", ConversationDump.Conversations);
            o.Run("vehiclespawners", VehicleSpawnerDump.Spawners);
            o.Run("unitymath", MathOracle.Dump);
            o.Run("unitymath_icalls", MathIcalls.Dump);
            o.Run("radiation", RadiationDump.Radiation);
            o.Run("monumenttriggers", MonumentTriggerDump.Triggers);
            o.Run("monumentzones", MonumentZoneDump.Zones);
            o.Run("powergrid", PowergridDump.Powergrid);
            o.Run("powergridstages", PowergridDump.Stages);
            o.Run("powerlinespawns", PowergridDump.PowerlineSpawns);
            o.Run("wallpaper", WallpaperDump.Settings);
            o.Run("monuments", MonumentDump.Monuments);
            o.Run("monumenttags", WorldBoundsDump.MonumentTags);
            o.Run("validbounds", WorldBoundsDump.ValidBoundsDump);
            o.Run("spawnpoints", SpawnPointDump.SpawnPoints);
            o.Run("envvolumes", EnvVolumeDump.Scene);
            o.Run("envvolumeprefabs", EnvVolumeDump.Prefabs);
            o.Run("colorswap", ColorSwapDump.ColorSwap);
            o.Run("basefields", BaseFieldDump.BaseFields);
            o.Run("fieldposes", BaseFieldDump.FieldPoses);
            o.Run("clothingmovement", ClothingMovementDump.ClothingMovement);
            o.Run("buoyancy", BuoyancyDump.Prefabs);
            o.Run("instruments", InstrumentDump.Prefabs);
            o.Run("destroyoutside", DestroyOutsideDump.Prefabs);
            o.Run("prefabcomps", PrefabCompDump.PrefabComps);
            o.Run("prefabattributes", PrefabCompDump.PrefabAttributes);
            o.Run("spawngroups", SpawnGroupDump.SpawnGroups);
            o.Run("vending", VendingDump.Vending);
            o.Run("mapentities", MapEntityDump.MapEntities);
            o.Run("mapspawn", MapSpawnDump.MapSpawn);
            o.Run("spawnchecks", SpawnCheckDump.SpawnChecks);
            o.Run("plants", PlantDump.Plants);
            o.Run("tod", TodDump.Tod);
            o.Run("weather", WeatherDump.Weather);
            o.Run("ocean", OceanDump.Ocean);
            o.Run("skinnables", SkinnableDump.Skinnables);
            o.Run("racks", RacksDump.Racks);
            o.Run("events", EventDump.Events);
            o.Run("heli", HeliDump.Heli);
            o.Run("deepsea", DeepSeaDump.DeepSea);
            o.Run("deepseaheights", DeepSeaHeightsDump.DeepSeaHeights);
            o.Run("cargo", CargoDump.Cargo);
            o.Run("cranes", CraneDump.Cranes);
            o.Run("ch47", Ch47Dump.Ch47);
            o.Run("vehiclemodules", VehicleModuleDump.Modules);
            o.Run("carbodies", CarBodyDump.Bodies);
            o.Run("vehiclebodies", VehicleBodyDump.Bodies);
            o.Run("convexhulls", ConvexHullDump.Hulls);
            o.Run("horse", HorseDump.Horse);
            o.Run("vines", VineDump.Vines);
            o.Run("layers", LayerDump.Layers);
            o.Run("visgrid", VisGridDump.VisGrid);
            o.Run("legs", LegsDump.Legs);
            o.Run("trains", TrainDump.Trains);
            o.Run("traincars", TrainCarDump.TrainCars);
            o.Run("worldsplines", PrefabSplineDump.Splines);
            o.Run("mapprefabs", MapPrefabDump.Prefabs);
            o.Run("mapscene", MapSceneDump.Scene);
            o.Run("mapdoors", MapDoorDump.Doors);
            o.Run("ziplineprefabs", ZiplineDump.Prefabs);
            o.Run("ziplines", ZiplineDump.Scene);
            o.Run("bradley", BradleyDump.Bradley);
            o.Run("npcs", NpcDump.Npcs);
            o.Run("gen2", Gen2Dump.Gen2);
            o.Run("livestockspecials", LivestockDump.Specials);
            o.Run("livestockspecies", LivestockDump.Species);
            o.Run("bones", BoneDump.Bones);
            o.Run("doornav", DoorNavDump.DoorNav);
            o.Run("doorposes", DoorPoseDump.DoorPoses);
            o.Run("craneposes", CranePoseDump.CranePoses);
            o.Run("targetposes", TargetPoseDump.TargetPoses);
            o.Run("doorsweeps", DoorSweepDump.DoorSweeps);
            o.Run("doorsettle", DoorSettleDump.Start);
            o.Run("doorpush", DoorPushDump.Start);
            o.Run("liftclips", LiftDump.Start);
            o.Run("modvol", ModVolDump.ModVol);
            o.Run("indnav", IndNavDump.IndNav);
            // Last: it spawns and kills every entity prefab.
            o.Run("children", ChildrenDump.Children);
            o.Run("translations", TranslateDump.Translations);
            o.Run("oracle", OracleRunner.Run);
            o.Run("dump", SpecDump.Run);
            // these read over frames: the watch (or, under Only, the manifest) waits for them
            if (DoorSettleDump.Pending || DoorPushDump.Pending || LiftDump.Pending || SpecDump.Pending)
            {
                _tick = FrameDumpsThenWatch;
                _watching = o;
                return;
            }
            StartWatch(o);
        }

        private static bool FrameDumpsThenWatch(Out o)
        {
            var settled = !DoorSettleDump.Pending || DoorSettleDump.Tick(o);
            var pushed = !DoorPushDump.Pending || DoorPushDump.Tick(o);
            var lifted = !LiftDump.Pending || LiftDump.Tick(o);
            var specs = !SpecDump.Pending || SpecDump.Tick(o);
            if (!settled || !pushed || !lifted || !specs) return false;
            if (Out.Only != null) return true;
            // StartWatch either sets _watching (the watch ticks next) or finishes itself
            _tick = WatchDump.Tick;
            _watching = null;
            StartWatch(o);
            return false;
        }

        private static void StartWatch(Out o)
        {
            if (Out.Only != null)
            {
                Finish(o);
                return;
            }
            // The manifest (the runner's done signal) waits for the watch's frames.
            try
            {
                WatchDump.Start();
                _watching = o;
            }
            catch (Exception ex)
            {
                o.Errors["watch"] = ex.ToString();
                Finish(o);
            }
        }

        private static void Finish(Out o)
        {
            ManifestDump.Write(o, _started);
            Debug.Log($"[rsf-truth] dumped {o.Counts.Count} files, {o.Errors.Count} errors in {(DateTime.UtcNow - _started).TotalSeconds:0.0}s");
        }
    }
}
