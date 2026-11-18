using System.Collections.Generic;
using System.Linq;

namespace Rsf.Truth
{
    /// <summary>
    /// deepsea.json: the deep sea manager prefab's content refs, in array order (the opening shuffles
    /// them by one Random.value each: docs/server/EVENTS.md § Deep sea) — `floatingCityRefs`,
    /// `islandRefs`, `ghostShipRefs` as resource paths, and `PortalPrefab`.
    /// </summary>
    internal static class DeepSeaDump
    {
        private const string Path = "assets/bundled/prefabs/system/deep_sea_manager.prefab";

        private static List<object> Paths(GameObjectRef[] refs) =>
            (refs ?? new GameObjectRef[0]).Select(r => (object)r.resourcePath).ToList();

        public static void DeepSea(Out o)
        {
            var m = Game.Prefab(Path)?.GetComponent<DeepSeaManager>();
            var root = Out.Obj();
            if (m != null)
            {
                root["floatingCityRefs"] = Paths(m.floatingCityRefs);
                root["islandRefs"] = Paths(m.islandRefs);
                root["ghostShipRefs"] = Paths(m.ghostShipRefs);
                root["PortalPrefab"] = m.PortalPrefab?.resourcePath;
            }
            o.Write("deepsea.json", root, m == null ? 0 : 1);
        }
    }
}
