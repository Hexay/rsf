using System.Text.Json.Nodes;

namespace UiOracle;

/// <summary>
/// Selectables (plain and Button) with an Image as target graphic, under a Canvas and up to three nested
/// CanvasGroups. Steps are frames with a `dt`: pointer / select / submit handlers, property writes, CanvasGroup
/// flips, direct cross-fades, reparenting and enable / active flips.
/// </summary>
internal static class SelectGen
{
    static JsonNode F(float v) => Floats.Encode(v);

    static JsonObject Color(Rng r)
    {
        float C() => r.Pick(0f, 1f, 1f, 0.5f, (float)r.Unit(), (float)r.Unit(), 200f / 255f, 2f);
        return new JsonObject { ["r"] = F(C()), ["g"] = F(C()), ["b"] = F(C()), ["a"] = F(C()) };
    }

    static float Duration(Rng r) => r.Pick(0.1f, 0.1f, 0f, 0.05f, 1f / 60f, (float)(r.Unit() * 0.3), -1f, float.NaN);

    static JsonObject Colors(Rng r)
    {
        var block = new JsonObject { ["m_ColorMultiplier"] = F(r.Pick(1f, 1f, 1f, 2f, 0.5f, (float)(r.Unit() * 5), float.PositiveInfinity)), ["m_FadeDuration"] = F(Duration(r)) };
        foreach (string name in new[] { "m_NormalColor", "m_HighlightedColor", "m_PressedColor", "m_SelectedColor", "m_DisabledColor" }) block[name] = Color(r);
        return block;
    }

    /// The block a `colors` write sends: mostly a new one, else the current one again, exactly or moved by less than `Color ==` sees, or with one member changed.
    static JsonObject Rewrite(Rng r, JsonObject? current)
    {
        if (current is null || r.Chance(0.45)) return Colors(r);
        var block = (JsonObject)current.DeepClone();
        string name = r.Pick("m_NormalColor", "m_HighlightedColor", "m_PressedColor", "m_SelectedColor", "m_DisabledColor");
        switch (r.Int(0, 5))
        {
            case 0: break;
            case 1:
                string channel = r.Pick("r", "g", "b", "a");
                block[name]![channel] = F(Floats.Decode(System.Text.Json.JsonSerializer.SerializeToElement(block[name]![channel])) + 1e-6f);
                break;
            case 2: block[name] = Color(r); break;
            case 3: block["m_ColorMultiplier"] = F((float)(r.Unit() * 3)); break;
            case 4: block["m_FadeDuration"] = F((float)(r.Unit() * 0.3)); break;
            default: block[name]!["a"] = F(r.Pick(0f, 0.25f)); break;
        }
        return block;
    }

    static JsonObject Group(Rng r)
    {
        var set = new JsonObject();
        if (r.Chance(0.4)) set["interactable"] = false;
        if (r.Chance(0.25)) set["ignoreParentGroups"] = true;
        var group = new JsonObject { ["t"] = "CanvasGroup", ["set"] = set };
        if (r.Chance(0.25)) group["enabled"] = false;
        return group;
    }

    static int Add(JsonArray nodes, int parent, params JsonObject[] components)
    {
        var node = new JsonObject { ["p"] = parent };
        if (components.Length > 0) node["c"] = new JsonArray([.. components]);
        nodes.Add(node);
        return nodes.Count - 1;
    }

    public static JsonObject Scenario(Rng r, string src) => Build(r, src, false);

    /// `selval`: the controls deriving from Selectable (Toggle with its graphic, Slider, Scrollbar) in its place.
    public static JsonObject Values(Rng r, string src) => Build(r, src, true);

