using System.Text.Json.Nodes;

namespace UiOracle;

/// <summary>
/// FlexTransition over FlexGen's trees: one to three transitions on root objects of their own (after every flex
/// node, so each element is enabled before a transition wakes), definitions over padding, gap, min / max size
/// and scale, mostly on a FlexElement, some on another flex node, on nothing, or of a property that takes
/// another object type. Steps are frames with a `dt`: state switches, one-offs, enable flips, then LeanTween's update.
/// </summary>
internal static class TransitionGen
{
    static JsonNode F(float v) => Floats.Encode(v);

    static JsonObject Definition(Rng r, int flexNodes, int[] elements)
    {
        int property = r.Int(0, 19) switch
        {
            < 12 => r.Int(0, 8),
            < 18 => r.Pick(100, 101, 106),
            _ => r.Pick(102, 103, 103, 103, 104, 105, 200, 201, 202, 203, 204, 205, 206),
        };
        float Value() => property >= 100
            ? r.Pick(1f, 0.5f, 2f, 0f, 1.25f, 0.75f, (float)(r.Unit() * 2))
            : r.Pick(0f, 4f, 8f, 16f, 32f, -4f, 100f, FlexGen.Px(r, 60));
        int target = r.Int(0, 19) switch
        {
            < 17 when elements.Length > 0 && property != 103 =>elements[r.Int(0, elements.Length - 1)],
            < 19 => r.Int(0, flexNodes - 1),
            _ => -1,
        };
        var f = WritesTweenGen.Transition(r);
        f["Property"] = property;
        f["FromFloat"] = F(Value());
        f["ToFloat"] = F(Value());
        if (property == 103 && !r.Chance(0.1)) (f["FromColor"], f["ToColor"]) = (WritesGen.Color(r), WritesGen.Color(r));
        return new JsonObject { ["o"] = target, ["f"] = f };
    }

    static JsonArray Op(Rng r, int transitions)
    {
        int t = r.Int(0, transitions - 1);
        return r.Int(0, 11) switch
        {
            < 3 => [t, "SwitchState", r.Chance(0.6)],
            < 5 => [t, "SwitchState2", r.Chance(0.5), r.Chance(0.5)],
            < 8 => [t, "ToggleState"],
            < 9 => [t, "PlayOneOff"],
            < 11 => [t, "enabled", r.Chance(0.5)],
            _ => [t, "time"],
        };
    }

    public static JsonObject Scenario(Rng r, string src)
    {
        var s = FlexGen.Scenario(r, src);
        s["fn"] = "FlexTransition.SwitchState";
        var nodes = s["pre"]!["nodes"]!.AsArray();
        int flexNodes = nodes.Count;
        int[] elements = [.. Enumerable.Range(0, flexNodes).Where(i => nodes[i]!["t"]?.GetValue<string>() == "FlexElement")];
        var transitions = new JsonArray();
        for (int n = r.Int(1, 3); n > 0; n--)
        {
            nodes.Add(new JsonObject { ["p"] = -1 });
            var defs = new JsonArray();
            for (int k = r.Pick(0, 1, 2, 2, 3, 4); k > 0; k--) defs.Add(Definition(r, flexNodes, elements));
            transitions.Add(new JsonObject { ["n"] = nodes.Count - 1, ["play"] = r.Chance(0.3), ["defs"] = defs });
        }
        s["pre"]!["transitions"] = transitions;
        var steps = s["steps"]!.AsArray();
        for (int n = r.Int(2, 7); n > 0; n--) steps.Add(new JsonObject());
        foreach (var step in steps)
        {
            step!["dt"] = F(r.Pick(1f / 60f, 1f / 60f, 0.05f, 0.04f, 0f, 1f, (float)(r.Unit() * 0.08)));
            if (r.Chance(0.1)) step["sdt"] = F(r.Pick(0f, 0.02f, 0.1f));
            var ops = new JsonArray();
            for (int k = r.Pick(0, 0, 1, 1, 2); k > 0; k--) ops.Add(Op(r, transitions.Count));
            step["ops"] = ops;
        }
        return s;
    }
}
