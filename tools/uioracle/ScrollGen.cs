using System.Text.Json.Nodes;

namespace UiOracle;

/// <summary>
/// One ScrollRect: a viewport (itself, a stretched child or an odd rect), a content rect that is plain or laid
/// out by a group with a fitter, up to two scrollbars in every visibility mode, sometimes under a layout group.
/// Steps are frames with a `dt`, velocity and scroll-wheel input, normalized-position writes, scrollbar writes
/// (the listener path), resizes, teleports and enable / active flips. Dragging belongs to the `events` kind.
/// </summary>
internal static class ScrollGen
{
    static float Px(Rng r, float max) => FlexGen.Px(r, max);

    static JsonNode F(float v) => Floats.Encode(v);

    static JsonObject Xy(float x, float y) => new() { ["x"] = F(x), ["y"] = F(y) };

    static int Add(JsonArray nodes, int parent, JsonObject rt, params JsonObject[] components)
    {
        var node = new JsonObject { ["p"] = parent, ["rt"] = rt };
        if (components.Length > 0) node["c"] = new JsonArray([.. components]);
        nodes.Add(node);
        return nodes.Count - 1;
    }

    static JsonObject Stretch(float w = 0, float h = 0) => new() { ["anchorMin"] = Floats.Pair(0, 0), ["anchorMax"] = Floats.Pair(1, 1), ["sizeDelta"] = Floats.Pair(w, h) };

    static JsonObject Sized(Rng r, float w, float h)
    {
        var rt = new JsonObject { ["sizeDelta"] = Floats.Pair(Px(r, w), Px(r, h)) };
        if (r.Chance(0.3)) rt["anchoredPosition"] = Floats.Pair(Px(r, 60) - 30f, Px(r, 60) - 30f);
        if (r.Chance(0.3)) rt["pivot"] = Pivot(r);
        if (r.Chance(0.08)) rt["localScale"] = Floats.Pair(r.Pick(0.5f, 2f, 1.25f), r.Pick(0.5f, 2f, 1.25f));
        return rt;
    }

    static JsonArray Pivot(Rng r)
    {
        var p = r.Pick<float[]>([0, 1], [0, 1], [0.5f, 0.5f], [0, 0], [1, 1], [(float)r.Unit(), (float)r.Unit()]);
        return Floats.Pair(p[0], p[1]);
    }

