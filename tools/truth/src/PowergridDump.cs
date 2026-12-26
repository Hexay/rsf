using System.Collections.Generic;

namespace Rsf.Truth
{
    /// <summary>
    /// powergrid.json: every live <c>ElectricGenerator</c> of the loaded world with its world
    /// position and the powergrid fields a monument instance overrides on its prefab
    /// (<c>requiredPowergridStage</c>, <c>ifPowergridDisabled</c>, <c>electricAmount</c>). Run it on
    /// a world that has the monuments (SEED/SIZE); the server keys generators by position.
    /// </summary>
    internal static class PowergridDump
    {
        public static void Powergrid(Out o)
        {
            var list = new List<object>();
            foreach (var n in BaseNetworkable.serverEntities)
            {
                if (!(n is ElectricGenerator g) || g.transform == null) continue;
                var p = g.transform.position;
                var d = Out.Obj();
                d["path"] = g.PrefabName;
                d["x"] = p.x;
                d["y"] = p.y;
                d["z"] = p.z;
                d["requiredPowergridStage"] = g.requiredPowergridStage;
                d["ifPowergridDisabled"] = (int)g.ifPowergridDisabled;
                d["electricAmount"] = g.electricAmount;
                list.Add(d);
            }
            list.Sort((a, b) => Key(a).CompareTo(Key(b)));
            var tree = Out.Obj();
            tree["generators"] = list;
            o.Write("powergrid.json", tree, list.Count);
        }

        /// <summary>
        /// powergridstages.json: <c>PowergridStageConfig.instance.stages[*].requiredFuses</c> (stage
        /// i + 1 needs that many fuses) and every field of <c>RecyclerConfig</c>'s per-type
        /// <c>RecyclerTypeConfig</c>; world-independent.
        /// </summary>
        public static void Stages(Out o)
        {
            var cfg = PowergridStageConfig.instance;
            var stages = (PowergridStageConfig.StageData[])HarmonyLib.AccessTools.Field(typeof(PowergridStageConfig), "stages").GetValue(cfg);
            var list = new List<object>();
            foreach (var s in stages) list.Add(s.requiredFuses);
            var recyclers = new List<object>();
            foreach (var r in RecyclerConfig.instance.recyclerTypeConfigs)
            {
                var d = Out.Obj();
                d["recyclerType"] = (int)r.recyclerType;
                d["requiredPowergridStageToUse"] = r.requiredPowergridStageToUse;
                d["efficiency"] = r.efficiency;
                d["duration"] = r.duration;
                d["efficiencyBuffPowergridStage"] = r.efficiencyBuffPowergridStage;
                d["powergridEfficiency"] = r.powergridEfficiency;
                d["durationBuffPowergridStage"] = r.durationBuffPowergridStage;
                d["powergridDuration"] = r.powergridDuration;
                recyclers.Add(d);
            }
            var tree = Out.Obj();
            tree["requiredFuses"] = list;
            tree["recyclers"] = recyclers;
            o.Write("powergridstages.json", tree, list.Count);
        }

        /// <summary>
        /// powerlinespawns.json: <c>PowergridManager.powerlineAccessPointSpawns</c> in list (Awake)
        /// order with their world pose, which a fresh world's manager spawns
        /// <c>powergrid_powerline_io.static</c> at; world-specific (seed, size recorded).
        /// </summary>
        public static void PowerlineSpawns(Out o)
        {
            var spawns = (System.Collections.IEnumerable)HarmonyLib.AccessTools.Field(typeof(PowergridManager), "powerlineAccessPointSpawns").GetValue(null);
            var list = new List<object>();
            foreach (PowerlinePowergridAccessPointSpawn s in spawns)
            {
                s.transform.GetPositionAndRotation(out var p, out var r);
                var d = Out.Obj();
                d["position"] = new List<object> { p.x, p.y, p.z };
                d["rotation"] = new List<object> { r.x, r.y, r.z, r.w };
                list.Add(d);
            }
            var tree = Out.Obj();
            tree["seed"] = (long)World.Seed;
            tree["size"] = (long)World.Size;
            tree["spawns"] = list;
            o.Write($"powerlinespawns.{World.Size}.{World.Seed}.json", tree, list.Count);
        }

        private static (float, float, float) Key(object o)
        {
            var d = (SortedDictionary<string, object>)o;
            return ((float)d["x"], (float)d["y"], (float)d["z"]);
        }
    }
}
