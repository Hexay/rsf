using System.Text.Json.Nodes;

namespace UiOracle;

/// <summary>
/// Rust.UI's RustLayout: nested in itself and in the UnityEngine.UI groups, with fitters and elements beside it,
/// then the same frames as the uGUI kind. `IgnoreLayout` holds node indices.
/// </summary>
internal static partial class UguiGen
{
    public static JsonObject RustScenario(Rng r, string src)
    {
        var nodes = new JsonArray();
        var root = RustNode(r, -1);
        var rt = new JsonObject { ["sizeDelta"] = RootSize(r) };
        if (r.Chance(0.3)) rt["pivot"] = Pivot(r);
        root["rt"] = rt;
        root.Remove("active");
        nodes.Add(root);
        RustChildren(r, nodes, 0, 1, r.Int(1, 5));
        for (int i = 0; i < nodes.Count; i++)
        {
            foreach (var c in nodes[i]!["c"] as JsonArray ?? [])
            {
                if (c!["t"]!.GetValue<string>() != "RustLayout" || !r.Chance(0.3)) continue;
                var ignore = new JsonArray();
                var children = Enumerable.Range(0, nodes.Count).Where(k => nodes[k]!["p"]!.GetValue<int>() == i).ToArray();
                for (int k = r.Pick(0, 1, 1, 2); k > 0; k--) ignore.Add(children.Length > 0 && r.Chance(0.85) ? r.Pick(children) : r.Int(0, nodes.Count - 1));
                c["f"]!["IgnoreLayout"] = ignore;
            }
        }
        var steps = new JsonArray();
        for (int n = r.Pick(0, 0, 1, 1, 2); n > 0; n--) steps.Add(Step(r, nodes));
        return new JsonObject { ["fn"] = "RustLayout.DoLayout", ["src"] = src, ["pre"] = new JsonObject { ["nodes"] = nodes }, ["steps"] = steps };
    }

    static void RustChildren(Rng r, JsonArray nodes, int parent, int depth, int count)
    {
        for (int i = 0; i < count && nodes.Count < MaxNodes; i++)
        {
            var node = RustNode(r, parent);
            nodes.Add(node);
            int index = nodes.Count - 1;
            bool group = node["c"] is JsonArray c && c.Any(x => x!["t"]!.GetValue<string>() is var t && (t == "RustLayout" || t.EndsWith("LayoutGroup")));
            if (depth < MaxDepth && (group || r.Chance(0.1))) RustChildren(r, nodes, index, depth + 1, r.Pick(0, 1, 2, 2, 3, 4));
        }
    }

    static JsonObject RustNode(Rng r, int parent)
    {
        var c = new JsonArray();
        int roll = r.Int(0, 99);
        if (roll < 50) c.Add(RustLayout(r));
        else if (roll < 58) c.Add(Group(r, "HorizontalLayoutGroup"));
        else if (roll < 66) c.Add(Group(r, "VerticalLayoutGroup"));
        else if (roll < 71) c.Add(Grid(r));
        // A second group on the object: GetComponentInParent<ILayoutGroup> then finds whichever is first.
        if (roll < 50 && r.Chance(0.08)) c.Add(r.Chance(0.5) ? Group(r, r.Chance(0.5) ? "HorizontalLayoutGroup" : "VerticalLayoutGroup") : RustLayout(r));
        if (r.Chance(0.25)) c.Add(Element(r));
        if (r.Chance(roll < 71 ? 0.2 : 0.05)) c.Add(Fitter(r));
        if (r.Chance(0.06)) c.Add(Aspect(r));
        if (r.Chance(0.3)) Shuffle(r, c);
        foreach (var x in c)
            if (r.Chance(0.04)) x!["enabled"] = false;
        var node = new JsonObject { ["p"] = parent };
        if (parent >= 0) node["rt"] = ChildRect(r);
        if (c.Count > 0) node["c"] = c;
        if (r.Chance(0.06)) node["active"] = false;
        return node;
    }

    static JsonObject RustLayout(Rng r)
    {
        var f = new JsonObject { ["Mode"] = r.Int(0, 3), ["ReverseOrder"] = r.Chance(0.25), ["Padding"] = Padding(r) };
        f["Spacing"] = Floats.Encode(r.Pick(0f, 0f, 4f, Px(r, 30), -Px(r, 10)));
        f["ChildrenFill"] = r.Chance(0.4);
        f["ResizeToChildren"] = r.Chance(0.5);
        f["ResizeToChildrenOpposite"] = r.Chance(0.3);
        f["MaxHeight"] = r.Pick(0, 0, 0, 0, 50, 200, 600, -5);
        return new JsonObject { ["t"] = "RustLayout", ["f"] = f };
    }
}
