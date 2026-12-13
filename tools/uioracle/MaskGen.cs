using System.Text.Json.Nodes;

namespace UiOracle;

/// <summary>
/// Masks nested up to five deep: holders with an Image and a Mask (either may be off, missing, or in the other
/// order), Images below them, the odd nested Canvas. Steps flip objects and components, reparent nodes and
/// write showMaskGraphic / maskable; every pass is a frame.
/// </summary>
internal static class MaskGen
{
    static JsonObject Image(Rng r)
    {
        var image = new JsonObject { ["t"] = "Image" };
        if (r.Chance(0.12)) image["f"] = new JsonObject { ["m_Maskable"] = false };
        if (r.Chance(0.1)) image["enabled"] = false;
        return image;
    }

    static JsonObject Mask(Rng r)
    {
        var mask = new JsonObject { ["t"] = "Mask" };
        if (r.Chance(0.4)) mask["f"] = new JsonObject { ["m_ShowMaskGraphic"] = false };
        if (r.Chance(0.15)) mask["enabled"] = false;
        return mask;
    }

    static bool Below(List<int> parents, int node, int ancestor)
    {
        for (; node >= 0; node = parents[node])
            if (node == ancestor) return true;
        return false;
    }

    public static JsonObject Scenario(Rng r, string src)
    {
        var nodes = new JsonArray();
        var (holders, parents) = (new List<int>(), new List<int>());
        var parts = new List<(int Node, int Index, string T)>();
        void Add(int parent, List<JsonObject> components)
        {
            for (int i = 0; i < components.Count; i++) parts.Add((nodes.Count, i, components[i]["t"]!.GetValue<string>()));
            var node = new JsonObject { ["p"] = parent, ["rt"] = new JsonObject { ["sizeDelta"] = ClipGen.V(100f, 100f) }, ["c"] = new JsonArray([.. components]) };
            if (parent >= 0 && r.Chance(0.08)) node["active"] = false;
            nodes.Add(node);
            parents.Add(parent);
        }
        var root = new List<JsonObject>();
        if (r.Chance(0.9)) root.Add(new JsonObject { ["t"] = "Canvas" });
        Add(-1, root);
        holders.Add(0);
        for (int n = r.Int(1, 4); n > 0; n--)
        {
            var components = new List<JsonObject>();
            if (r.Chance(0.08)) components.Add(new JsonObject { ["t"] = "Canvas" });
            if (r.Chance(0.85)) components.Add(Image(r));
            if (r.Chance(0.7)) components.Insert(r.Chance(0.3) ? 0 : components.Count, Mask(r));
            int parent = r.Pick(holders.ToArray());
            holders.Add(nodes.Count);
            Add(parent, components);
        }
        for (int n = r.Int(2, 5); n > 0; n--)
        {
            var components = new List<JsonObject> { Image(r) };
            if (r.Chance(0.15)) components.Add(Mask(r));
            Add(r.Pick(holders.ToArray()), components);
        }
        var steps = new JsonArray();
        for (int n = r.Pick(1, 2, 2, 3, 4); n > 0; n--) steps.Add(Step(r, nodes.Count, holders, parents, parts));
        return new JsonObject { ["fn"] = "Mask.GetModifiedMaterial", ["src"] = src, ["pre"] = new JsonObject { ["nodes"] = nodes }, ["steps"] = steps };
    }

    static JsonObject Step(Rng r, int nodes, List<int> holders, List<int> parents, List<(int Node, int Index, string T)> parts)
    {
        var step = new JsonObject();
        if (r.Chance(0.3)) step["active"] = new JsonArray(new JsonArray(r.Int(1, nodes - 1), r.Int(0, 1)));
        if (r.Chance(0.4))
        {
            var part = r.Pick(parts.Where(p => p.T != "Canvas").ToArray());
            step["enabled"] = new JsonArray(new JsonArray(part.Node, part.Index, r.Int(0, 1)));
        }
        if (r.Chance(0.25))
        {
            int moved = r.Int(1, nodes - 1);
            int to = r.Pick(holders.Where(h => !Below(parents, h, moved)).ToArray());
            parents[moved] = to;
            step["parent"] = new JsonArray(new JsonArray(moved, to));
        }
        var ops = new JsonArray();
        for (int k = r.Pick(0, 0, 1, 1, 2); k > 0; k--)
        {
            var part = r.Pick(parts.Where(p => p.T != "Canvas").ToArray());
            ops.Add(new JsonArray(part.Node, part.Index, part.T == "Mask" ? "showMaskGraphic" : "maskable", r.Chance(0.5)));
        }
        if (ops.Count > 0) step["ops"] = ops;
        return step;
    }
}
