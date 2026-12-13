using System.Text.Json.Nodes;

namespace UiOracle;

/// <summary>
/// `drag`: pointer handlers with screen positions. Half the scenarios are a ScrollGen scene (so every ScrollRect
/// shape) with drag gestures, wheel events and scrollbar presses added, at times a second ScrollRect listening
/// on the first one's scrollbar; the rest are a Slider or a Scrollbar of known geometry, pressed on and off its
/// handle, dragged, released, resized and switched off while the click-repeat routine waits.
/// </summary>
internal static class DragGen
{
    static JsonNode F(float v) => Floats.Encode(v);

    static int Add(JsonArray nodes, int parent, JsonObject? rt, params JsonObject[] components)
    {
        var node = new JsonObject { ["p"] = parent };
        if (rt is not null) node["rt"] = rt;
        if (components.Length > 0) node["c"] = new JsonArray([.. components]);
        nodes.Add(node);
        return nodes.Count - 1;
    }

    static JsonObject Stretch(float w = 0, float h = 0) => new() { ["anchorMin"] = Floats.Pair(0, 0), ["anchorMax"] = Floats.Pair(1, 1), ["sizeDelta"] = Floats.Pair(w, h) };

    static void EventSystem(Rng r, JsonArray nodes)
    {
        if (r.Chance(0.75)) Add(nodes, -1, null, new JsonObject { ["t"] = "EventSystem", ["f"] = new JsonObject { ["m_sendNavigationEvents"] = true, ["m_DragThreshold"] = 10, ["m_FirstSelected"] = -1 } });
    }

    /// A pointer: where it is, where it went down, and the displays of both.
    sealed class Pointer(Rng r, float[] area)
    {
        public JsonArray Press = Floats.Pair(0, 0);
        JsonArray _position = Floats.Pair(0, 0);
        float _x, _y;

        public JsonArray Point()
        {
            if (r.Chance(0.04)) return Floats.Pair(r.Pick(float.NaN, float.PositiveInfinity, 1e30f, -1e30f, 0f), r.Pick(0f, float.NaN, float.NegativeInfinity, 5f));
            double grow = r.Chance(0.2) ? 0.4 : 0.02;
            _x = (float)(area[0] + (area[2] - area[0]) * (r.Unit() * (1 + 2 * grow) - grow));
            _y = (float)(area[1] + (area[3] - area[1]) * (r.Unit() * (1 + 2 * grow) - grow));
            return Floats.Pair(_x, _y);
        }

        /// A drag step from the last point.
        public JsonArray Moved()
        {
            _x += (float)(r.Unit() * 240 - 120) * r.Pick(1f, 1f, 0.1f, 4f);
            _y += (float)(r.Unit() * 240 - 120) * r.Pick(1f, 1f, 0.1f, 4f);
            return Floats.Pair(_x, _y);
        }

        public JsonObject Data(bool down, bool moved = false)
        {
            _position = moved ? Moved() : Point();
            if (down) Press = (JsonArray)_position.DeepClone();
            var data = new JsonObject { ["b"] = r.Pick(0, 0, 0, 0, 0, 0, 0, 1, 2), ["pos"] = _position.DeepClone(), ["press"] = Press.DeepClone() };
            if (r.Chance(0.06)) data["display"] = r.Pick(1, 1, 2);
            if (r.Chance(0.06)) data["pressDisplay"] = r.Pick(1, 1, 2);
            return data;
        }
    }

    static JsonArray Event(Rng r, int node, string handler, JsonObject data) => new(node, -1, (r.Chance(0.15) ? "up:" : "exec:") + handler, data);

    public static JsonObject Scenario(Rng r, string src) => r.Int(0, 3) switch
    {
        < 2 => Scroll(r, src),
        2 => Control(r, src, "Slider"),
        _ => Control(r, src, "Scrollbar"),
    };

    static List<int> With(JsonArray nodes, string type) =>
        Enumerable.Range(0, nodes.Count).Where(n => nodes[n]!["c"] is JsonArray c && c.Any(x => (string?)x!["t"] == type)).ToList();

