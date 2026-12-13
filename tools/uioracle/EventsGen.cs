using System.Text.Json.Nodes;

namespace UiOracle;

/// <summary>
/// `events`: EventSystems (none, one, two; disabled or inactive ones), Selectables of every kind with tinted
/// Images, SelectProbes that log and re-enter, CanvasGroups. Steps select and deselect, send pointer / select /
/// submit handlers through ExecuteEvents, flip interactable / enabled / active, reparent and swap `current`.
/// </summary>
internal static class EventsGen
{
    internal const string Fn = "EventSystem.SetSelectedGameObject";
    internal const string DragFn = "ScrollRect.OnDrag";

    internal static JsonNode F(float v) => Floats.Encode(v);

    internal sealed class Build
    {
        public readonly JsonArray Nodes = [];
        public readonly List<(int Node, int Index, string Type)> Selectables = [];
        public readonly List<(int Node, int Index)> Systems = [], Probes = [], Groups = [], Graphics = [];

        public int Add(int parent, params JsonObject[] components)
        {
            var node = new JsonObject { ["p"] = parent };
            if (components.Length > 0) node["c"] = new JsonArray([.. components]);
            Nodes.Add(node);
            return Nodes.Count - 1;
        }

        public JsonObject Fields(int node, int index) => Nodes[node]!["c"]![index]!["f"]!.AsObject();
    }

    static JsonObject Color(Rng r) => new() { ["r"] = F(r.Pick(0f, 1f, 0.5f)), ["g"] = F(r.Pick(0f, 1f, 0.25f)), ["b"] = F((float)r.Unit()), ["a"] = F(r.Pick(1f, 1f, 0.5f)) };

    static JsonObject Colors(Rng r)
    {
        var block = new JsonObject { ["m_ColorMultiplier"] = F(r.Pick(1f, 1f, 2f)), ["m_FadeDuration"] = F(r.Pick(0.1f, 0.1f, 0f, 0.05f)) };
        foreach (string name in new[] { "m_NormalColor", "m_HighlightedColor", "m_PressedColor", "m_SelectedColor", "m_DisabledColor" }) block[name] = Color(r);
        return block;
    }

    static JsonObject Group(Rng r)
    {
        var set = new JsonObject();
        if (r.Chance(0.4)) set["interactable"] = false;
        if (r.Chance(0.2)) set["ignoreParentGroups"] = true;
        return new JsonObject { ["t"] = "CanvasGroup", ["set"] = set };
    }

    /// `m_Navigation` with every leaf spelled out; explicit targets are any selectable or none.
    internal static JsonObject Navigation(Rng r, Build b, int mode)
    {
        JsonNode Target()
        {
            if (b.Selectables.Count == 0 || r.Chance(0.25)) return -1;
            var to = r.Pick(b.Selectables.ToArray());
            return new JsonArray(to.Node, to.Index);
        }
        var navigation = new JsonObject { ["m_Mode"] = mode, ["m_WrapAround"] = r.Chance(0.4) };
        foreach (string side in new[] { "m_SelectOnUp", "m_SelectOnDown", "m_SelectOnLeft", "m_SelectOnRight" }) navigation[side] = -1;
        if (mode == 4 || r.Chance(0.15))
        {
            foreach (string side in new[] { "m_SelectOnUp", "m_SelectOnDown", "m_SelectOnLeft", "m_SelectOnRight" }) navigation[side] = Target();
        }
        return navigation;
    }

    /// An EventSystem on its own root object.
    internal static void System(Rng r, Build b)
    {
        var f = new JsonObject { ["m_sendNavigationEvents"] = r.Chance(0.5), ["m_DragThreshold"] = r.Pick(10, 10, 0, 25), ["m_FirstSelected"] = -1 };
        var system = new JsonObject { ["t"] = "EventSystem", ["f"] = f };
        if (r.Chance(0.08)) system["enabled"] = false;
        int node = b.Add(-1, system);
        if (r.Chance(0.06)) b.Nodes[node]!["active"] = false;
        b.Systems.Add((node, 0));
    }

