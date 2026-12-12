using System.Text.Json.Nodes;

namespace UiOracle;

/// <summary>
/// Random UnityEngine.UI layout trees: nested Horizontal / Vertical / Grid groups, LayoutElement, ContentSizeFitter and
/// AspectRatioFitter in any combination (the conflicting ones too), then frames with resizes, dirty marks and toggles.
/// Kept out on purpose (docs/client/UI-PORT.md § Hazards): a grid `m_ConstraintCount` under 1 and a cell + spacing within
/// 0.5 of zero, where a float → int conversion overflows and CoreCLR disagrees with IL2CPP.
/// </summary>
internal static partial class UguiGen
{
    const int MaxNodes = 12;
    const int MaxDepth = 3;

    static float Px(Rng r, float max) => FlexGen.Px(r, max);

    public static JsonObject Scenario(Rng r, string src)
    {
        var nodes = new JsonArray();
        var root = Node(r, -1, 0);
        var rt = new JsonObject { ["sizeDelta"] = RootSize(r) };
        if (r.Chance(0.3)) rt["pivot"] = Pivot(r);
        root["rt"] = rt;
        root.Remove("active");
        nodes.Add(root);
        Children(r, nodes, 0, 1, r.Int(1, 5));
        var steps = new JsonArray();
        for (int n = r.Pick(0, 0, 1, 1, 2); n > 0; n--) steps.Add(Step(r, nodes));
        return new JsonObject { ["fn"] = "LayoutRebuilder.Rebuild", ["src"] = src, ["pre"] = new JsonObject { ["nodes"] = nodes }, ["steps"] = steps };
    }

    static JsonObject Step(Rng r, JsonArray nodes)
    {
        var step = new JsonObject();
        var rects = new JsonArray();
        if (r.Chance(0.5)) rects.Add(new JsonArray(0, new JsonObject { ["sizeDelta"] = RootSize(r) }));
        if (r.Chance(0.3)) rects.Add(new JsonArray(r.Int(0, nodes.Count - 1), new JsonObject { ["sizeDelta"] = Floats.Pair(Px(r, 300), Px(r, 300)) }));
        if (r.Chance(0.08)) rects.Add(new JsonArray(r.Int(0, nodes.Count - 1), new JsonObject { ["pivot"] = Pivot(r) }));
        if (rects.Count > 0) step["rt"] = rects;
        if (r.Chance(0.15)) step["active"] = new JsonArray(new JsonArray(r.Int(0, nodes.Count - 1), r.Int(0, 1)));
        if (r.Chance(0.15))
        {
            int node = r.Int(0, nodes.Count - 1);
            if (nodes[node]!["c"] is JsonArray { Count: > 0 } c) step["enabled"] = new JsonArray(new JsonArray(node, r.Int(0, c.Count - 1), r.Int(0, 1)));
        }
        var dirty = new JsonArray();
        for (int k = r.Pick(0, 0, 1, 2); k > 0; k--) dirty.Add(r.Int(0, nodes.Count - 1));
        if (dirty.Count > 0) step["dirty"] = dirty;
        return step;
    }

    static void Children(Rng r, JsonArray nodes, int parent, int depth, int count)
    {
        for (int i = 0; i < count && nodes.Count < MaxNodes; i++)
        {
            var node = Node(r, parent, depth);
            nodes.Add(node);
            int index = nodes.Count - 1;
            bool group = node["c"] is JsonArray c && c.Any(x => x!["t"]!.GetValue<string>().EndsWith("LayoutGroup"));
            if (depth < MaxDepth && (group || r.Chance(0.15))) Children(r, nodes, index, depth + 1, r.Pick(0, 1, 2, 2, 3, 4));
        }
    }

    static JsonObject Node(Rng r, int parent, int depth)
    {
        var c = new JsonArray();
        int roll = r.Int(0, 99);
        if (roll < 28) c.Add(Group(r, "HorizontalLayoutGroup"));
        else if (roll < 56) c.Add(Group(r, "VerticalLayoutGroup"));
        else if (roll < 68) c.Add(Grid(r));
        if (r.Chance(0.45)) c.Add(Element(r));
        if (r.Chance(roll < 68 ? 0.3 : 0.08)) c.Add(Fitter(r));
        if (r.Chance(0.12)) c.Add(Aspect(r));
        if (r.Chance(0.25)) Shuffle(r, c);
        foreach (var x in c)
            if (r.Chance(0.04)) x!["enabled"] = false;
        var node = new JsonObject { ["p"] = parent };
        if (parent >= 0) node["rt"] = ChildRect(r);
        if (c.Count > 0) node["c"] = c;
        if (r.Chance(0.05)) node["active"] = false;
        return node;
    }

    static void Shuffle(Rng r, JsonArray c)
    {
        for (int i = c.Count - 1; i > 0; i--)
        {
            int j = r.Int(0, i);
            var a = c[i]!.DeepClone();
            c[i] = c[j]!.DeepClone();
            c[j] = a;
        }
    }

    static JsonObject Padding(Rng r) => r.Pick(0, 0, 1, 2) switch
    {
        0 => new JsonObject { ["left"] = 0, ["right"] = 0, ["top"] = 0, ["bottom"] = 0 },
        1 => new JsonObject { ["left"] = 8, ["right"] = 8, ["top"] = 8, ["bottom"] = 8 },
        _ => new JsonObject { ["left"] = r.Int(-10, 40), ["right"] = r.Int(-10, 40), ["top"] = r.Int(-10, 40), ["bottom"] = r.Int(-10, 40) },
    };

