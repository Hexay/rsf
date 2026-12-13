using System.Text.Json.Nodes;

namespace UiOracle;

/// <summary>
/// Sliders, scrollbars and toggle groups under one root, then steps of property writes and calls (`ops`),
/// resizes and enable / active flips. A RectTransform field holds a node index, a component field [node, index].
/// No graphics (`m_TargetGraphic`, `Toggle.graphic` belong to the graphic kinds) but the fill Images of `Fill`.
/// </summary>
internal static class ControlGen
{
    static float Px(Rng r, float max) => FlexGen.Px(r, max);

    public static JsonObject Scenario(Rng r, string src)
    {
        var nodes = new JsonArray { new JsonObject { ["p"] = -1, ["rt"] = new JsonObject { ["sizeDelta"] = Floats.Pair(Px(r, 800), Px(r, 600)) } } };
        var controls = new List<(int Node, string Type)>();
        for (int n = r.Int(1, 3); n > 0; n--)
        {
            switch (r.Int(0, 9))
            {
                case < 4: Slider(r, nodes, controls); break;
                case < 7: Scrollbar(r, nodes, controls); break;
                default: Toggles(r, nodes, controls); break;
            }
        }
        var steps = new JsonArray();
        for (int n = r.Int(1, 4); n > 0; n--) steps.Add(Step(r, nodes, controls));
        return new JsonObject { ["fn"] = "Slider.Set", ["src"] = src, ["pre"] = new JsonObject { ["nodes"] = nodes }, ["steps"] = steps };
    }

    /// Sliders whose fill rect carries an Image, Filled most of the time: the value then goes to `fillAmount` and the anchors stay full.
    public static JsonObject Fill(Rng r, string src)
    {
        var nodes = new JsonArray { new JsonObject { ["p"] = -1, ["rt"] = new JsonObject { ["sizeDelta"] = Floats.Pair(Px(r, 800), Px(r, 600)) } } };
        var controls = new List<(int Node, string Type)>();
        var images = new List<int>();
        for (int n = r.Int(1, 2); n > 0; n--)
        {
            Slider(r, nodes, controls);
            int slider = controls[^1].Node;
            var image = new JsonObject { ["t"] = "Image", ["f"] = new JsonObject { ["m_Type"] = r.Pick(3, 3, 3, 0, 1), ["m_FillAmount"] = Floats.Encode((float)r.Unit()) } };
            images.Add(Add(nodes, r.Chance(0.3) ? slider : Add(nodes, slider, r), r, image));
            nodes[slider]!["c"]![0]!["f"]!["m_FillRect"] = images[^1];
        }
        var steps = new JsonArray();
        for (int n = r.Int(1, 4); n > 0; n--)
        {
            var step = Step(r, nodes, controls);
            if (r.Chance(0.4))
            {
                if (step["ops"] is not JsonArray ops) step["ops"] = ops = [];
                int image = r.Pick(images.ToArray());
                ops.Insert(r.Int(0, ops.Count), r.Chance(0.6) ? new JsonArray(image, 0, "type", r.Pick(3, 3, 0, 2)) : new JsonArray(image, 0, "fillAmount", Floats.Encode((float)r.Unit())));
            }
            steps.Add(step);
        }
        return new JsonObject { ["fn"] = "Slider.Set", ["src"] = src, ["pre"] = new JsonObject { ["nodes"] = nodes }, ["steps"] = steps };
    }

    static int Add(JsonArray nodes, int parent, Rng r, JsonObject? component = null)
    {
        var rt = new JsonObject();
        if (r.Chance(0.7)) rt["sizeDelta"] = Floats.Pair(Px(r, 300), Px(r, 100));
        if (r.Chance(0.4))
        {
            rt["anchorMin"] = Floats.Pair(r.Pick(0f, 0f, 0.25f, (float)r.Unit()), r.Pick(0f, 0f, 0.25f, (float)r.Unit()));
            rt["anchorMax"] = Floats.Pair(r.Pick(1f, 1f, 0.75f, (float)r.Unit()), r.Pick(1f, 1f, 0.75f, (float)r.Unit()));
        }
        if (r.Chance(0.2)) rt["pivot"] = Floats.Pair((float)r.Unit(), (float)r.Unit());
        var node = new JsonObject { ["p"] = parent, ["rt"] = rt };
        if (component is not null) node["c"] = new JsonArray { component };
        if (r.Chance(0.04)) node["active"] = false;
        nodes.Add(node);
        return nodes.Count - 1;
    }

