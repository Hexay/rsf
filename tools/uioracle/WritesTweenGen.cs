using System.Text.Json.Nodes;

namespace UiOracle;

/// <summary>
/// `writes` scenarios whose styles tween (StyleAsset.Tween / Transition → LeanTween): WritesGen's scenes, redrawn
/// until one holds a RustButton, most styles tweening over a few frames with any ease or a curve, some frames
/// with a scaled time of their own (`sdt`), idle frames appended for the tweens to run out. No NaN anywhere: the
/// sign of a NaN computed from two is the code generator's choice (UI-PORT.md § Hazards).
/// </summary>
internal static class WritesTweenGen
{
    static JsonNode F(float v) => Floats.Encode(v);

    static JsonArray Key(float time, float value, float inTangent, float outTangent) => [F(time), F(value), F(inTangent), F(outTangent)];

    static JsonArray Curve(Rng r)
    {
        var keys = new JsonArray();
        float time = r.Pick(0f, 0f, 0.1f);
        for (int n = r.Pick(0, 1, 2, 2, 3, 4); n > 0; n--)
        {
            keys.Add(Key(time, r.Pick(0f, 1f, 0.5f, (float)(r.Unit() * 2 - 0.5)), r.Pick(0f, 1f, (float)(r.Unit() * 4 - 2)), r.Pick(0f, 1f, (float)(r.Unit() * 4 - 2))));
            time += r.Pick(1f, 0.5f, 0.25f, (float)r.Unit());
        }
        return keys;
    }

    /// `Duration`, `Ease` and, for the curve ease, `Curve`: the fields StyleAsset.TweenGroup and FlexTransition.Definition share.
    internal static JsonObject Transition(Rng r)
    {
        int ease = r.Int(0, 9) switch { < 3 => 1, < 5 => 38, _ => r.Int(0, 39) };
        var t = new JsonObject { ["Duration"] = F(r.Pick(0.1f, 0.1f, 0.25f, 0.05f, 0.04f, 1f / 60f, 0f, -1f, 1f, (float)(r.Unit() * 0.3))), ["Ease"] = ease };
        if (ease == 38) t["Curve"] = Curve(r);
        return t;
    }

    public static JsonObject Scenario(Rng r, string src)
    {
        JsonObject s;
        do s = WritesGen.Scenario(r, src);
        while (!s.ToJsonString().Contains("\"RustButton\""));
        s["fn"] = "RustButton.ApplyStyle";
        foreach (var style in s["pre"]!["styles"]!.AsArray())
        {
            if (!r.Chance(0.12)) style!["Tween"] = true;
            style!["Transition"] = Transition(r);
        }
        var steps = s["steps"]!.AsArray();
        foreach (var step in steps)
        {
            if (r.Chance(0.15)) step!["sdt"] = F(r.Pick(0f, 0.02f, 0.1f, (float)(r.Unit() * 0.05)));
        }
        for (int n = r.Int(1, 5); n > 0; n--) steps.Add(new JsonObject { ["dt"] = WritesOps.Dt(r) });
        string text = s.ToJsonString().Replace("\"0x7fc00000\"", "1").Replace("\"0xffc00000\"", "1");
        return JsonNode.Parse(text)!.AsObject();
    }
}