    /// A selectable of `type` under `parent`: a SelectProbe before or after it at times, its Image on the object or a child.
    internal static int Selectable(Rng r, Build b, int parent, string type, int mode)
    {
        var f = new JsonObject();
        var selectable = new JsonObject { ["t"] = type, ["f"] = f };
        f["m_Interactable"] = !r.Chance(0.15);
        if (r.Chance(0.3)) f["m_Transition"] = r.Pick(1, 1, 0, 2, 3);
        if (r.Chance(0.6)) f["m_Colors"] = Colors(r);
        if (type == "Toggle") f["m_IsOn"] = r.Chance(0.5);
        if (r.Chance(0.05)) selectable["enabled"] = false;
        var components = new List<JsonObject>();
        bool image = r.Chance(0.6), probe = r.Chance(0.35), first = r.Chance(0.5);
        if (image) components.Add(new JsonObject { ["t"] = "Image" });
        if (probe && first) components.Add(Probe(r));
        components.Add(selectable);
        if (probe && !first) components.Add(Probe(r));
        int node = b.Add(parent, [.. components]);
        int index = components.IndexOf(selectable);
        if (image) b.Graphics.Add((node, 0));
        if (probe) b.Probes.Add((node, first ? index - 1 : index + 1));
        if (!image && r.Chance(0.5))
        {
            int child = b.Add(node, new JsonObject { ["t"] = "Image" });
            b.Graphics.Add((child, 0));
            f["m_TargetGraphic"] = new JsonArray(child, 0);
        }
        else if (!image && b.Graphics.Count > 0 && r.Chance(0.5))
        {
            f["m_TargetGraphic"] = new JsonArray(b.Graphics[0].Node, 0);
        }
        b.Selectables.Add((node, index, type));
        f["m_Navigation"] = mode;
        if (r.Chance(0.05)) b.Nodes[node]!["active"] = false;
        return node;
    }

    static JsonObject Probe(Rng r) => new() { ["t"] = "SelectProbe", ["f"] = new JsonObject { ["OnSelectDo"] = r.Pick(0, 0, 0, 1, 2), ["OnDeselectDo"] = r.Pick(0, 0, 0, 1, 2) } };

    /// After every selectable exists: navigation blocks and probe targets name them.
    internal static void Link(Rng r, Build b)
    {
        foreach (var s in b.Selectables)
        {
            var f = b.Fields(s.Node, s.Index);
            f["m_Navigation"] = Navigation(r, b, f["m_Navigation"]!.GetValue<int>());
        }
        foreach (var p in b.Probes)
        {
            var target = r.Pick(b.Selectables.ToArray());
            b.Fields(p.Node, p.Index)["Target"] = r.Chance(0.9) ? new JsonArray(target.Node, target.Index) : -1;
        }
        foreach (var e in b.Systems) b.Fields(e.Node, e.Index)["m_FirstSelected"] = r.Chance(0.5) ? r.Int(0, b.Nodes.Count - 1) : -1;
    }

    internal static JsonNode Dt(Rng r) => F(r.Pick(1f / 60f, 1f / 60f, 1f / 144f, 0.05f, 0.2f, 0f));

