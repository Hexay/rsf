using System.Text.Json.Nodes;

namespace UiOracle;

/// <summary>
/// `nav`: selectables placed on a loose grid (ties and near-ties in the scoring) under a canvas and a scaled
/// holder, every navigation mode, wrap-around and explicit targets, Sliders and Scrollbars of every direction.
/// Steps move the selection (`exec:move` on it), call FindSelectable with free directions and the four
/// FindSelectableOn*, and between them move, resize, disable and re-enable (the static list reorders).
/// </summary>
internal static class NavGen
{
    static JsonNode F(float v) => Floats.Encode(v);

    static float Coordinate(Rng r) => r.Pick(-200f, -100f, -100f, 0f, 0f, 100f, 100f, 200f, (float)(r.Unit() * 600 - 300), (float)r.Int(-300, 300));

    static JsonObject Rect(Rng r)
    {
        var rt = new JsonObject { ["anchoredPosition"] = Floats.Pair(Coordinate(r), Coordinate(r)) };
        if (r.Chance(0.6)) rt["sizeDelta"] = r.Pick(Floats.Pair(100f, 30f), Floats.Pair(30f, 30f), Floats.Pair(160f, 20f), Floats.Pair(0f, 0f), Floats.Pair((float)(r.Unit() * 200), (float)(r.Unit() * 100)));
        if (r.Chance(0.25)) rt["pivot"] = r.Pick(Floats.Pair(0f, 0f), Floats.Pair(1f, 1f), Floats.Pair(0f, 1f), Floats.Pair((float)r.Unit(), (float)r.Unit()));
        return rt;
    }

    static JsonArray Scale(Rng r) => r.Pick(Floats.Pair(1f, 1f), Floats.Pair(2f, 2f), Floats.Pair(0.5f, 0.5f), Floats.Pair(1.5f, 0.75f), Floats.Pair(-1f, 1f), Floats.Pair(0f, 1f));

    static JsonArray Direction(Rng r) => r.Int(0, 11) switch
    {
        0 => new JsonArray(F(1f), F(0f), F(0f)),
        1 => new JsonArray(F(-1f), F(0f), F(0f)),
        2 => new JsonArray(F(0f), F(1f), F(0f)),
        3 => new JsonArray(F(0f), F(-1f), F(0f)),
        4 => new JsonArray(F(1f), F(1f), F(0f)),
        5 => new JsonArray(F(0f), F(0f), F(0f)),
        // Mostly out of the plane: x, y under Vector2's `==` epsilon after normalizing, or just over it.
        6 => new JsonArray(F(r.Pick(0f, 1e-6f, 2e-5f)), F(r.Pick(0f, -3e-6f, 1e-5f)), F(1f)),
        7 => new JsonArray(F(1e-6f), F(0f), F(0f)),
        8 => new JsonArray(F(3e-6f), F(-9e-6f), F(4e-6f)),
        9 => new JsonArray(F(float.NaN), F(1f), F(0f)),
        10 => new JsonArray(F((float)(r.Unit() * 2 - 1)), F((float)(r.Unit() * 2 - 1)), F(r.Pick(0f, 0f, 0.5f))),
        _ => new JsonArray(F(r.Pick(5f, -300f, 1e20f, float.PositiveInfinity)), F(r.Pick((float)(r.Unit() * 2 - 1), float.NegativeInfinity)), F(0f)),
    };