    internal static JsonObject Group(Rng r, string type)
    {
        var f = new JsonObject { ["m_Padding"] = Padding(r), ["m_ChildAlignment"] = r.Int(0, 8) };
        f["m_Spacing"] = Floats.Encode(r.Pick(0f, 0f, 4f, Px(r, 30), -Px(r, 10)));
        foreach (var name in new[] { "m_ChildForceExpandWidth", "m_ChildForceExpandHeight", "m_ChildControlWidth", "m_ChildControlHeight" }) f[name] = r.Chance(0.6);
        foreach (var name in new[] { "m_ChildScaleWidth", "m_ChildScaleHeight", "m_ReverseArrangement" }) f[name] = r.Chance(0.2);
        return new JsonObject { ["t"] = type, ["f"] = f };
    }

    internal static JsonObject Grid(Rng r)
    {
        var f = new JsonObject { ["m_Padding"] = Padding(r), ["m_ChildAlignment"] = r.Int(0, 8), ["m_StartCorner"] = r.Int(0, 3), ["m_StartAxis"] = r.Int(0, 1) };
        var cell = new float[2];
        var gap = new float[2];
        for (int a = 0; a < 2; a++)
        {
            cell[a] = r.Pick(100f, 64f, 32f, 1f + Px(r, 150));
            gap[a] = r.Pick(0f, 0f, 4f, Px(r, 20), -Px(r, 20), -cell[a] - 1f - Px(r, 20));
            if (MathF.Abs(cell[a] + gap[a]) < 0.5f) gap[a] = 0f;
        }
        f["m_CellSize"] = new JsonObject { ["x"] = Floats.Encode(cell[0]), ["y"] = Floats.Encode(cell[1]) };
        f["m_Spacing"] = new JsonObject { ["x"] = Floats.Encode(gap[0]), ["y"] = Floats.Encode(gap[1]) };
        f["m_Constraint"] = r.Int(0, 2);
        f["m_ConstraintCount"] = r.Pick(1, 2, 2, 3, 4, 5);
        return new JsonObject { ["t"] = "GridLayoutGroup", ["f"] = f };
    }

    internal static JsonObject Element(Rng r)
    {
        var f = new JsonObject();
        if (r.Chance(0.1)) f["m_IgnoreLayout"] = r.Chance(0.8);
        foreach (var name in new[] { "m_MinWidth", "m_MinHeight", "m_PreferredWidth", "m_PreferredHeight" })
        {
            if (r.Chance(0.45)) f[name] = Floats.Encode(r.Chance(0.06) ? -1f : Px(r, 250));
        }
        foreach (var name in new[] { "m_FlexibleWidth", "m_FlexibleHeight" })
        {
            if (r.Chance(0.35)) f[name] = Floats.Encode(r.Pick(0f, 1f, 1f, 2f, 0.5f, -1f, (float)(r.Unit() * 3)));
        }
        if (r.Chance(0.2)) f["m_LayoutPriority"] = r.Pick(0, 1, 2, -1, 3);
        return new JsonObject { ["t"] = "LayoutElement", ["f"] = f };
    }

    internal static JsonObject Fitter(Rng r) => new()
    {
        ["t"] = "ContentSizeFitter", ["f"] = new JsonObject { ["m_HorizontalFit"] = r.Int(0, 2), ["m_VerticalFit"] = r.Int(0, 2) },
    };

    static JsonObject Aspect(Rng r) => new()
    {
        ["t"] = "AspectRatioFitter",
        ["f"] = new JsonObject { ["m_AspectMode"] = r.Int(0, 4), ["m_AspectRatio"] = Floats.Encode(r.Pick(1f, 16f / 9f, 0.5f, 2f, 4f / 3f, -1.5f, 0.01f + (float)(r.Unit() * 3))) },
    };

    static JsonArray RootSize(Rng r) => r.Int(0, 6) switch
    {
        0 => Floats.Pair(1920, 1080),
        1 => Floats.Pair(800, 600),
        2 => Floats.Pair(300, 50),
        3 => Floats.Pair(64, 400),
        4 => Floats.Pair(0, 0),
        _ => Floats.Pair(Px(r, 1200), Px(r, 800)),
    };

    static JsonArray Pivot(Rng r)
    {
        var p = r.Pick<float[]>([0.5f, 0.5f], [0, 1], [0, 0], [1, 0.25f], [(float)r.Unit(), (float)r.Unit()]);
        return Floats.Pair(p[0], p[1]);
    }

    static JsonObject ChildRect(Rng r)
    {
        var rt = new JsonObject();
        if (r.Chance(0.6)) rt["sizeDelta"] = Floats.Pair(Px(r, 300), Px(r, 300));
        if (r.Chance(0.2)) rt["anchoredPosition"] = Floats.Pair(Px(r, 50), -Px(r, 50));
        if (r.Chance(0.3)) rt["pivot"] = Pivot(r);
        if (r.Chance(0.2))
        {
            var (min, max) = r.Pick<(float[], float[])>(([0, 0], [1, 1]), ([0, 1], [1, 1]), ([0.25f, 0], [0.75f, 1]), ([0, 1], [0, 1]), ([0, 0], [0, 1]));
            rt["anchorMin"] = Floats.Pair(min[0], min[1]);
            rt["anchorMax"] = Floats.Pair(max[0], max[1]);
        }
        if (r.Chance(0.12)) rt["localScale"] = Floats.Pair(r.Pick(0.5f, 2f, 0.75f, 1.25f, 0f, 1f), r.Pick(0.5f, 2f, 0.75f, 1.25f, 0f, 1f));
        return rt;
    }
}