    static JsonObject Scroll(Rng r, string src)
    {
        var scenario = ScrollGen.Scenario(r, src);
        scenario["fn"] = EventsGen.DragFn;
        var nodes = scenario["pre"]!["nodes"]!.AsArray();
        int scroll = With(nodes, "ScrollRect")[0];
        var bars = With(nodes, "Scrollbar");
        var targets = new List<int> { scroll };
        var first = nodes[scroll]!["c"]![0]!["f"]!.AsObject();
        // More listeners on the first one's scrollbar, at times moving its content too: the listener order and the rebuild queue show.
        for (int n = bars.Count > 0 && r.Chance(0.4) ? r.Pick(1, 1, 2) : 0; n > 0; n--)
        {
            int bar = r.Pick(bars.ToArray());
            string field = first["m_HorizontalScrollbar"] is JsonArray h && h[0]!.GetValue<int>() == bar ? "m_HorizontalScrollbar" : "m_VerticalScrollbar";
            var f = new JsonObject { [r.Chance(0.8) ? field : r.Pick("m_HorizontalScrollbar", "m_VerticalScrollbar")] = new JsonArray(bar, 0), ["m_MovementType"] = r.Int(0, 2) };
            int extra = Add(nodes, 0, new JsonObject { ["sizeDelta"] = Floats.Pair(r.Pick(300f, 220f), r.Pick(200f, 140f)), ["anchoredPosition"] = Floats.Pair(r.Pick(0f, 150f), -80) }, new JsonObject { ["t"] = "ScrollRect", ["f"] = f });
            int shared = first["m_Content"]?.GetValueKind() == System.Text.Json.JsonValueKind.Number ? first["m_Content"]!.GetValue<int>() : -1;
            f["m_Content"] = shared > 0 && r.Chance(0.5) ? shared : Add(nodes, extra, new JsonObject { ["sizeDelta"] = Floats.Pair(r.Pick(600f, 250f), r.Pick(500f, 150f)) });
            targets.Add(extra);
        }
        EventSystem(r, nodes);
        var pointer = new Pointer(r, [-450, -350, 450, 350]);
        bool dragging = false;
        foreach (var step in scenario["steps"]!.AsArray())
        {
            if (step!["dt"] is null) step["dt"] = EventsGen.Dt(r);
            if (targets.Count > 1 && step["enabled"] is null && r.Chance(0.2)) step["enabled"] = new JsonArray(new JsonArray(r.Pick(targets.ToArray()), 0, r.Int(0, 1)));
            var ops = step["ops"] as JsonArray ?? [];
            for (int n = 0; n < ops.Count; n++)
            {
                if ((string?)ops[n]![2] == "OnScroll") ops[n] = Event(r, scroll, "scroll", new JsonObject { ["scroll"] = ops[n]![3]!.DeepClone() });
            }
            int at = r.Pick(targets.ToArray());
            for (int n = r.Pick(0, 1, 1, 1, 2, 2); n > 0; n--)
            {
                int roll = r.Int(0, 19);
                if (bars.Count > 0 && roll >= 16)
                {
                    string handler = r.Pick("pointerDown", "pointerDown", "beginDrag", "drag", "drag", "pointerUp");
                    ops.Add(Event(r, r.Pick(bars.ToArray()), handler, pointer.Data(handler is "pointerDown" or "beginDrag")));
                }
                else if (!dragging && roll < 10)
                {
                    ops.Add(Event(r, at, "initializePotentialDrag", pointer.Data(true)));
                    ops.Add(Event(r, at, "beginDrag", pointer.Data(false, moved: true)));
                    dragging = true;
                }
                else if (roll < 12) ops.Add(Event(r, at, "drag", pointer.Data(false, moved: !r.Chance(0.1))));
                else if (roll < 14)
                {
                    ops.Add(Event(r, at, "endDrag", pointer.Data(false, moved: true)));
                    dragging = false;
                }
                else ops.Add(Event(r, at, r.Pick("scroll", "beginDrag", "initializePotentialDrag"), new JsonObject { ["b"] = r.Pick(0, 0, 1), ["pos"] = pointer.Point(), ["scroll"] = Floats.Pair(r.Pick(0f, 1f, -1f), r.Pick(1f, -1f, 3f)) }));
            }
            if (ops.Count > 0) step["ops"] = ops;
        }
        var steps = scenario["steps"]!.AsArray();
        if (targets.Count > 2 && steps.Count > 1 && r.Chance(0.4))
        {
            // All off, then all on and the first off again: it leaves the rebuild queue from the front.
            int at = r.Int(0, steps.Count - 2);
            steps[at]!["enabled"] = new JsonArray([.. targets.Select(t => new JsonArray(t, 0, 0))]);
            steps[at + 1]!["enabled"] = new JsonArray([.. targets.Select(t => new JsonArray(t, 0, 1)), new JsonArray(targets[0], 0, 0)]);
        }
        return scenario;
    }