    public static JsonObject Scenario(Rng r, string src)
    {
        var b = new EventsGen.Build();
        int canvas = b.Add(-1, new JsonObject { ["t"] = "Canvas" });
        b.Nodes[canvas]!["rt"] = new JsonObject { ["sizeDelta"] = Floats.Pair(800f, 600f) };
        if (r.Chance(0.9)) EventsGen.System(r, b);
        if (r.Chance(0.2)) EventsGen.System(r, b);
        int holder = b.Add(canvas);
        b.Nodes[holder]!["rt"] = new JsonObject { ["anchoredPosition"] = Floats.Pair(Coordinate(r), Coordinate(r)), ["localScale"] = Scale(r) };
        for (int n = r.Int(3, 7); n > 0; n--)
        {
            string type = r.Pick("Selectable", "Selectable", "Selectable", "Button", "Button", "Toggle", "Slider", "Slider", "Scrollbar", "Scrollbar");
            int node = EventsGen.Selectable(r, b, r.Chance(0.3) ? holder : canvas, type, r.Pick(3, 3, 3, 3, 0, 1, 1, 2, 2, 4, 4));
            b.Nodes[node]!["rt"] = Rect(r);
            var s = b.Selectables[^1];
            var f = b.Fields(s.Node, s.Index);
            if (type is "Slider" or "Scrollbar") f["m_Direction"] = r.Int(0, 3);
            if (type == "Slider")
            {
                if (r.Chance(0.4)) f["m_WholeNumbers"] = true;
                if (r.Chance(0.5)) (f["m_MinValue"], f["m_MaxValue"]) = r.Pick((F(0f), F(10f)), (F(-5f), F(5f)), (F(2f), F(1f)), (F(0f), F(0f)), (F(0f), F(9f)), (F(-4f), F(9f)), (F(0f), F(1.1f)));
                if (r.Chance(0.5)) f["m_Value"] = F((float)(r.Unit() * 4));
            }
            if (type == "Scrollbar")
            {
                if (r.Chance(0.5)) f["m_NumberOfSteps"] = r.Pick(0, 1, 2, 3, 5, 11);
                if (r.Chance(0.5)) f["m_Value"] = F(r.Pick(0f, 1f, 0.5f, 0.95f, (float)r.Unit(), 1.5f, -0.5f));
                if (r.Chance(0.3)) f["m_Size"] = F(r.Pick(0.2f, 1f, (float)r.Unit()));
            }
        }
        EventsGen.Link(r, b);
        Current.Clear();
        foreach (var s in b.Selectables) Current[s.Node] = (JsonObject)b.Fields(s.Node, s.Index)["m_Navigation"]!.DeepClone();
        var steps = new JsonArray();
        // The first step selects something: a move needs a selection to act on.
        var start = r.Pick(b.Selectables.ToArray());
        steps.Add(new JsonObject { ["dt"] = EventsGen.Dt(r), ["ops"] = new JsonArray(new JsonArray(start.Node, -1, "select", 0)) });
        for (int n = r.Int(3, 9); n > 0; n--)
        {
            var step = new JsonObject { ["dt"] = EventsGen.Dt(r) };
            if (r.Chance(0.08)) step["active"] = new JsonArray(new JsonArray(r.Pick(b.Selectables.ToArray()).Node, r.Int(0, 1)));
            if (r.Chance(0.15))
            {
                var c = r.Pick(b.Selectables.ToArray());
                step["enabled"] = new JsonArray(new JsonArray(c.Node, c.Index, r.Int(0, 1)));
            }
            if (r.Chance(0.2))
            {
                int node = r.Chance(0.25) ? holder : r.Pick(b.Selectables.ToArray()).Node;
                var change = node == holder && r.Chance(0.6) ? new JsonObject { ["localScale"] = Scale(r) } : r.Chance(0.7) ? new JsonObject { ["anchoredPosition"] = Floats.Pair(Coordinate(r), Coordinate(r)) } : new JsonObject { ["sizeDelta"] = Floats.Pair((float)r.Int(0, 200), (float)r.Int(0, 100)) };
                step["rt"] = new JsonArray(new JsonArray(node, change));
            }
            var ops = new JsonArray();
            for (int k = r.Pick(1, 1, 2, 2, 3); k > 0; k--)
            {
                var op = Op(r, b);
                ops.Add(op);
                // A rewritten block is asked at once, on every side.
                if ((string?)op[2] != "navigation") continue;
                foreach (string side in new[] { "Left", "Right", "Up", "Down" }) ops.Add(new JsonArray(op[0]!.DeepClone(), op[1]!.DeepClone(), "FindSelectableOn" + side, null));
            }
            step["ops"] = ops;
            steps.Add(step);
        }
        return new JsonObject { ["fn"] = EventsGen.Fn, ["src"] = src, ["pre"] = new JsonObject { ["nodes"] = b.Nodes, ["dt"] = EventsGen.Dt(r) }, ["steps"] = steps };
    }

    /// Each selectable's navigation block as the steps so far left it.
    static readonly Dictionary<int, JsonObject> Current = [];

    static JsonArray Op(Rng r, EventsGen.Build b)
    {
        var s = r.Pick(b.Selectables.ToArray());
        switch (r.Int(0, 19))
        {
            case < 8:
                var move = new JsonArray(r.Pick(0, 1, 2, 3, 0, 1, 2, 3, 4), Floats.Pair((float)r.Int(-1, 1), (float)r.Int(-1, 1)));
                if (b.Systems.Count > 1 && r.Chance(0.3)) move.Add(r.Pick(b.Systems.ToArray()).Node);
                return new JsonArray(r.Chance(0.85) ? -2 : s.Node, -1, r.Chance(0.9) ? "exec:move" : "up:move", move);
            case < 11: return new JsonArray(s.Node, s.Index, "FindSelectable", Direction(r));
            case < 14: return new JsonArray(s.Node, s.Index, r.Pick("FindSelectableOnLeft", "FindSelectableOnRight", "FindSelectableOnUp", "FindSelectableOnDown"), null);
            case < 16: return new JsonArray(r.Chance(0.9) ? s.Node : -1, -1, "select", 0);
            case 16: return new JsonArray(s.Node, s.Index, "interactable", r.Chance(0.5));
            case 17:
                // Half the time the block as it is but for one leaf: `Navigation.Equals` compares all but wrapAround.
                var navigation = EventsGen.Navigation(r, b, r.Pick(0, 3, 1, 2, 4));
                if (r.Chance(0.5))
                {
                    navigation = (JsonObject)Current[s.Node].DeepClone();
                    if (r.Chance(0.35)) navigation["m_WrapAround"] = !navigation["m_WrapAround"]!.GetValue<bool>();
                    else navigation[r.Pick("m_SelectOnUp", "m_SelectOnDown", "m_SelectOnLeft", "m_SelectOnRight")] = EventsGen.Navigation(r, b, 4)["m_SelectOnUp"]!.DeepClone();
                }
                Current[s.Node] = navigation;
                return new JsonArray(s.Node, s.Index, "navigation", navigation.DeepClone());
            case 18 when s.Type is "Slider" or "Scrollbar":
                return r.Chance(0.5) ? new JsonArray(s.Node, s.Index, "direction", r.Int(0, 3)) : new JsonArray(s.Node, s.Index, "value", F((float)(r.Unit() * 1.2)));
            case 19 when s.Type == "Slider":
                return r.Chance(0.5) ? new JsonArray(s.Node, s.Index, "wholeNumbers", r.Chance(0.5)) : new JsonArray(s.Node, s.Index, "maxValue", F(r.Pick(1f, 10f, 0f, -3f)));
            case 19 when s.Type == "Scrollbar":
                return new JsonArray(s.Node, s.Index, "numberOfSteps", r.Pick(0, 1, 2, 4, 11));
            default: return new JsonArray(-2, -1, "exec:move", new JsonArray(r.Int(0, 3), Floats.Pair(0f, 0f)));
        }
    }
}
