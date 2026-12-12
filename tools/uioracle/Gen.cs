using System.Text.Json.Nodes;

namespace UiOracle;

/// <summary>Seeded random flex trees. Field names are the components' serialized names; an omitted field keeps its initializer.</summary>
internal static class Gen
{
    const int MaxNodes = 14;
    const int MaxDepth = 4;

    public static int Run(Args args)
    {
        ulong seed = ulong.Parse(args.Value("--seed") ?? "1");
        int count = int.Parse(args.Value("--count") ?? "1000");
        using var o = args.Value("--out") is { } path ? new StreamWriter(path) { NewLine = "\n" } : new StreamWriter(Console.OpenStandardOutput()) { NewLine = "\n" };
        for (int i = 0; i < count; i++)
        {
            var r = new Rng(seed * 1_000_003UL + (ulong)i);
            o.WriteLine(Scenario(r, $"gen:{seed}:{i}").ToJsonString());
        }
        return 0;
    }

    static JsonObject Scenario(Rng r, string src)
    {
        var nodes = new JsonArray();
        var root = Container(r, -1, r.Chance(0.15));
        ((JsonObject)root["f"]!)["IsAbsolute"] = r.Chance(0.85);
        AutoSize(r, (JsonObject)root["f"]!);
        root["rt"] = new JsonObject { ["sizeDelta"] = RootSize(r) };
        nodes.Add(root);
        Children(r, nodes, 0, 1, r.Int(1, 6));
        var steps = new JsonArray();
        for (int n = r.Pick(0, 0, 0, 1, 1, 2); n > 0; n--)
        {
            var step = new JsonObject();
            if (r.Chance(0.6)) step["size"] = RootSize(r);
            var dirty = new JsonArray();
            for (int k = r.Int(0, 3); k > 0; k--) dirty.Add(r.Int(0, nodes.Count - 1));
            if (dirty.Count > 0) step["dirty"] = dirty;
            steps.Add(step);
        }
        return new JsonObject { ["fn"] = "FlexElementBase.PerformLayout", ["src"] = src, ["pre"] = new JsonObject { ["nodes"] = nodes }, ["steps"] = steps };
    }

    static void Children(Rng r, JsonArray nodes, int parent, int depth, int count)
    {
        for (int i = 0; i < count && nodes.Count < MaxNodes; i++)
        {
            int roll = r.Int(0, 99);
            bool container = roll < 58 && depth < MaxDepth;
            JsonObject node = roll switch
            {
                < 50 => Container(r, parent, false),
                < 58 => Container(r, parent, true),
                < 66 => Aspect(r, parent),
                < 80 => Text(r, parent),
                < 85 => new JsonObject { ["p"] = parent },
                < 92 => Absolute(r, parent),
                _ => Leaf(r, parent),
            };
            if (roll is >= 85 and < 92) container = depth < MaxDepth;
            if (roll is >= 80 and < 85) container = r.Chance(0.3) && depth < MaxDepth;
            if (roll is not (>= 85 and < 92)) node["rt"] = ChildRect(r);
            if (r.Chance(0.05)) node["active"] = false;
            if (r.Chance(0.03) && node.ContainsKey("t")) node["enabled"] = false;
            nodes.Add(node);
            int index = nodes.Count - 1;
            if (container) Children(r, nodes, index, depth + 1, r.Pick(0, 1, 1, 2, 2, 3, 4, 5));
        }
    }

    static JsonObject Container(Rng r, int parent, bool columns)
    {
        var f = Item(r, 0, 1);
        Base(r, f, 0.1);
        f["Padding"] = r.Chance(0.5) ? Padding(0, 0, 0, 0) : r.Chance(0.5) ? Padding(Px(r, 40), Px(r, 40), Px(r, 40), Px(r, 40)) : Padding(8, 8, 8, 8);
        if (columns)
        {
            f["HorizontalSpacing"] = Floats.Encode(r.Chance(0.5) ? 0 : Px(r, 30));
            f["VerticalSpacing"] = Floats.Encode(r.Chance(0.5) ? 0 : Px(r, 30));
            f["FixedColumnCount"] = r.Chance(0.5);
            f["ColumnCount"] = r.Int(1, 5);
            f["ColumnMinWidth"] = r.Pick(1, 50, 100, 150, 300, r.Int(1, 400));
            f["VerticalFill"] = r.Chance(0.4);
        }
        else
        {
            f["FlexDirection"] = r.Int(0, 3);
            f["JustifyContent"] = r.Int(0, 5);
            f["AlignItems"] = r.Pick(3, 3, 0, 1, 2);
            f["Gap"] = Floats.Encode(r.Chance(0.5) ? 0 : Px(r, 30));
        }
        return new JsonObject { ["p"] = parent, ["t"] = columns ? "FlexColumnsElement" : "FlexElement", ["f"] = f };
    }

    static JsonObject Leaf(Rng r, int parent)
    {
        var f = Item(r, 0, 1);
        Base(r, f, 0.85);
        f["FlexDirection"] = r.Int(0, 3);
        return new JsonObject { ["p"] = parent, ["t"] = "FlexElement", ["f"] = f };
    }

