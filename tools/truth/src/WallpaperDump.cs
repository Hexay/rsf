using System.Collections.Generic;

namespace Rsf.Truth
{
    /// <summary>
    /// wallpaper.json: <c>WallpaperPlanner.Settings</c> — the placement price and, in the order
    /// <c>GetMatchingSetting</c> searches them, each category's (block, construction, sides), with the
    /// construction's <c>deployOffset</c> and place effect; world-independent.
    /// </summary>
    internal static class WallpaperDump
    {
        public static void Settings(Out o)
        {
            var s = WallpaperPlanner.Settings;
            var list = new List<object>();
            Add(list, "Wall", s.Wallpapers);
            Add(list, "Ceiling", s.Ceilings);
            Add(list, "Floor", s.Floorings);
            var tree = Out.Obj();
            tree["priceItemId"] = s.PlacementPrice.itemid;
            tree["priceAmount"] = s.PlacementPrice.amount;
            tree["settings"] = list;
            o.Write("wallpaper.json", tree, list.Count);
        }

        private static void Add(List<object> list, string category, WallpaperSettings.WallpaperSetting[] settings)
        {
            foreach (var w in settings)
            {
                var d = Out.Obj();
                d["category"] = category;
                d["block"] = w.BuildingBlock == null ? null : w.BuildingBlock.PrefabName;
                d["blockPrefabId"] = w.BuildingBlock == null ? 0u : w.BuildingBlock.prefabID;
                d["side"] = (int)w.side;
                d["construction"] = w.WallpaperPrefab.resourcePath;
                d["constructionId"] = w.WallpaperPrefab.resourceID;
                var c = PrefabAttribute.server.Find<Construction>(w.WallpaperPrefab.resourceID);
                if (c != null)
                {
                    var p = c.deployOffset == null ? UnityEngine.Vector3.zero : c.deployOffset.localPosition;
                    d["deployOffset"] = new List<object> { p.x, p.y, p.z };
                    d["placeEffect"] = c.deployable == null ? null : c.deployable.placeEffect.resourcePath;
                }
                list.Add(d);
            }
        }
    }
}
