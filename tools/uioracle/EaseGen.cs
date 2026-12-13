using System.Text.Json.Nodes;

namespace UiOracle;

/// <summary>
/// LeanTween's static easing functions: every one, four calls in ten to one with branches of its own (bounce,
/// back, elastic, spring, the two angle helpers), `val` on and one ulp around that function's branch points and
/// inside the elastic eases' overshoot ramps.
/// </summary>
internal static class EaseGen
{
    /// Name, argument count.
    public static readonly (string Name, int Args)[] Methods =
    [
        ("closestRot", 2), ("easeOutQuadOpt", 3), ("easeInQuadOpt", 3), ("easeInOutQuadOpt", 3), ("easeInOutQuadOpt2", 4), ("linear", 3), ("clerp", 3), ("spring", 3),
        ("easeInQuad", 3), ("easeOutQuad", 3), ("easeInOutQuad", 3), ("easeInCubic", 3), ("easeOutCubic", 3), ("easeInOutCubic", 3),
        ("easeInQuart", 3), ("easeOutQuart", 3), ("easeInOutQuart", 3), ("easeInQuint", 3), ("easeOutQuint", 3), ("easeInOutQuint", 3),
        ("easeInSine", 3), ("easeOutSine", 3), ("easeInOutSine", 3), ("easeInExpo", 3), ("easeOutExpo", 3), ("easeInOutExpo", 3),
        ("easeInCirc", 3), ("easeOutCirc", 3), ("easeInOutCirc", 3), ("easeInBounce", 3), ("easeOutBounce", 3), ("easeInOutBounce", 3),
        ("easeInBack", 4), ("easeOutBack", 4), ("easeInOutBack", 4), ("easeInElastic", 5), ("easeOutElastic", 5), ("easeInOutElastic", 5),
    ];

    static readonly string[] Branchy =
    [
        "closestRot", "clerp", "spring", "easeInBounce", "easeOutBounce", "easeInOutBounce", "easeInOutBack",
        "easeInElastic", "easeOutElastic", "easeInOutElastic", "easeInElastic", "easeOutElastic", "easeInOutElastic",
    ];

    /// The ratios a function branches on.
    static float[] Points(string name) => name switch
    {
        "easeInElastic" => [0.6f, 0f, 1f],
        "easeOutElastic" => [0.4f, 0f, 1f],
        "easeInOutElastic" => [0.1f, 0.4f, 0.5f, 0f, 1f],
        "easeInOutBack" => [0.5f],
        "easeOutBounce" => [0.36363637f, 0.72727275f, 0.9090909f],
        "easeInBounce" => [0.6363636f, 0.27272725f, 0.09090909f],
        "easeInOutBounce" => [0.5f, 0.31818182f, 0.13636363f, 0.04545455f, 0.6818182f, 0.8636364f, 0.95454544f],
        _ => [0f, 1f, 0.5f, 0.25f, 0.75f, float.Epsilon],
    };

    /// Where an elastic ease scales an overshoot above 1.
    static (float Lo, float Hi)[] Ramps(string name) => name switch
    {
        "easeInElastic" => [(0.6f, 1f)],
        "easeOutElastic" => [(0f, 0.4f)],
        "easeInOutElastic" => [(0f, 0.1f), (0.4f, 1f)],
        _ => [],
    };

    public static JsonObject Scenario(Rng r, string src)
    {
        var calls = new JsonArray();
        for (int n = r.Int(8, 16); n > 0; n--)
        {
            string branchy = Branchy[r.Int(0, Branchy.Length - 1)];
            var (name, args) = r.Chance(0.4) ? Methods.First(m => m.Name == branchy) : Methods[r.Int(0, Methods.Length - 1)];
            var ramps = Ramps(name);
            bool ramp = ramps.Length > 0 && r.Chance(0.45);
            float[] a = name switch
            {
                "closestRot" => [Angle(r), Angle(r)],
                "clerp" => Clerp(r),
                _ => [Value(r), Value(r), ramp ? Within(r, ramps[r.Int(0, ramps.Length - 1)]) : Ratio(r, Points(name))],
            };
            if (args == 4) a = [.. a, name == "easeInOutQuadOpt2" ? Ratio(r, Points(name)) : Overshoot(r)];
            if (args == 5) a = [.. a, ramp || r.Chance(0.3) ? 1f + (float)(r.Unit() * 2) : Overshoot(r), r.Pick(0.3f, 0.3f, 0f, 1f, -0.3f, (float)r.Unit(), (float)(r.Unit() * 4 - 2))];
            calls.Add(new JsonObject { ["m"] = name, ["a"] = new JsonArray([.. a.Select(Floats.Encode)]) });
        }
        return new JsonObject { ["fn"] = "LeanTween.linear", ["src"] = src, ["pre"] = new JsonObject { ["calls"] = calls }, ["steps"] = new JsonArray() };
    }

    static float Odd(Rng r, float v) => r.Chance(0.02) ? r.Pick(float.NaN, float.PositiveInfinity, float.NegativeInfinity, -0f, 1e30f, 1e-30f) : v;

    static float Value(Rng r) => Odd(r, r.Pick(0f, 1f, 0f, 1f, -1f, 100f, (float)r.Int(-500, 500), (float)(r.Unit() * 2 - 1), (float)(r.Unit() * 2000 - 1000)));

    static float Within(Rng r, (float Lo, float Hi) range) => range.Lo + (float)r.Unit() * (range.Hi - range.Lo);

    /// A branch point, on it and one ulp to either side; else anywhere in or just outside [0, 1].
    static float Ratio(Rng r, float[] points)
    {
        float at = points[r.Int(0, points.Length - 1)];
        return Odd(r, r.Int(0, 9) switch
        {
            < 3 => at,
            3 => MathF.BitIncrement(at),
            4 => MathF.BitDecrement(at),
            < 9 => (float)r.Unit(),
            _ => (float)(r.Unit() * 3 - 1),
        });
    }

    /// Around the elastic amplitude's |overshoot| = 1 and sign changes.
    static float Overshoot(Rng r) => Odd(r, r.Pick(1f, 1f, 1f, 0f, -1f, 0.5f, 2f, 0.99999994f, 1.0000001f, (float)(r.Unit() * 3), (float)(r.Unit() * 4 - 2)));

    /// The huge ones swallow closestRot's whole turn, so its two far candidates tie.
    static float Angle(Rng r) => Odd(r, r.Pick(0f, 90f, 180f, 270f, 360f, -90f, -180f, 1e30f, -1e30f, (float)r.Int(-720, 720), (float)(r.Unit() * 720 - 360)));

    /// Ends half a turn apart or within an ulp of it, where clerp changes direction.
    static float[] Clerp(Rng r)
    {
        float start = Angle(r);
        float gap = r.Pick(180f, -180f, 180.00002f, -180.00002f, 179.99998f, -179.99998f, (float)(r.Unit() * 720 - 360), (float)r.Int(-360, 360));
        return [start, r.Chance(0.7) ? start + gap : Angle(r), Ratio(r, Points("clerp"))];
    }
}
