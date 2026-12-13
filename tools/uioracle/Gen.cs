using System.Text.Json.Nodes;

namespace UiOracle;

/// <summary>Seeded scenarios per kind. Field names are the components' serialized names; an omitted field keeps its initializer.</summary>
internal static class Gen
{
    public static int Run(Args args)
    {
        ulong seed = ulong.Parse(args.Value("--seed") ?? "1");
        int count = int.Parse(args.Value("--count") ?? "1000");
        string kind = args.Value("--kind") ?? "flex";
        Func<Rng, string, JsonObject> scenario = kind switch
        {
            "flex" => FlexGen.Scenario,
            "ugui" => UguiGen.Scenario,
            "rustui" => UguiGen.RustScenario,
            "scaler" => ScalerGen.Scenario,
            "grid" => UguiGen.GridScenario,
            "rustpad" => UguiGen.RustPadScenario,
            "hier" => UguiGen.HierScenario,
            "order" => UguiGen.OrderScenario,
            "control" => ControlGen.Scenario,
            "fill" => ControlGen.Fill,
            "call" => CallGen.Scenario,
            "scroll" => ScrollGen.Scenario,
            "select" => SelectGen.Scenario,
            "writes" => WritesGen.Scenario,
            "selval" => SelectGen.Values,
            "mesh" => MeshGen.Scenario,
            "clip" => ClipGen.Scenario,
            "graphic" => GraphicGen.Scenario,
            "gxform" => GraphicTransformGen.Scenario,
            "mask" => MaskGen.Scenario,
            "ease" => EaseGen.Scenario,
            "tween" => TweenGen.Scenario,
            "wtween" => WritesTweenGen.Scenario,
            "transition" => TransitionGen.Scenario,
            "events" => EventsGen.Scenario,
            "nav" => NavGen.Scenario,
            "drag" => DragGen.Scenario,
            var k => throw new ArgumentException("no generator for kind " + k),
        };
        // The first four kinds predate the prefix: their tracked `src` values stay as they are.
        string prefix = kind is "flex" or "ugui" or "rustui" or "scaler" ? "gen" : "gen-" + kind;
        using var o = args.Value("--out") is { } path ? new StreamWriter(path) { NewLine = "\n" } : new StreamWriter(Console.OpenStandardOutput()) { NewLine = "\n" };
        for (int i = 0; i < count; i++)
        {
            var r = new Rng(seed * 1_000_003UL + (ulong)i);
            o.WriteLine(scenario(r, $"{prefix}:{seed}:{i}").ToJsonString());
        }
        return 0;
    }
}

/// <summary>CanvasScaler: every scale mode, match mode and unit; screen, dpi and field changes between frames.</summary>
internal static class ScalerGen
{
    public static JsonObject Scenario(Rng r, string src)
    {
        var pre = new JsonObject { ["f"] = Fields(r, 1.0), ["screen"] = Screen(r), ["dpi"] = Dpi(r) };
        if (r.Chance(0.08)) pre["world"] = true;
        if (r.Chance(0.06)) pre["nested"] = true;
        var steps = new JsonArray();
        for (int n = r.Pick(0, 1, 1, 2, 3); n > 0; n--)
        {
            var step = new JsonObject();
            if (r.Chance(0.6)) step["screen"] = Screen(r);
            if (r.Chance(0.3)) step["dpi"] = Dpi(r);
            if (r.Chance(0.4)) step["f"] = Fields(r, 0.25);
            if (r.Chance(0.12)) step["enabled"] = r.Chance(0.5);
            steps.Add(step);
        }
        return new JsonObject { ["fn"] = "CanvasScaler.Handle", ["src"] = src, ["pre"] = pre, ["steps"] = steps };
    }

    static JsonObject Fields(Rng r, double chance)
    {
        var f = new JsonObject();
        void Set(string name, Func<JsonNode> value)
        {
            if (r.Chance(chance)) f[name] = value();
        }
        Set("m_UiScaleMode", () => r.Int(0, 2));
        Set("m_ReferencePixelsPerUnit", () => Floats.Encode(r.Pick(100f, 100f, 1f, 50f, FlexGen.Px(r, 200))));
        // The step keeps some scale factors within SetScaleFactor's 5e-6 dead band of the last one.
        Set("m_ScaleFactor", () => Floats.Encode(r.Pick(1f, 1f, 2f, 0.5f, 1.25f, 1.000004f, 1.000006f, 0.999996f, (float)(r.Unit() * 4))));
        Set("m_ReferenceResolution", () =>
        {
            var (x, y) = r.Pick((800f, 600f), (1920f, 1080f), (1280f, 720f), (1024f, 768f), (FlexGen.Px(r, 3000), FlexGen.Px(r, 2000)), (0f, 600f), (-800f, 600f));
            return new JsonObject { ["x"] = Floats.Encode(x), ["y"] = Floats.Encode(y) };
        });
        Set("m_ScreenMatchMode", () => r.Int(0, 2));
        Set("m_MatchWidthOrHeight", () => Floats.Encode(r.Pick(0f, 1f, 0.5f, (float)r.Unit(), (float)r.Unit(), 1.5f, -0.25f)));
        Set("m_PhysicalUnit", () => r.Int(0, 4));
        Set("m_FallbackScreenDPI", () => Floats.Encode(r.Pick(96f, 72f, 110.5f, FlexGen.Px(r, 400))));
        Set("m_DefaultSpriteDPI", () => Floats.Encode(r.Pick(96f, 96f, 1f, 160f, 1f + FlexGen.Px(r, 300))));
        Set("m_DynamicPixelsPerUnit", () => Floats.Encode(r.Pick(1f, 1f, 2f, 0.5f, (float)(r.Unit() * 3))));
        Set("m_PresetInfoIsWorld", () => r.Chance(0.5));
        return f;
    }

    static JsonArray Screen(Rng r)
    {
        var (w, h) = r.Pick((1920f, 1080f), (2560f, 1440f), (3840f, 2160f), (1280f, 720f), (1024f, 768f), (1366f, 768f), (3440f, 1440f), ((float)r.Int(1, 4000), (float)r.Int(1, 2400)));
        return Floats.Pair(w, h);
    }

    static JsonNode Dpi(Rng r) => Floats.Encode(r.Pick(0f, 96f, 96f, 72f, 110.5f, 220f, (float)(r.Unit() * 400)));
}
