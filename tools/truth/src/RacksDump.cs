using System.Linq;

namespace Rsf.Truth
{
    /// <summary>
    /// racks.json: `mount` = item shortname → its world model's WorldModelRackMountConfig
    /// (`XSize`/`YSize`/`ZSize`, `ExcludedRackTypes`, `CanReloadOnWeaponRack`, the `CustomPositions`'
    /// rack types; the weapon rack grid, docs/server/DEPLOYABLES.md § Racks); `wearable` = shortname →
    /// its ItemModWearable's `targetWearable` occupation masks (`over`, `under`; Mannequin.CanAcceptItem)
    /// and `blockFromMannequin`; `backpackMod` = item ids with an ItemModBackpack.
    /// </summary>
    internal static class RacksDump
    {
        public static void Racks(Out o)
        {
            var mount = Out.Obj();
            var wear = Out.Obj();
            var backpacks = new System.Collections.Generic.List<int>();
            foreach (var def in ItemManager.itemList.OrderBy(d => d.itemid))
            {
                var c = WorldModelRackMountConfig.GetForItemDef(def);
                if (c != null)
                {
                    var rec = Out.Obj();
                    rec["itemid"] = def.itemid;
                    rec["XSize"] = c.XSize;
                    rec["YSize"] = c.YSize;
                    rec["ZSize"] = c.ZSize;
                    rec["ExcludedRackTypes"] = c.ExcludedRackTypes.Select(t => (int)t).ToList();
                    rec["CanReloadOnWeaponRack"] = c.CanReloadOnWeaponRack;
                    rec["CustomPositions"] = (c.CustomPositions ?? new System.Collections.Generic.List<WorldModelRackMountConfig.CustomPosition>())
                        .Select(p => (int)p.RackType).ToList();
                    mount[def.shortname] = rec;
                }
                var w = def.GetComponent<ItemModWearable>();
                if (w != null && w.targetWearable != null)
                {
                    var rec = Out.Obj();
                    rec["itemid"] = def.itemid;
                    rec["over"] = (int)w.targetWearable.occupationOver;
                    rec["under"] = (int)w.targetWearable.occupationUnder;
                    rec["blockFromMannequin"] = w.blockFromMannequin;
                    wear[def.shortname] = rec;
                }
                if (def.GetComponent<ItemModBackpack>() != null) backpacks.Add(def.itemid);
            }
            var root = Out.Obj();
            root["mount"] = mount;
            root["wearable"] = wear;
            root["backpackMod"] = backpacks;
            o.Write("racks.json", root, mount.Count);
        }
    }
}
