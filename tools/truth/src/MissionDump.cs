using System.Collections.Generic;
using System.Linq;
using UnityEngine;

namespace Rsf.Truth
{
    /// <summary>
    /// missions.json: every `BaseMission` of `MissionManifest.missionList` (id, shortname, the
    /// validity inputs of `Server_UpdateMissionValidState`: game-mode tags, position generators,
    /// objectives with their types), each mission-provider prefab's `GetAllMissions()` in order, and
    /// the server's mission convar and active game mode.
    /// </summary>
    internal static class MissionDump
    {
        public static void Missions(Out o)
        {
            var ser = new Ser(maxDepth: 4);
            var missions = new List<object>();
            foreach (var r in MissionManifest.Get().missionList ?? new ScriptableObjectRef[0])
            {
                if (!(r.Get() is BaseMission m)) continue;
                var d = ser.Fields(m);
                d["$type"] = m.GetType().Name;
                d["$name"] = m.name;
                d["$id"] = m.id;
                d["$objectives"] = (m.objectives ?? new BaseMission.MissionObjectiveEntry[0])
                    .Select(e => e?.Get() is MissionObjective obj ? (object)ser.Expand(obj) : null).ToList();
                missions.Add(d);
            }
            var tree = Out.Obj();
            tree["missions"] = missions.OrderBy(m => (uint)((SortedDictionary<string, object>)m)["$id"]).ToList();
            tree["providers"] = Providers();
            tree["missionsenabled"] = BaseMission.missionsenabled;
            var mode = BaseGameMode.GetActiveGameMode(serverside: true);
            tree["gameMode"] = mode == null ? null : (object)new SortedDictionary<string, object>
            {
                ["$type"] = mode.GetType().Name,
                ["shortname"] = mode.shortname,
                ["tags"] = mode.gameModeTags?.ToList(),
                ["blockedMissions"] = mode.blockedMissions?.Where(m => m != null).Select(m => (object)m.id).ToList(),
            };
            o.Write("missions.json", tree, missions.Count);
        }

        /// <summary>Each manifest entity whose prefab is an `IMissionProvider`: its missions' ids, in `GetAllMissions()` order (conversations' assignments, then fallbacks).</summary>
        private static List<object> Providers()
        {
            var list = new List<object>();
            foreach (var path in GameManifest.Current.entities.OrderBy(p => p, System.StringComparer.Ordinal))
            {
                var go = GameManager.server.FindPrefab(path);
                var p = go != null ? go.GetComponent<IMissionProvider>() : null;
                if (p == null) continue;
                var ids = Game.Try(() => p.GetAllMissions().Select(m => (object)m.id).ToList());
                list.Add(new SortedDictionary<string, object>
                {
                    ["prefab"] = path.ToLowerInvariant(),
                    ["type"] = p.GetType().Name,
                    ["missions"] = ids,
                });
            }
            return list;
        }
    }
}
