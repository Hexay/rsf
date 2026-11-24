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
    }
}