    /// A Slider or a Scrollbar centred at a known place under an 800 x 600 root, so that presses can aim at it.
    static JsonObject Control(Rng r, string src, string type)
    {
        var nodes = new JsonArray { new JsonObject { ["p"] = -1, ["rt"] = new JsonObject { ["sizeDelta"] = Floats.Pair(800, 600) } } };
        int direction = r.Int(0, 3);
        bool along = r.Chance(0.9) ? direction < 2 : direction >= 2;
        float w = along ? r.Pick(160f, 300f, 97f) : 20f, h = along ? 20f : r.Pick(160f, 300f, 97f);
        float x = r.Pick(0f, -120f, 85.5f), y = r.Pick(0f, 60f, -110.25f);
        var rt = new JsonObject { ["sizeDelta"] = Floats.Pair(w, h), ["anchoredPosition"] = Floats.Pair(x, y) };
        float scale = r.Chance(0.15) ? r.Pick(0.5f, 2f, 1.25f) : 1f;
        if (scale != 1f) rt["localScale"] = Floats.Pair(scale, scale);
        var f = new JsonObject { ["m_Direction"] = direction };
        if (r.Chance(0.3)) f["m_Interactable"] = !r.Chance(0.35);
        if (r.Chance(0.3)) f["m_Navigation"] = new JsonObject { ["m_Mode"] = r.Pick(0, 3, 1), ["m_WrapAround"] = false, ["m_SelectOnUp"] = -1, ["m_SelectOnDown"] = -1, ["m_SelectOnLeft"] = -1, ["m_SelectOnRight"] = -1 };
        int holder = r.Chance(0.2) ? Add(nodes, 0, Stretch()) : 0;
        int control = Add(nodes, holder, rt, new JsonObject { ["t"] = type, ["f"] = f });
        var parts = new List<int> { control };
        if (type == "Slider")
        {
            var (min, max) = r.Pick((0f, 1f), (0f, 1f), (0f, 100f), (-50f, 50f), (10f, 0f), (5f, 5f));
            f["m_MinValue"] = F(min);
            f["m_MaxValue"] = F(max);
            f["m_WholeNumbers"] = r.Chance(0.25);
            f["m_Value"] = F(min + (max - min) * (float)r.Unit());
            if (r.Chance(0.85)) f["m_FillRect"] = Add(nodes, r.Chance(0.8) ? Add(nodes, control, Stretch(r.Pick(0f, -10f), 0)) : control, Stretch());
            // Its own rect (the DLL drops that) or the parentless root (kept, with no container to slide in).
            if (r.Chance(0.08)) f["m_HandleRect"] = r.Pick(control, 0, 0);
            else if (r.Chance(0.85))
            {
                int area = r.Chance(0.85) ? Add(nodes, control, Stretch(along ? -20 : 0, along ? 0 : -20)) : control;
                int handle = Add(nodes, area, Stretch(along ? 20 : 0, along ? 0 : 20));
                f["m_HandleRect"] = handle;
                parts.Add(handle);
            }
        }
        else
        {
            f["m_Value"] = F(r.Pick(0f, 1f, (float)r.Unit()));
            f["m_Size"] = F(r.Pick(0.2f, 0.2f, 0.5f, 1f, 0f, (float)r.Unit()));
            if (r.Chance(0.2)) f["m_NumberOfSteps"] = r.Pick(2, 3, 11);
            if (r.Chance(0.92))
            {
                var grip = Stretch();
                if (r.Chance(0.3)) grip["pivot"] = Floats.Pair(r.Pick(0f, 1f, 0.25f), r.Pick(0f, 1f, 0.75f));
                int handle = Add(nodes, r.Chance(0.7) ? Add(nodes, control, Stretch(r.Pick(0f, -20f), r.Pick(0f, -20f))) : control, grip);
                f["m_HandleRect"] = handle;
                parts.Add(handle);
                // A grip that sticks out of the handle: HandleContainsScreenPoint asks the children too.
                if (r.Chance(0.4)) parts.Add(Add(nodes, handle, new JsonObject { ["sizeDelta"] = Floats.Pair(36, 36), ["anchoredPosition"] = Floats.Pair(r.Pick(0f, 14f), r.Pick(0f, -14f)) }));
            }
        }
        EventSystem(r, nodes);
        var pointer = new Pointer(r, [x - w * scale / 2, y - h * scale / 2, x + w * scale / 2, y + h * scale / 2]);
        var steps = new JsonArray();
        for (int n = r.Int(3, 8); n > 0; n--)
        {
            var step = new JsonObject { ["dt"] = EventsGen.Dt(r) };
            if (r.Chance(0.12)) step["rt"] = new JsonArray(new JsonArray(control, new JsonObject { ["sizeDelta"] = Floats.Pair(w * r.Pick(1f, 0.5f, 0f), h * r.Pick(1f, 1f, 2f)) }));
            if (r.Chance(0.1)) step["active"] = new JsonArray(new JsonArray(r.Pick(control, control, holder, r.Pick(parts.ToArray())), r.Int(0, 1)));
            if (r.Chance(0.1)) step["enabled"] = new JsonArray(new JsonArray(control, 0, r.Int(0, 1)));
            var ops = new JsonArray();
            for (int k = r.Pick(0, 1, 1, 1, 2, 2, 3); k > 0; k--) ops.Add(Op(r, type, control, parts, pointer));
            if (ops.Count > 0) step["ops"] = ops;
            steps.Add(step);
        }
        return new JsonObject { ["fn"] = EventsGen.DragFn, ["src"] = src, ["pre"] = new JsonObject { ["nodes"] = nodes, ["dt"] = EventsGen.Dt(r) }, ["steps"] = steps };
    }

