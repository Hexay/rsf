using System.Text.Json.Nodes;

namespace UiOracle;

/// <summary>
/// RectMask2Ds nested up to three deep under a (sometimes scaled, moved, nested or missing) Canvas, with Images
/// inside and outside them and the odd CanvasGroup. Steps move and resize rects, flip masks and graphics,
/// write padding / softness / alpha / maskable, and say whether renderers moved.
/// </summary>
internal static class ClipGen
{
    internal static JsonNode F(float v) => Floats.Encode(v);

    internal static JsonArray V(float x, float y) => new(F(x), F(y));

    static float Edge(Rng r) => r.Pick(0f, 0f, 0f, 10f, -10f, 50f, 400f, (float)(r.Unit() * 60 - 20));

    internal static JsonObject Padding(Rng r) => new() { ["x"] = F(Edge(r)), ["y"] = F(Edge(r)), ["z"] = F(Edge(r)), ["w"] = F(Edge(r)) };

    internal static JsonObject Softness(Rng r) => new() { ["m_X"] = r.Pick(0, 0, 4, 20, -3), ["m_Y"] = r.Pick(0, 0, 4, 20, -3) };

    internal static JsonArray Size(Rng r) => r.Int(0, 9) switch
    {
        < 4 => V(r.Int(1, 40) * 10f, r.Int(1, 40) * 10f),
        4 => V(0f, 100f),
        5 => V(-50f, 80f),
        6 => V(100f, 100f),
        _ => V((float)(r.Unit() * 500), (float)(r.Unit() * 500)),
    };

    /// Positions on a coarse grid as often as not: rects that only touch are the `Overlaps` edge.
    internal static JsonArray Position(Rng r) => r.Int(0, 9) switch
    {
        < 3 => V(0f, 0f),
        < 6 => V(r.Int(-6, 6) * 100f, r.Int(-6, 6) * 100f),
        _ => V((float)(r.Unit() * 1200 - 600), (float)(r.Unit() * 1200 - 600)),
    };

    internal static JsonArray Scale(Rng r) => r.Int(0, 9) switch { < 6 => V(1f, 1f), 6 => V(0.5f, 0.5f), 7 => V(2f, 1.5f), 8 => V(-1f, 1f), _ => V((float)(r.Unit() * 2 + 0.1), (float)(r.Unit() * 2 + 0.1)) };

    internal static JsonObject Rt(Rng r) => new() { ["sizeDelta"] = Size(r), ["anchoredPosition"] = Position(r), ["pivot"] = r.Chance(0.7) ? V(0.5f, 0.5f) : V((float)r.Unit(), (float)r.Unit()), ["localScale"] = Scale(r) };

    internal static JsonObject Mask(Rng r)
    {
        var f = new JsonObject();
        if (r.Chance(0.5)) f["m_Padding"] = Padding(r);
        if (r.Chance(0.3)) f["m_Softness"] = Softness(r);
        var mask = new JsonObject { ["t"] = "RectMask2D", ["f"] = f };
        if (r.Chance(0.15)) mask["enabled"] = false;
        return mask;
    }

    internal static JsonObject Group(Rng r)
    {
        var set = new JsonObject { ["alpha"] = F(r.Pick(1f, 1f, 0.5f, 0f, 0f, -1f)) };
        if (r.Chance(0.25)) set["ignoreParentGroups"] = true;
        var group = new JsonObject { ["t"] = "CanvasGroup", ["set"] = set };
        if (r.Chance(0.2)) group["enabled"] = false;
        return group;
    }

