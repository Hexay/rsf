using Rust.Ai.Gen2;

namespace Rsf.Truth
{
    /// <summary>
    /// livestockspecials.json: <c>LivestockSpecialTable.Instance</c>'s serialized fields
    /// (<c>Entries</c>, <c>Crosses</c>; species as asset refs). <c>{"present": false}</c> when the
    /// asset doesn't load, as <c>TryGrantSpecial</c> then never draws.
    /// </summary>
    internal static class LivestockDump
    {
        public static void Specials(Out o)
        {
            var root = Out.Obj();
            var t = LivestockSpecialTable.Instance;
            root["present"] = t != null;
            if (t != null) root["table"] = new Ser(maxDepth: 5, maxList: 256).Fields(t);
            o.Write("livestockspecials.json", root, t?.Entries?.Length ?? 0);
        }

        /// <summary>
        /// livestockspecies.json: the serialized fields of every <c>LivestockSpecies</c> a LivestockAnimal
        /// prefab's <c>Species</c> names (<c>AdultFemale</c>/<c>AdultMale</c>/<c>ChildFemale</c>/<c>ChildMale</c>
        /// as prefab paths), keyed by its asset ref as entities.json writes that field
        /// (<c>LivestockSpecies:&lt;name&gt;</c>).
        /// </summary>
        public static void Species(Out o)
        {
            var root = Out.Obj();
            foreach (var path in GameManifest.Current.entities)
            {
                var go = GameManager.server.FindPrefab(path);
                var s = go != null ? go.GetComponent<LivestockAnimal>()?.Species : null;
                var key = s != null ? "LivestockSpecies:" + s.name : null;
                if (key != null && !root.ContainsKey(key)) root[key] = new Ser(maxDepth: 3, maxList: 16).Fields(s);
            }
            o.Write("livestockspecies.json", root, root.Count);
        }
    }
}
