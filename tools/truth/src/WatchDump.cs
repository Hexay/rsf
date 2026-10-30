using System.Collections.Generic;
using UnityEngine;

namespace Rsf.Truth
{
    /// <summary>
    /// watch.json: spawns a few prefabs the way `entity.spawn` does, on open terrain 20 m apart,
    /// leaves them alive for <see cref="Seconds"/> and records when each one destroyed itself
    /// (ground missing, stability, timeouts), with the ground-missing log on. Runs over frames:
    /// <see cref="Tick"/> from ServerMgr.Update until done.
    /// </summary>
    internal static class WatchDump
    {
        public const float Seconds = 10f;
        private static readonly string[] Prefabs =
        {
            "assets/prefabs/deployable/tool cupboard/cupboard.tool.deployed.prefab",
            "assets/prefabs/deployable/tool cupboard/retro/cupboard.tool.retro.deployed.prefab",
            "assets/prefabs/deployable/woodenbox/woodbox_deployed.prefab",
            "assets/prefabs/deployable/vendingmachine/vendingmachine.deployed.prefab",
            "assets/prefabs/deployable/repair bench/repairbench_deployed.prefab",
        };

        private static readonly List<(string path, BaseEntity e, Vector3 at)> Live = new List<(string, BaseEntity, Vector3)>();
        private static readonly List<object> Results = new List<object>();
        private static float _start = -1f;

        public static void Start()
        {
            ConVar.Stability.log_ground_missing_death = true;
            ConVar.Physics.groundwatchdebug = true;
            for (var i = 0; i < Prefabs.Length; i++)
            {
                var x = 100f + 20f * i;
                var at = new Vector3(x, TerrainMeta.HeightMap.GetHeight(new Vector3(x, 0f, 100f)), 100f);
                var e = GameManager.server.CreateEntity(Prefabs[i], at, Quaternion.identity);
                if (e == null) continue;
                e.Spawn();
                e.UpdateNetworkGroup();
                Live.Add((Prefabs[i], e, at));
            }
            _start = Time.realtimeSinceStartup;
        }

        /// <summary>True once the watch has finished and watch.json is written.</summary>
        public static bool Tick(Out o)
        {
            var t = Time.realtimeSinceStartup - _start;
            for (var i = Live.Count - 1; i >= 0; i--)
            {
                if (Live[i].e != null && !Live[i].e.IsDestroyed && t < Seconds) continue;
                var r = Out.Obj();
                r["path"] = Live[i].path;
                r["at"] = new[] { Live[i].at.x, Live[i].at.y, Live[i].at.z };
                r["destroyedAfter"] = t < Seconds ? (object)t : null;
                Results.Add(r);
                if (Live[i].e != null && !Live[i].e.IsDestroyed) Live[i].e.Kill();
                Live.RemoveAt(i);
            }
            if (Live.Count > 0) return false;
            o.Write("watch.json", Results, Results.Count);
            return true;
        }
    }
}