    /// The rect a control drives: under a sliding area, directly under the control, the control itself (the DLL drops that) or none.
    static int Driven(Rng r, JsonArray nodes, int control)
    {
        int roll = r.Int(0, 19);
        if (roll == 0) return control;
        if (roll == 1) return -1;
        // The parentless root: a rect with no container to cache.
        if (roll == 2) return 0;
        return Add(nodes, roll < 5 ? control : Add(nodes, control, r), r);
    }

    static JsonNode Value(Rng r, float min, float max) => Floats.Encode(r.Int(0, 15) switch
    {
        0 => min,
        1 => max,
        2 => 0f,
        3 => 1f,
        4 => 0.5f,
        5 => float.NaN,
        6 => r.Pick(float.PositiveInfinity, float.NegativeInfinity, -0f, 1e30f),
        < 10 => (float)(r.Unit() * 200 - 100),
        _ => min + (max - min) * (float)(r.Unit() * 1.4 - 0.2),
    });

    static (float Min, float Max) Range(Rng r) =>
        r.Pick((0f, 1f), (0f, 1f), (0f, 100f), (-50f, 50f), (5f, 5f), (10f, 0f), (0f, 10f), ((float)(r.Unit() * 20 - 10), (float)(r.Unit() * 200)), ((float)(r.Unit() * -100), (float)r.Unit()), ((float)(r.Unit() * -100), (float)r.Unit()), (1f, 1.0000001f));

    static void Slider(Rng r, JsonArray nodes, List<(int, string)> controls)
    {
        var (min, max) = Range(r);
        var f = new JsonObject { ["m_Direction"] = r.Int(0, 3), ["m_MinValue"] = Floats.Encode(min), ["m_MaxValue"] = Floats.Encode(max), ["m_WholeNumbers"] = r.Chance(0.3), ["m_Value"] = Value(r, min, max) };
        if (r.Chance(0.16)) f["m_Interactable"] = r.Chance(0.5);
        int node = Add(nodes, 0, r, new JsonObject { ["t"] = "Slider", ["f"] = f });
        if (r.Chance(0.85)) f["m_FillRect"] = Driven(r, nodes, node);
        if (r.Chance(0.85)) f["m_HandleRect"] = Driven(r, nodes, node);
        controls.Add((node, "Slider"));
    }

    static void Scrollbar(Rng r, JsonArray nodes, List<(int, string)> controls)
    {
        var f = new JsonObject { ["m_Direction"] = r.Int(0, 3), ["m_Value"] = Value(r, 0f, 1f), ["m_Size"] = Size(r), ["m_NumberOfSteps"] = Steps(r) };
        if (r.Chance(0.16)) f["m_Interactable"] = r.Chance(0.5);
        int node = Add(nodes, 0, r, new JsonObject { ["t"] = "Scrollbar", ["f"] = f });
        if (r.Chance(0.9)) f["m_HandleRect"] = Driven(r, nodes, node);
        controls.Add((node, "Scrollbar"));
    }

    static JsonNode Size(Rng r) => Floats.Encode(r.Pick(0.2f, 0f, 1f, 0.5f, (float)r.Unit(), (float)r.Unit(), 1.5f, -0.25f));

    static int Steps(Rng r) => r.Pick(0, 0, 0, 1, 2, 3, 5, 11, -1);