    static JsonArray Op(Rng r, string type, int control, List<int> parts, Pointer pointer)
    {
        int roll = r.Int(0, 19);
        if (roll < 15)
        {
            string handler = type == "Slider"
                ? r.Pick("pointerDown", "pointerDown", "pointerDown", "drag", "drag", "drag", "drag", "pointerUp", "pointerUp", "initializePotentialDrag", "beginDrag")
                : r.Pick("pointerDown", "pointerDown", "pointerDown", "beginDrag", "beginDrag", "drag", "drag", "drag", "drag", "pointerUp", "pointerUp", "initializePotentialDrag", "endDrag");
            bool down = handler is "pointerDown" or "beginDrag";
            // On a part, `up:` bubbles to the control and `exec:` finds no handler.
            return Event(r, r.Chance(0.85) ? control : r.Pick(parts.ToArray()), handler, pointer.Data(down, moved: handler == "drag" && r.Chance(0.6)));
        }
        var (member, arg) = (type, roll) switch
        {
            (_, 15) => ("interactable", (JsonNode)r.Chance(0.6)),
            (_, 16) => ("direction", r.Int(0, 3)),
            ("Slider", 17) => ("wholeNumbers", r.Chance(0.5)),
            ("Slider", _) => (r.Pick("value", "normalizedValue"), F((float)r.Unit())),
            (_, 17) => ("size", F(r.Pick(0.2f, 1f, 0f, (float)r.Unit()))),
            (_, 18) => ("numberOfSteps", r.Pick(0, 2, 3, 11)),
            _ => ("value", F((float)r.Unit())),
        };
        return new JsonArray(control, 0, member, arg);
    }
}