    public static JsonObject Scenario(Rng r, string src)
    {
        var nodes = new JsonArray();
        var root = new JsonObject { ["p"] = -1, ["rt"] = new JsonObject { ["sizeDelta"] = Floats.Pair(Px(r, 900), Px(r, 700)) } };
        bool laidOut = r.Chance(0.2);
        if (laidOut) root["c"] = new JsonArray { UguiGen.Group(r, r.Pick("HorizontalLayoutGroup", "VerticalLayoutGroup")) };
        nodes.Add(root);

        var f = new JsonObject();
        int scroll = laidOut && r.Chance(0.6)
            ? Add(nodes, 0, Sized(r, 500, 400), new JsonObject { ["t"] = "ScrollRect", ["f"] = f }, UguiGen.Element(r))
            : Add(nodes, 0, Sized(r, 500, 400), new JsonObject { ["t"] = "ScrollRect", ["f"] = f });
        int view = r.Int(0, 19) switch
        {
            < 6 => scroll,
            < 13 => Add(nodes, scroll, Stretch()),
            < 16 => Add(nodes, scroll, Stretch(r.Pick(0f, 0f, -17f, 6f), r.Pick(0f, -17f, -17f, 6f))),
            < 19 => Add(nodes, scroll, Sized(r, 400, 300)),
            _ => Add(nodes, 0, Sized(r, 400, 300)),
        };
        if (view != scroll || r.Chance(0.2)) f["m_Viewport"] = view;
        int content = Content(r, nodes, r.Chance(0.92) ? view : r.Pick(0, scroll));
        f["m_Content"] = r.Chance(0.04) ? -1 : r.Chance(0.02) ? view : content;

        var bars = new List<int>();
        foreach (var (field, visibility, spacing, directions) in new[]
        {
            ("m_HorizontalScrollbar", "m_HorizontalScrollbarVisibility", "m_HorizontalScrollbarSpacing", new[] { 0, 0, 1, 2 }),
            ("m_VerticalScrollbar", "m_VerticalScrollbarVisibility", "m_VerticalScrollbarSpacing", [2, 3, 3, 0]),
        })
        {
            if (r.Chance(0.45)) continue;
            int bar = Scrollbar(r, nodes, r.Chance(0.9) ? scroll : 0, r.Pick(directions));
            bars.Add(bar);
            f[field] = new JsonArray(bar, 0);
            f[visibility] = r.Int(0, 2);
            if (r.Chance(0.4)) f[spacing] = F(r.Pick(-3f, 4f, Px(r, 12)));
        }
        if (r.Chance(0.25)) f["m_Horizontal"] = r.Chance(0.4);
        if (r.Chance(0.25)) f["m_Vertical"] = r.Chance(0.4);
        f["m_MovementType"] = r.Pick(0, 1, 1, 2, 2);
        if (r.Chance(0.4)) f["m_Elasticity"] = F(r.Pick(0.1f, 0f, 0.3f, 0.00005f, (float)r.Unit(), -0.5f));
        if (r.Chance(0.25)) f["m_Inertia"] = r.Chance(0.3);
        if (r.Chance(0.4)) f["m_DecelerationRate"] = F(r.Pick(0.135f, 0f, 1f, 0.5f, (float)r.Unit(), 2f));
        if (r.Chance(0.03)) nodes[scroll]!["c"]![0]!["enabled"] = false;

        var pre = new JsonObject { ["nodes"] = nodes, ["dt"] = Dt(r) };
        if (r.Chance(0.3))
        {
            var statics = new JsonObject();
            if (r.Chance(0.5)) statics["ScrollMaxVelocity"] = F(r.Pick(0f, 100f, (float)(r.Unit() * 300)));
            if (r.Chance(0.4)) statics["ScrollDecay"] = F(r.Pick(0.5f, 1f, (float)r.Unit()));
            if (r.Chance(0.5)) statics["GlobalSensitivity"] = F(r.Pick(0f, (float)(r.Unit() * 3), (float)(r.Unit() * 3)));
            if (r.Chance(0.5)) statics["ScrollSpeed"] = F(r.Pick(100f, (float)(r.Unit() * 300), (float)(r.Unit() * 300)));
            pre["statics"] = statics;
        }
        var steps = new JsonArray();
        for (int n = r.Int(2, 7); n > 0; n--) steps.Add(Step(r, nodes, scroll, view, content, bars));
        // Read by nothing in this build (GlobalSensitivity took its place).
        if (r.Chance(0.1)) f["m_ScrollSensitivity"] = F(r.Pick(1f, 0f, 35f));
        return new JsonObject { ["fn"] = "ScrollRect.LateUpdate", ["src"] = src, ["pre"] = pre, ["steps"] = steps };
    }

    static JsonNode Dt(Rng r) => F(r.Int(0, 19) switch
    {
        < 8 => 1f / 60f,
        < 11 => 1f / 144f,
        < 13 => 0.1f,
        13 => 0f,
        14 => 1f,
        15 => r.Pick(-0.01f, float.NaN, 1e-7f),
        _ => (float)(r.Unit() * 0.05),
    });