    public static JsonObject Scenario(Rng r, string src)
    {
        var b = new Build();
        int canvas = r.Chance(0.25) ? b.Add(-1, new JsonObject { ["t"] = "Canvas" }, Group(r)) : b.Add(-1, new JsonObject { ["t"] = "Canvas" });
        if (b.Nodes[canvas]!["c"]!.AsArray().Count > 1) b.Groups.Add((canvas, 1));
        for (int n = r.Pick(1, 1, 1, 1, 1, 1, 2, 2, 0); n > 0; n--) System(r, b);
        var holders = new List<int> { canvas };
        for (int n = r.Int(0, 2); n > 0; n--)
        {
            int holder = b.Add(r.Pick(holders.ToArray()), Group(r));
            b.Groups.Add((holder, 0));
            holders.Add(holder);
        }
        // At times under another selectable: ExecuteHierarchy then has two takers on the way up.
        for (int n = r.Int(2, 4); n > 0; n--) Selectable(r, b, b.Selectables.Count > 0 && r.Chance(0.15) ? b.Selectables[^1].Node : r.Pick(holders.ToArray()), r.Pick("Selectable", "Selectable", "Button", "Button", "Toggle", "Slider", "Scrollbar"), r.Pick(3, 3, 3, 0, 0, 1, 2, 4));
        if (r.Chance(0.5))
        {
            int plain = b.Add(canvas, new JsonObject { ["t"] = "SelectProbe", ["f"] = new JsonObject { ["OnSelectDo"] = r.Pick(0, 1, 2), ["OnDeselectDo"] = r.Pick(0, 1, 2) } });
            b.Probes.Add((plain, 0));
        }
        Link(r, b);
        var steps = new JsonArray();
        for (int n = r.Int(3, 8); n > 0; n--)
        {
            var step = new JsonObject { ["dt"] = Dt(r) };
            if (r.Chance(0.1)) step["active"] = new JsonArray(new JsonArray(r.Int(0, b.Nodes.Count - 1), r.Int(0, 1)));
            if (r.Chance(0.15))
            {
                var c = r.Pick(b.Selectables.Select(s => (s.Node, s.Index)).Concat(b.Systems).Concat(b.Probes).Concat(b.Groups).ToArray());
                step["enabled"] = new JsonArray(new JsonArray(c.Node, c.Index, r.Int(0, 1)));
            }
            if (r.Chance(0.06)) step["parent"] = new JsonArray(new JsonArray(r.Pick(b.Selectables.ToArray()).Node, r.Pick(holders.ToArray())));
            var ops = new JsonArray();
            for (int k = r.Pick(1, 1, 1, 2, 2, 3); k > 0; k--) ops.Add(Op(r, b));
            step["ops"] = ops;
            steps.Add(step);
        }
        return new JsonObject { ["fn"] = Fn, ["src"] = src, ["pre"] = new JsonObject { ["nodes"] = b.Nodes, ["dt"] = Dt(r) }, ["steps"] = steps };
    }

    static JsonArray Op(Rng r, Build b)
    {
        var s = r.Pick(b.Selectables.ToArray());
        // Mostly a selectable's object; any node, the selection or none at times.
        int node = r.Int(0, 9) switch { < 6 => s.Node, < 8 => r.Int(0, b.Nodes.Count - 1), 8 => -2, _ => -1 };
        switch (r.Int(0, 19))
        {
            case < 6: return new JsonArray(node, -1, "select", 0);
            case < 8: return new JsonArray(s.Node, s.Index, "Select", null);
            case < 14:
                string handler = r.Pick("pointerDown", "pointerDown", "pointerDown", "pointerUp", "pointerUp", "pointerEnter", "pointerExit", "select", "deselect", "submit", "pointerClick");
                bool pointer = handler.StartsWith("pointer");
                return new JsonArray(node, -1, (r.Chance(0.25) ? "up:" : "exec:") + handler, pointer ? r.Pick(0, 0, 0, 0, 1, 2) : 0);
            case < 16: return new JsonArray(s.Node, s.Index, "interactable", r.Chance(0.5));
            case 16 when b.Groups.Count > 0:
                var g = r.Pick(b.Groups.ToArray());
                return new JsonArray(g.Node, g.Index, r.Pick("interactable", "interactable", "ignoreParentGroups"), r.Chance(0.5));
            case 17 when b.Systems.Count > 0:
                var e = r.Pick(b.Systems.ToArray());
                return new JsonArray(e.Node, e.Index, "current", 0);
            case 18: return new JsonArray(s.Node, s.Index, "navigation", Navigation(r, b, r.Pick(0, 3, 3, 1, 2, 4)));
            default: return new JsonArray(node, -1, "select", 0);
        }
    }
}
