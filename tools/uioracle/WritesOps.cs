using System.Text.Json.Nodes;

namespace UiOracle;

/// <summary>The steps of a `writes` scenario: per control type, the handlers, methods and property writes it takes.</summary>
internal static class WritesOps
{
    static JsonNode F(float v) => Floats.Encode(v);

    public static JsonNode Dt(Rng r) => F(r.Int(0, 19) switch
    {
        < 8 => 1f / 60f,
        < 11 => 0.05f,
        < 14 => 0.04f,
        14 => 0f,
        15 => 1f,
        16 => r.Pick(-0.01f, float.NaN),
        _ => (float)(r.Unit() * 0.08),
    });

    static float Value(Rng r) => r.Pick(0f, 1f, 0.5f, 3f, 7.5f, 2.5f, -1f, 50f, 1e9f, (float)(r.Unit() * 20), (float)r.Unit(), float.NaN);

    static (string, JsonNode?) Common(Rng r, int styles) => r.Int(0, 9) switch
    {
        0 or 1 => ("OnPointerEnter", 0),
        2 or 3 => ("OnPointerExit", 0),
        4 or 5 => ("SetDisabled", r.Chance(0.5)),
        6 => ("SetPressed", r.Chance(0.5)),
        7 => ("Styles", r.Chance(0.9) ? r.Int(0, styles - 1) : -1),
        8 => ("IsDragging", r.Chance(0.7)),
        _ => ("ApplyStyles", null),
    };

    static (string, JsonNode?) Button(Rng r) => r.Int(0, 20) switch
    {
        0 or 1 => ("OnPointerDown", r.Pick(0, 0, 0, 1)),
        2 or 3 or 4 => ("OnPointerClick", r.Pick(0, 0, 0, 1)),
        5 => ("Press", null),
        6 => ("UnPress", null),
        7 => ("SetToggleTrue", r.Chance(0.7)),
        8 => ("SetToggleTrueForced", r.Chance(0.7)),
        9 => ("SetToggleFalse", r.Chance(0.7)),
        10 => ("SetToggleVisualOff", null),
        11 => ("SetToggleVisualOn", null),
        12 or 13 => ("Toggle", new JsonArray(r.Chance(0.5), r.Chance(0.3), r.Chance(0.7))),
        14 => ("DoUnpressSiblings", null),
        15 => ("Value", r.Chance(0.5)),
        16 or 17 => ("UnPress", null),
        18 or 19 => ("Press", null),
        _ => ("OnPointerUp", 0),
    };

    /// A screen point, mostly near the middle of the 1920 x 1080 canvas, where an unplaced slider sits.
    static JsonObject At(Rng r) => new() { ["pos"] = Floats.Pair(r.Pick((float)(r.Unit() * 320 + 800), (float)(r.Unit() * 320 + 800), (float)(r.Unit() * 320 + 800), (float)(r.Unit() * 1920), float.NaN, 1e30f), (float)(r.Unit() * 1080)) };

    static (string, JsonNode?) Slider(Rng r) => r.Int(0, 11) switch
    {
        7 or 8 => ("OnPointerDown", At(r)),
        9 or 10 => ("OnDrag", At(r)),
        11 => ("OnInitializePotentialDrag", 0),
        0 or 1 => ("Value", F(Value(r))),
        6 => ("IsDragging", true),
        2 => ("ValueNormalized", F(r.Pick(0f, 1f, 0.5f, (float)r.Unit(), 1.5f, -0.5f))),
        3 => ("SliderChanged", F(Value(r))),
        4 => ("SetMaxValue", F(Value(r))),
        _ => ("OnPointerUp", 0),
    };

    public static JsonObject Step(Rng r, JsonArray nodes, List<(int Node, int Index, string Type)> controls, List<(int Node, int Index)> graphics, List<(int Node, int Index)> icons, int styles)
    {
        var step = new JsonObject { ["dt"] = Dt(r) };
        if (r.Chance(0.12)) step["active"] = new JsonArray(new JsonArray(r.Int(1, nodes.Count - 1), r.Int(0, 1)));
        if (r.Chance(0.12))
        {
            var c = r.Chance(0.6) ? r.Pick(controls.Select(x => (x.Node, x.Index)).ToArray()) : r.Pick(graphics.Append((controls[0].Node, controls[0].Index)).ToArray());
            step["enabled"] = new JsonArray(new JsonArray(c.Node, c.Index, r.Int(0, 1)));
        }
        if (r.Chance(0.1)) step["rt"] = new JsonArray(new JsonArray(r.Int(1, nodes.Count - 1), new JsonObject { ["sizeDelta"] = Floats.Pair(r.Int(0, 300), r.Int(0, 80)) }));
        var ops = new JsonArray();
        for (int k = r.Pick(0, 1, 1, 1, 2, 3); k > 0; k--)
        {
            if (r.Chance(0.12) && graphics.Count > 0)
            {
                var g = r.Pick(graphics.ToArray());
                if (icons.Contains(g)) ops.Add(new JsonArray(g.Node, g.Index, r.Pick("Icon", "SetIcon"), r.Pick(0, 63041, 62137, 61506)));
                else ops.Add(new JsonArray(g.Node, g.Index, "color", WritesGen.Color(r)));
                continue;
            }
            var c = r.Pick(controls.ToArray());
            var (member, arg) = c.Type switch
            {
                "RustStyler" => r.Chance(0.5) ? ("Styles", r.Chance(0.9) ? r.Int(0, styles - 1) : -1) : ("Group", (JsonNode?)r.Int(0, 3)),
                "RustButton" when r.Chance(0.6) => Button(r),
                "RustToggle" when r.Chance(0.6) => r.Chance(0.7) ? ("OnPointerDown", 0) : ("SetValue", r.Chance(0.5)),
                "RustSlider" when r.Chance(0.6) => Slider(r),
                _ => Common(r, styles),
            };
            ops.Add(new JsonArray(c.Node, c.Index, member, arg));
        }
        if (ops.Count > 0) step["ops"] = ops;
        return step;
    }
}