    /// A size on either side of the view's, so that scrolling is needed on some axes and not on others.
    static int Content(Rng r, JsonArray nodes, int parent)
    {
        var rt = new JsonObject { ["sizeDelta"] = Floats.Pair(Px(r, 1200), Px(r, 1200)), ["pivot"] = Pivot(r) };
        if (r.Chance(0.5))
        {
            var (min, max) = r.Pick<(float[], float[])>(([0, 1], [1, 1]), ([0, 1], [0, 1]), ([0, 0], [1, 1]), ([0, 0], [0, 1]));
            rt["anchorMin"] = Floats.Pair(min[0], min[1]);
            rt["anchorMax"] = Floats.Pair(max[0], max[1]);
        }
        if (r.Chance(0.6)) rt["anchoredPosition"] = Position(r);
        if (r.Chance(0.06)) rt["localScale"] = Floats.Pair(r.Pick(0.5f, 2f), r.Pick(0.5f, 2f));
        if (r.Chance(0.55)) return Add(nodes, parent, rt);
        var group = r.Chance(0.2) ? UguiGen.Grid(r) : UguiGen.Group(r, r.Pick("VerticalLayoutGroup", "VerticalLayoutGroup", "HorizontalLayoutGroup"));
        int content = r.Chance(0.7) ? Add(nodes, parent, rt, group, UguiGen.Fitter(r)) : Add(nodes, parent, rt, group);
        for (int n = r.Int(1, 3); n > 0; n--)
        {
            var child = new JsonObject { ["sizeDelta"] = Floats.Pair(Px(r, 400), Px(r, 400)) };
            if (r.Chance(0.6)) Add(nodes, content, child, UguiGen.Element(r));
            else Add(nodes, content, child);
        }
        return content;
    }

    static JsonArray Position(Rng r) => Floats.Pair(r.Pick(0f, 0f, Px(r, 600) - 300f, (float)(r.Unit() * 2000 - 1000)), r.Pick(0f, 0f, Px(r, 600) - 300f, (float)(r.Unit() * 2000 - 1000)));

    static int Scrollbar(Rng r, JsonArray nodes, int parent, int direction)
    {
        var f = new JsonObject { ["m_Direction"] = direction, ["m_Value"] = F(r.Pick(0f, 1f, (float)r.Unit())), ["m_Size"] = F(r.Pick(0.2f, 1f, (float)r.Unit())) };
        if (r.Chance(0.15)) f["m_NumberOfSteps"] = r.Pick(2, 3, 11);
        var rt = direction < 2
            ? new JsonObject { ["anchorMin"] = Floats.Pair(0, 0), ["anchorMax"] = Floats.Pair(1, 0), ["sizeDelta"] = Floats.Pair(r.Pick(0f, -20f), r.Pick(20f, Px(r, 30))) }
            : new JsonObject { ["anchorMin"] = Floats.Pair(1, 0), ["anchorMax"] = Floats.Pair(1, 1), ["sizeDelta"] = Floats.Pair(r.Pick(20f, Px(r, 30)), r.Pick(0f, -20f)) };
        if (r.Chance(0.2)) rt = Sized(r, 200, 200);
        int bar = Add(nodes, parent, rt, new JsonObject { ["t"] = "Scrollbar", ["f"] = f });
        if (r.Chance(0.08)) nodes[bar]!["active"] = false;
        if (r.Chance(0.9)) f["m_HandleRect"] = Add(nodes, r.Chance(0.5) ? bar : Add(nodes, bar, Stretch()), Stretch());
        return bar;
    }

    static JsonObject Step(Rng r, JsonArray nodes, int scroll, int view, int content, List<int> bars)
    {
        var step = new JsonObject { ["dt"] = Dt(r) };
        if (r.Chance(0.3))
        {
            step["rt"] = new JsonArray(r.Int(0, 5) switch
            {
                < 2 => new JsonArray(content, new JsonObject { ["anchoredPosition"] = Position(r) }),
                2 => new JsonArray(content, new JsonObject { ["sizeDelta"] = Floats.Pair(Px(r, 1200), Px(r, 1200)) }),
                3 => new JsonArray(r.Pick(view, scroll), new JsonObject { ["sizeDelta"] = Floats.Pair(Px(r, 500), Px(r, 400)) }),
                4 => new JsonArray(content, new JsonObject { ["pivot"] = Pivot(r) }),
                _ => new JsonArray(r.Int(0, nodes.Count - 1), new JsonObject { ["sizeDelta"] = Floats.Pair(Px(r, 300), Px(r, 300)) }),
            });
        }
        if (r.Chance(0.08)) step["active"] = new JsonArray(new JsonArray(r.Int(0, nodes.Count - 1), r.Int(0, 1)));
        if (r.Chance(0.08)) step["enabled"] = new JsonArray(new JsonArray(scroll, 0, r.Int(0, 1)));
        if (r.Chance(0.08)) step["dirty"] = new JsonArray(r.Int(0, nodes.Count - 1));
        var ops = new JsonArray();
        for (int n = r.Pick(0, 0, 1, 1, 1, 2); n > 0; n--)
        {
            if (bars.Count > 0 && r.Chance(0.3)) ops.Add(BarOp(r, r.Pick(bars.ToArray())));
            else ops.Add(ScrollOp(r, nodes, scroll, view, content, bars));
        }
        if (ops.Count > 0) step["ops"] = ops;
        return step;
    }