    static JsonObject Build(Rng r, string src, bool values)
    {
        var nodes = new JsonArray();
        var groups = new List<(int Node, int Index)>();
        var holders = new List<int>();
        int at = r.Chance(0.3) ? Add(nodes, -1, new JsonObject { ["t"] = "Canvas" }, Group(r)) : Add(nodes, -1, new JsonObject { ["t"] = "Canvas" });
        if (nodes[at]!["c"]!.AsArray().Count > 1) groups.Add((at, 1));
        holders.Add(at);
        for (int n = r.Int(0, 3); n > 0; n--)
        {
            bool grouped = r.Chance(0.7);
            at = grouped ? Add(nodes, r.Chance(0.8) ? at : 0, Group(r)) : Add(nodes, r.Chance(0.8) ? at : 0);
            if (grouped) groups.Add((at, 0));
            holders.Add(at);
            if (r.Chance(0.06)) nodes[at]!["active"] = false;
        }
        var selectables = new List<(int Node, int Index, string Type)>();
        var blocks = new Dictionary<int, JsonObject>();
        var graphics = new List<(int Node, int Index)>();
        for (int n = r.Int(1, 3); n > 0; n--)
        {
            string button = r.Chance(0.4) ? "Button" : "Selectable";
            if (values) button = r.Pick("Toggle", "Toggle", "Slider", "Scrollbar");
            var f = new JsonObject();
            var selectable = new JsonObject { ["t"] = button, ["f"] = f };
            // The last one spells its defaults out (no extra draw): `cover` wants every value written once.
            if (r.Chance(0.2)) f["m_Interactable"] = false;
            else if (n == 1) f["m_Interactable"] = true;
            if (r.Chance(0.2)) f["m_Transition"] = r.Pick(0, 0, 2, 3);
            else if (n == 1) f["m_Transition"] = 1;
            if (r.Chance(0.6)) f["m_Colors"] = Colors(r);
            if (f["m_Colors"] is JsonObject given) blocks[selectables.Count] = given;
            if (r.Chance(0.05)) selectable["enabled"] = false;
            int holder = r.Pick(holders.ToArray());
            int node;
            switch (r.Int(0, 9))
            {
                case < 5:
                    node = Add(nodes, holder, new JsonObject { ["t"] = "Image" }, selectable);
                    graphics.Add((node, 0));
                    selectables.Add((node, 1, button));
                    // Half through Awake's GetComponent, half through the serialized reference.
                    if (r.Chance(0.5)) f["m_TargetGraphic"] = new JsonArray(node, 0);
                    break;
                case < 8:
                    node = Add(nodes, holder, selectable);
                    selectables.Add((node, 0, button));
                    int child = Add(nodes, r.Chance(0.8) ? node : holder, new JsonObject { ["t"] = "Image" });
                    graphics.Add((child, 0));
                    f["m_TargetGraphic"] = new JsonArray(child, 0);
                    if (r.Chance(0.1)) nodes[child]!["active"] = false;
                    break;
                case 8 when graphics.Count > 0:
                    node = Add(nodes, holder, selectable);
                    selectables.Add((node, 0, button));
                    var shared = r.Pick(graphics.ToArray());
                    f["m_TargetGraphic"] = new JsonArray(shared.Node, shared.Index);
                    break;
                default:
                    node = Add(nodes, holder, selectable);
                    selectables.Add((node, 0, button));
                    break;
            }
            if (button == "Toggle")
            {
                f["m_IsOn"] = r.Chance(0.5);
                f["toggleTransition"] = r.Int(0, 1);
                // Its own check mark, or a graphic something else tints or fades too.
                if (r.Chance(0.6) || graphics.Count == 0) graphics.Add((Add(nodes, node, new JsonObject { ["t"] = "Image" }), 0));
                if (r.Chance(0.8)) f["graphic"] = new JsonArray(r.Chance(0.7) ? graphics[^1].Node : r.Pick(graphics.ToArray()).Node, 0);
            }
            if (r.Chance(0.05)) nodes[node]!["active"] = false;
            // A CanvasGroup on the Selectable's own object, after it so that the indices above hold.
            if (r.Chance(0.15))
            {
                var own = nodes[node]!["c"]!.AsArray();
                own.Add(Group(r));
                groups.Add((node, own.Count - 1));
            }
        }
        var pre = new JsonObject { ["nodes"] = nodes, ["dt"] = Dt(r) };
        var steps = new JsonArray();
        for (int n = r.Int(2, 8); n > 0; n--)
        {
            var step = new JsonObject { ["dt"] = Dt(r) };
            if (r.Chance(0.1)) step["active"] = new JsonArray(new JsonArray(r.Int(0, nodes.Count - 1), r.Int(0, 1)));
            if (r.Chance(0.1))
            {
                var c = r.Chance(0.5) || groups.Count == 0 ? r.Pick(selectables.Select(s => (s.Node, s.Index)).Concat(graphics).ToArray()) : r.Pick(groups.ToArray());
                step["enabled"] = new JsonArray(new JsonArray(c.Node, c.Index, r.Int(0, 1)));
            }
            // A selectable (a leaf of the holder tree) under another holder: no cycle possible.
            if (r.Chance(0.08)) step["parent"] = new JsonArray(new JsonArray(r.Pick(selectables.ToArray()).Node, r.Pick(holders.ToArray())));
            var ops = new JsonArray();
            for (int k = r.Pick(0, 1, 1, 1, 2, 3); k > 0; k--)
            {
                int kind = r.Int(0, 19);
                if (kind < 3 && groups.Count > 0)
                {
                    var g = r.Pick(groups.ToArray());
                    ops.Add(new JsonArray(g.Node, g.Index, r.Pick("interactable", "interactable", "ignoreParentGroups"), r.Chance(0.5)));
                }
                else if (kind < 5 && graphics.Count > 0)
                {
                    var g = r.Pick(graphics.ToArray());
                    if (r.Chance(0.7)) ops.Add(new JsonArray(g.Node, g.Index, "CrossFadeColor", new JsonArray(Color(r), F(Duration(r)), r.Chance(0.8), r.Chance(0.8))));
                    else ops.Add(new JsonArray(g.Node, g.Index, "CrossFadeAlpha", new JsonArray(F(r.Pick(0f, 1f, (float)r.Unit())), F(Duration(r)))));
                }
                else
                {
                    int which = r.Int(0, selectables.Count - 1);
                    var s = selectables[which];
                    if (s.Type == "Toggle" && r.Chance(0.3))
                    {
                        ops.Add(r.Int(0, 2) switch
                        {
                            0 => new JsonArray(s.Node, s.Index, "OnSubmit", 0),
                            1 => new JsonArray(s.Node, s.Index, "OnPointerClick", r.Pick(0, 0, 0, 1)),
                            _ => new JsonArray(s.Node, s.Index, "isOn", r.Chance(0.5)),
                        });
                        continue;
                    }
                    var (member, arg) = r.Int(0, 17) switch
                    {
                        0 or 1 => ("OnPointerEnter", (JsonNode)0),
                        2 or 3 => ("OnPointerExit", 0),
                        4 or 5 => ("OnPointerDown", r.Pick(0, 0, 0, 0, 1)),
                        6 or 7 => ("OnPointerUp", r.Pick(0, 0, 0, 0, 1)),
                        8 => ("OnSelect", 0),
                        9 => ("OnDeselect", 0),
                        10 or 11 => ("interactable", r.Chance(0.5)),
                        12 or 15 => ("colors", blocks[which] = Rewrite(r, blocks.GetValueOrDefault(which))),
                        13 => ("transition", r.Pick(1, 1, 0, 2, 3)),
                        14 => ("targetGraphic", graphics.Count > 0 && r.Chance(0.8) ? new JsonArray(r.Pick(graphics.ToArray()).Node, 0) : -1),
                        _ when s.Type == "Button" => (r.Pick("OnSubmit", "OnPointerClick"), r.Pick(0, 0, 0, 1)),
                        _ => ("OnPointerDown", 0),
                    };
                    // Scrollbar.OnPointerDown starts its click-repeat coroutine (WaitForEndOfFrame, a screen-point test): `events` kind.
                    if (s.Type == "Scrollbar" && member == "OnPointerDown") member = "OnPointerUp";
                    ops.Add(new JsonArray(s.Node, s.Index, member, arg));
                }
            }
            if (ops.Count > 0) step["ops"] = ops;
            steps.Add(step);
        }
        return new JsonObject { ["fn"] = "Selectable.DoStateTransition", ["src"] = src, ["pre"] = pre, ["steps"] = steps };
    }

    static JsonNode Dt(Rng r) => F(r.Int(0, 19) switch
    {
        < 8 => 1f / 60f,
        < 11 => 1f / 144f,
        < 14 => 0.05f,
        14 => 0f,
        15 => 1f,
        16 => r.Pick(-0.01f, float.NaN),
        _ => (float)(r.Unit() * 0.08),
    });
}
