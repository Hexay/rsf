using System.Collections.Generic;
using System.Linq;
using UnityEngine;

namespace Rsf.Truth
{
    /// <summary>spawngroups.json's <c>dungeons</c>: every ProceduralDynamicDungeon of the loaded world,
    /// its generation input, prefab data a fresh world's generation needs, and its cells' groups.</summary>
    internal static class DungeonDump
    {
        internal static List<object> Dungeons(Ser ser)
        {
            var list = new List<object>();
            foreach (var d in Object.FindObjectsByType<ProceduralDynamicDungeon>(FindObjectsInactive.Include, FindObjectsSortMode.None))
            {
                var rec = new SortedDictionary<string, object>();
                rec["$position"] = ser.Value(d.transform.position);
                rec["entrance"] = d.entranceHack != null ? ser.Value(d.entranceHack.transform.position) : null;
                // GenerateGrid's input: baseseed (seed has advanced past it), the grid
                rec["baseseed"] = d.baseseed;
                rec["gridResolution"] = d.gridResolution;
                rec["gridSpacing"] = d.gridSpacing;
                // a fresh world's dungeon: GenerateGrid's prefab pick order, the exit portal, the prefab's own nested entities
                rec["prefab"] = d.PrefabName;
                rec["cellPrefabs"] = d.cellPrefabReferences.Select(r => r?.resourcePath).ToList();
                rec["exitPortalPrefab"] = d.exitPortalPrefab?.resourcePath;
                var pgo = Game.Prefab(d.PrefabName);
                rec["nested"] = pgo == null ? null : pgo.GetComponentsInChildren<BaseEntity>().Where(x => x.gameObject != pgo).Select(x => (object)x.PrefabName).ToList();
                var cells = new List<object>();
                foreach (var c in d.spawnedCells)
                {
                    var cell = new SortedDictionary<string, object>();
                    cell["$position"] = ser.Value(c.transform.position);
                    cell["prefab"] = c.name;
                    var gs = new List<object>();
                    foreach (var g in c.spawnGroups) gs.Add(ser.Value(g.transform.position));
                    cell["groups"] = gs;
                    cells.Add(cell);
                }
                rec["cells"] = cells;
                list.Add(rec);
            }
            return list;
        }
    }
}