    static float Normalized(Rng r) => r.Pick(0f, 1f, 0.5f, (float)r.Unit(), (float)r.Unit(), -0.25f, 1.5f, float.NaN);

    static float Speed(Rng r) => r.Pick(0f, 0f, 0.5f, -0.99f, 1.01f, 1f, -1f, (float)(r.Unit() * 4000 - 2000), (float)(r.Unit() * 4000 - 2000), 20000f);

    static JsonArray BarOp(Rng r, int bar)
    {
        var (member, arg) = r.Int(0, 9) switch
        {
            < 6 => ("value", F(Normalized(r))),
            < 8 => ("size", F(r.Pick(0.2f, 0f, 1f, (float)r.Unit()))),
            8 => ("SetValueWithoutNotify", F(Normalized(r))),
            _ => ("numberOfSteps", (JsonNode)r.Pick(0, 2, 3, 11)),
        };
        return new JsonArray(bar, 0, member, arg);
    }

    static JsonArray ScrollOp(Rng r, JsonArray nodes, int scroll, int view, int content, List<int> bars)
    {
        JsonNode Bar() => bars.Count > 0 && r.Chance(0.8) ? new JsonArray(r.Pick(bars.ToArray()), 0) : -1;
        var (member, arg) = r.Int(0, 29) switch
        {
            < 7 => ("velocity", Xy(Speed(r), Speed(r))),
            < 12 => ("OnScroll", Floats.Pair(r.Pick(0f, 0f, 1f, -1f, 3f, (float)(r.Unit() * 4 - 2)), r.Pick(0f, 1f, -1f, 1f, -1f, -3f, (float)(r.Unit() * 4 - 2)))),
            < 15 => ("normalizedPosition", Xy(Normalized(r), Normalized(r))),
            15 => ("horizontalNormalizedPosition", F(Normalized(r))),
            16 => ("verticalNormalizedPosition", F(Normalized(r))),
            17 => ("StopMovement", (JsonNode?)null),
            18 => ("movementType", r.Int(0, 2)),
            19 => (r.Pick("horizontal", "vertical"), r.Chance(0.5)),
            20 => ("inertia", r.Chance(0.5)),
            21 => ("elasticity", F(r.Pick(0.1f, 0f, 0.3f, (float)r.Unit()))),
            22 => ("decelerationRate", F(r.Pick(0.135f, 0f, 1f, (float)r.Unit()))),
            // Never the root: a content that is the ScrollRect's ancestor recurses without end in expand mode (§ Hazards).
            23 => ("content", r.Pick(content, content, -1, r.Int(1, nodes.Count - 1))),
            24 => ("viewport", r.Pick(view, -1, scroll, r.Int(0, nodes.Count - 1))),
            25 => ("horizontalScrollbar", Bar()),
            26 => ("verticalScrollbar", Bar()),
            27 => (r.Pick("horizontalScrollbarVisibility", "verticalScrollbarVisibility"), r.Int(0, 2)),
            28 => (r.Pick("horizontalScrollbarSpacing", "verticalScrollbarSpacing"), F(r.Pick(0f, -3f, 4f, Px(r, 12)))),
            _ => ("velocity", Xy(0f, Speed(r))),
        };
        return new JsonArray(scroll, 0, member, arg);
    }
}