    static JsonObject Absolute(Rng r, int parent)
    {
        var node = Container(r, parent, r.Chance(0.15));
        var f = (JsonObject)node["f"]!;
        f["IsAbsolute"] = true;
        AutoSize(r, f);
        var (min, max) = r.Pick<(float[], float[])>(([0.5f, 0.5f], [0.5f, 0.5f]), ([0, 0], [1, 1]), ([0, 1], [1, 1]), ([0.25f, 0], [0.75f, 1]));
        var pivot = r.Pick<float[]>([0, 1], [0.5f, 0.5f], [0, 0], [1, 0.25f]);
        node["rt"] = new JsonObject
        {
            ["anchorMin"] = Floats.Pair(min[0], min[1]), ["anchorMax"] = Floats.Pair(max[0], max[1]), ["pivot"] = Floats.Pair(pivot[0], pivot[1]),
            ["sizeDelta"] = min[0] == max[0] ? Floats.Pair(Px(r, 400), Px(r, 300)) : Floats.Pair(-Px(r, 40), min[1] == max[1] ? Px(r, 200) : -Px(r, 40)),
            ["anchoredPosition"] = Floats.Pair(Px(r, 100), -Px(r, 100)),
        };
        return node;
    }

    static JsonObject Aspect(Rng r, int parent)
    {
        var f = Item(r, 1, 1);
        if (r.Chance(0.7))
        {
            var (x, y) = r.Pick((1f, 1f), (4f, 3f), (21f, 9f), (0f, 1f), (3f, -1f), (Px(r, 10), Px(r, 10)));
            f["AspectRatio"] = new JsonObject { ["x"] = Floats.Encode(x), ["y"] = Floats.Encode(y) };
        }
        return new JsonObject { ["p"] = parent, ["t"] = "FlexAspectRatio", ["f"] = f };
    }

    static JsonObject Text(Rng r, int parent) => new()
    {
        ["p"] = parent, ["t"] = "FlexText", ["f"] = Item(r, 1, 1),
        ["text"] = new JsonObject { ["w"] = Floats.Encode(r.Chance(0.1) ? 0 : Px(r, 800)), ["h"] = Floats.Encode(r.Pick(12f, 14f, 16f, 24f, 17.5f, Px(r, 40))) },
    };

    /// The IFlexNode style every component kind carries under the same names.
    static JsonObject Item(Rng r, int grow, int shrink)
    {
        var f = new JsonObject();
        Length(r, f, "Basis", 0.3, 400);
        if (r.Chance(0.5)) f["Grow"] = r.Pick(0, 1, 1, 2, 3);
        else if (grow != 0 && r.Chance(0.5)) f["Grow"] = 0;
        if (r.Chance(0.3)) f["Shrink"] = r.Pick(0, 0, 2, 3);
        if (r.Chance(0.3)) f["AlignSelf"] = new JsonObject { ["HasValue"] = r.Chance(0.85), ["Value"] = r.Int(0, 3) };
        Length(r, f, "MinWidth", 0.2, 300);
        Length(r, f, "MaxWidth", 0.2, 600);
        Length(r, f, "MinHeight", 0.2, 200);
        Length(r, f, "MaxHeight", 0.2, 400);
        return f;
    }

    static void Base(Rng r, JsonObject f, double overrideChance)
    {
        foreach (var name in new[] { "OverridePreferredWidth", "OverridePreferredHeight" })
        {
            if (r.Chance(overrideChance)) f[name] = new JsonObject { ["HasValue"] = r.Chance(0.95), ["Value"] = Floats.Encode(Px(r, 300)) };
        }
    }

    static void AutoSize(Rng r, JsonObject f)
    {
        f["AutoSizeX"] = r.Chance(0.3);
        f["AutoSizeY"] = r.Chance(0.3);
    }

    static void Length(Rng r, JsonObject f, string name, double chance, float pxMax)
    {
        if (!r.Chance(chance)) return;
        bool percent = r.Chance(0.35);
        f[name] = new JsonObject { ["HasValue"] = r.Chance(0.93), ["Value"] = Floats.Encode(percent ? r.Pick(0f, 25f, 50f, 100f, 33.3f, 120f, Px(r, 100)) : Px(r, pxMax)), ["Unit"] = percent ? 1 : 0 };
    }

    static JsonObject Padding(float l, float rgt, float t, float b) =>
        new() { ["left"] = Floats.Encode(l), ["right"] = Floats.Encode(rgt), ["top"] = Floats.Encode(t), ["bottom"] = Floats.Encode(b) };

    static JsonArray RootSize(Rng r) => r.Int(0, 6) switch
    {
        0 => Floats.Pair(1920, 1080),
        1 => Floats.Pair(800, 600),
        2 => Floats.Pair(300, 50),
        3 => Floats.Pair(64, 400),
        4 => Floats.Pair(0, 0),
        _ => Floats.Pair(Px(r, 1200), Px(r, 800)),
    };

    static JsonObject ChildRect(Rng r)
    {
        var rt = new JsonObject();
        if (r.Chance(0.5)) rt["sizeDelta"] = Floats.Pair(Px(r, 300), Px(r, 300));
        if (r.Chance(0.3)) rt["anchoredPosition"] = Floats.Pair(Px(r, 50), -Px(r, 50));
        if (r.Chance(0.12)) rt["localScale"] = Floats.Pair(r.Pick(0.5f, 2f, 0.75f, 1.25f, 0f, 1f), r.Pick(0.5f, 2f, 0.75f, 1.25f, 0f, 1f));
        return rt;
    }

    /// Half the values on a 4 px grid, the rest whole, half-pixel or arbitrary floats (rounding paths).
    static float Px(Rng r, float max) => r.Int(0, 9) switch
    {
        < 5 => r.Int(0, (int)(max / 4)) * 4f,
        < 7 => r.Int(0, (int)max),
        7 => r.Int(0, (int)max * 2) / 2f,
        _ => (float)(r.Unit() * max),
    };
}