    static void Toggles(Rng r, JsonArray nodes, List<(int, string)> controls)
    {
        int group = Add(nodes, 0, r, new JsonObject { ["t"] = "ToggleGroup", ["f"] = new JsonObject { ["m_AllowSwitchOff"] = r.Chance(0.4) } });
        // A disabled group lets several toggles be on; EnsureValidState sorts that out when it comes back.
        if (r.Chance(0.2)) nodes[group]!["c"]![0]!["enabled"] = false;
        controls.Add((group, "ToggleGroup"));
        for (int n = r.Int(1, 4); n > 0; n--)
        {
            var f = new JsonObject { ["m_IsOn"] = r.Chance(0.4), ["toggleTransition"] = r.Int(0, 1) };
            if (r.Chance(0.85)) f["m_Group"] = new JsonArray(group, 0);
            if (r.Chance(0.16)) f["m_Interactable"] = r.Chance(0.5);
            var toggle = new JsonObject { ["t"] = "Toggle", ["f"] = f };
            if (r.Chance(0.06)) toggle["enabled"] = false;
            controls.Add((Add(nodes, r.Chance(0.8) ? group : 0, r, toggle), "Toggle"));
        }
    }

    static JsonObject Step(Rng r, JsonArray nodes, List<(int Node, string Type)> controls)
    {
        var step = new JsonObject();
        if (r.Chance(0.25)) step["rt"] = new JsonArray(new JsonArray(r.Int(0, nodes.Count - 1), new JsonObject { ["sizeDelta"] = Floats.Pair(Px(r, 400), Px(r, 300)) }));
        if (r.Chance(0.12)) step["active"] = new JsonArray(new JsonArray(r.Int(0, nodes.Count - 1), r.Int(0, 1)));
        if (r.Chance(0.15)) step["enabled"] = new JsonArray(new JsonArray(r.Pick(controls.ToArray()).Node, 0, r.Int(0, 1)));
        var ops = new JsonArray();
        var groups = controls.Where(c => c.Type == "ToggleGroup").ToArray();
        for (int n = r.Pick(0, 1, 1, 2, 3); n > 0; n--)
        {
            var (node, type) = r.Pick(controls.ToArray());
            var (min, max) = Range(r);
            var (member, arg) = type switch
            {
                "Slider" => r.Int(0, 11) switch
                {
                    < 4 => ("value", Value(r, min, max)),
                    < 6 => ("normalizedValue", Value(r, -0.5f, 1.5f)),
                    6 => ("minValue", Floats.Encode(min)),
                    7 => ("maxValue", Floats.Encode(max)),
                    8 => ("wholeNumbers", r.Chance(0.5)),
                    9 => ("direction", r.Int(0, 3)),
                    10 => ("SetValueWithoutNotify", Value(r, min, max)),
                    _ => (r.Pick("fillRect", "handleRect"), (JsonNode)r.Pick(-1, 0, r.Int(0, nodes.Count - 1))),
                },
                "Scrollbar" => r.Int(0, 9) switch
                {
                    < 4 => ("value", Value(r, 0f, 1f)),
                    < 6 => ("size", Size(r)),
                    6 => ("numberOfSteps", Steps(r)),
                    7 => ("direction", r.Int(0, 3)),
                    8 => ("SetValueWithoutNotify", Value(r, 0f, 1f)),
                    _ => ("handleRect", (JsonNode)r.Pick(-1, r.Int(0, nodes.Count - 1))),
                },
                "Toggle" => r.Int(0, 9) switch
                {
                    < 4 => ("isOn", r.Chance(0.5)),
                    < 6 => ("OnSubmit", 0),
                    6 => ("SetIsOnWithoutNotify", r.Chance(0.5)),
                    7 => ("interactable", r.Chance(0.5)),
                    _ => ("group", r.Chance(0.3) ? -1 : new JsonArray(r.Pick(groups).Node, 0)),
                },
                _ => r.Int(0, 3) switch
                {
                    0 => ("allowSwitchOff", r.Chance(0.5)),
                    1 => ("SetAllTogglesOff", r.Chance(0.6)),
                    _ => ("EnsureValidState", (JsonNode?)null),
                },
            };
            ops.Add(new JsonArray(node, 0, member, arg));
        }
        if (ops.Count > 0) step["ops"] = ops;
        return step;
    }
}