    public static JsonObject Scenario(Rng r, string src)
    {
        var nodes = new JsonArray();
        var (masks, graphics, groups, holders) = (new List<int>(), new List<int>(), new List<(int Node, int Index)>(), new List<int>());
        int Add(int parent, JsonObject rt, List<JsonObject> components)
        {
            if (r.Chance(0.12))
            {
                components.Add(Group(r));
                groups.Add((nodes.Count, components.Count - 1));
            }
            nodes.Add(new JsonObject { ["p"] = parent, ["rt"] = rt, ["c"] = new JsonArray([.. components]) });
            return nodes.Count - 1;
        }
        var root = new List<JsonObject>();
        if (r.Chance(0.9))
        {
            var canvas = new JsonObject { ["t"] = "Canvas" };
            if (r.Chance(0.2)) canvas["set"] = new JsonObject { ["renderMode"] = r.Pick(1, 2, 2) };
            root.Add(canvas);
        }
        holders.Add(Add(-1, new JsonObject { ["sizeDelta"] = V(800f, 600f), ["anchoredPosition"] = r.Chance(0.7) ? V(0f, 0f) : Position(r), ["localScale"] = Scale(r) }, root));
        for (int n = r.Int(1, 4); n > 0; n--)
        {
            var components = new List<JsonObject>();
            if (r.Chance(0.15)) components.Add(new JsonObject { ["t"] = "Canvas" });
            bool mask = r.Chance(0.8);
            if (mask) components.Add(Mask(r));
            if (r.Chance(0.2)) components.Add(Image(r));
            int node = Add(r.Pick(holders.ToArray()), Rt(r), components);
            holders.Add(node);
            if (mask) masks.Add(node);
            if (components.Any(c => c["t"]!.GetValue<string>() == "Image")) graphics.Add(node);
        }
        for (int n = r.Int(1, 4); n > 0; n--) graphics.Add(Add(r.Pick(holders.ToArray()), Rt(r), [Image(r)]));
        int Index(int node, string t) => nodes[node]!["c"]!.AsArray().Select((c, i) => (c, i)).First(x => x.c!["t"]!.GetValue<string>() == t).i;
        var steps = new JsonArray();
        for (int n = r.Pick(1, 2, 2, 3, 4); n > 0; n--)
        {
            var step = new JsonObject();
            if (r.Chance(0.5))
            {
                var change = r.Int(0, 3) switch { 0 => new JsonObject { ["sizeDelta"] = Size(r) }, 3 => new JsonObject { ["localScale"] = Scale(r) }, _ => new JsonObject { ["anchoredPosition"] = Position(r) } };
                step["rt"] = new JsonArray(new JsonArray(r.Int(0, nodes.Count - 1), change));
            }
            if (r.Chance(0.3))
            {
                bool mask = masks.Count > 0 && r.Chance(0.6);
                int node = r.Pick((mask ? masks : graphics).ToArray());
                step["enabled"] = new JsonArray(new JsonArray(node, Index(node, mask ? "RectMask2D" : "Image"), r.Int(0, 1)));
            }
            var ops = new JsonArray();
            for (int k = r.Pick(0, 0, 1, 1, 2); k > 0; k--)
            {
                int kind = r.Int(0, 9);
                if (kind < 5 && masks.Count > 0)
                {
                    int node = r.Pick(masks.ToArray());
                    var (member, arg) = kind switch { < 2 => ("padding", (JsonNode?)Padding(r)), < 4 => ("softness", Softness(r)), _ => ("UpdateClipSoftness", null) };
                    ops.Add(new JsonArray(node, Index(node, "RectMask2D"), member, arg));
                }
                else if (kind < 7 && groups.Count > 0)
                {
                    var g = r.Pick(groups.ToArray());
                    ops.Add(new JsonArray(g.Node, g.Index, "alpha", F(r.Pick(1f, 0.5f, 0f, 0f))));
                }
                else
                {
                    int node = r.Pick(graphics.ToArray());
                    ops.Add(new JsonArray(node, Index(node, "Image"), "maskable", r.Chance(0.5)));
                }
            }
            if (ops.Count > 0) step["ops"] = ops;
            if (r.Chance(0.4)) step["moved"] = false;
            steps.Add(step);
        }
        // A mask re-enabled after a pass it sat out invisible: only OnEnable's visibility reset tells that from a first pass.
        if (masks.Count > 0 && groups.Count > 0 && r.Chance(0.15))
        {
            int node = r.Pick(masks.ToArray());
            JsonArray Alphas(float a) => new(groups.Select(g => (JsonNode)new JsonArray(g.Node, g.Index, "alpha", F(a))).ToArray());
            JsonArray Enabled(int on) => new(new JsonArray(node, Index(node, "RectMask2D"), on));
            steps.Add(new JsonObject { ["enabled"] = Enabled(1), ["ops"] = Alphas(0f) });
            steps.Add(new JsonObject { ["enabled"] = Enabled(0) });
            steps.Add(new JsonObject { ["enabled"] = Enabled(1), ["ops"] = Alphas(1f), ["moved"] = false });
        }
        return new JsonObject { ["fn"] = "RectMask2D.PerformClipping", ["src"] = src, ["pre"] = new JsonObject { ["nodes"] = nodes }, ["steps"] = steps };
    }

    internal static JsonObject Image(Rng r)
    {
        var image = new JsonObject { ["t"] = "Image" };
        if (r.Chance(0.15)) image["f"] = new JsonObject { ["m_Maskable"] = false };
        if (r.Chance(0.1)) image["enabled"] = false;
        return image;
    }
}
