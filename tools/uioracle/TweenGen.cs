using System.Text.Json.Nodes;

namespace UiOracle;

/// <summary>
/// LeanTween scenarios: a few RectTransforms, tweens of every ported kind started with random option chains,
/// frames of varying dt (scaled and unscaled apart), and cancels / pauses / option changes between them and
/// from inside callbacks. Durations are of the order of the frame times, so tweens end, loop and get reused.
/// </summary>
internal static class TweenGen
{
    static readonly string[] Kinds =
    [
        "value", "value", "value", "value3", "valueColor", "valueColor", "color", "alpha", "scale", "scaleX", "scaleY", "scaleZ", "moveLocal", "moveLocalX",
        "moveLocalY", "moveLocalZ", "move", "moveX", "moveY", "moveZ", "canvasScale", "size", "delayed",
    ];

    sealed class State(Rng r)
    {
        public readonly Rng R = r;
        public readonly JsonObject Cbs = new();
        public readonly List<bool> Groups = new();
        public int NextCb;
    }

    public static JsonObject Scenario(Rng r, string src)
    {
        var s = new State(r);
        var nodes = new JsonArray();
        for (int n = r.Int(1, 4), i = 0; i < n; i++) nodes.Add(Node(s, i));
        var pre = new JsonObject { ["nodes"] = nodes };
        if (r.Chance(0.9)) pre["max"] = r.Pick(8, 8, 16, 64, 3);
        if (r.Chance(0.2)) pre["counter"] = r.Pick(32767, 32768, 32766, 1, r.Int(0, 32768));
        var steps = new JsonArray();
        for (int n = r.Int(3, 10), i = 0; i < n; i++)
        {
            var ops = new JsonArray();
            for (int k = i == 0 ? r.Int(1, 3) : r.Pick(0, 0, 1, 1, 2, 3); k > 0; k--) ops.Add(i == 0 || r.Chance(0.4) ? Start(s, callbacks: true) : Op(s, inCallback: false));
            float dt = Dt(r);
            var step = new JsonObject { ["dt"] = Floats.Encode(dt), ["ops"] = ops };
            if (r.Chance(0.4)) step["sdt"] = Floats.Encode(r.Pick(0f, dt * 0.5f, dt * 2f, Dt(r)));
            steps.Add(step);
        }
        pre["cbs"] = s.Cbs;
        return new JsonObject { ["fn"] = "LeanTween.update", ["src"] = src, ["pre"] = pre, ["steps"] = steps };
    }

    static float Dt(Rng r) => r.Pick(1f / 60f, 1f / 60f, 1f / 30f, 0.1f, 0.1f, 0.25f, 0f, (float)(r.Unit() * 0.2), (float)(r.Unit() * 0.2), (float)(r.Unit() * 0.05), 1f);

    static float Time(Rng r) => r.Pick(0f, 0.1f, 0.1f, 0.2f, 0.25f, 0.5f, 1f, (float)r.Unit(), (float)(r.Unit() * 0.3), -1f, 1f / 60f, 0.05f);

    static float X(Rng r) => r.Pick(0f, 1f, -1f, 2f, 100f, 0.5f, (float)r.Int(-200, 200), (float)(r.Unit() * 2 - 1), (float)(r.Unit() * 400 - 200));

    static float Unit(Rng r) => r.Pick(0f, 1f, 0.5f, (float)r.Unit(), (float)r.Unit());

    static JsonArray Arr(params float[] a) => new([.. a.Select(Floats.Encode)]);

    static JsonArray V3(Rng r) => Arr(X(r), X(r), r.Chance(0.5) ? 0f : X(r));

    static JsonArray Col(Rng r) => Arr(Unit(r), Unit(r), Unit(r), Unit(r));

    static JsonObject Node(State s, int index)
    {
        var r = s.R;
        var (min, max) = r.Pick((0.5f, 0.5f), (0.5f, 0.5f), (0f, 1f), (0f, 0f), ((float)r.Unit(), (float)r.Unit()));
        float pivot = r.Pick(0.5f, 0.5f, 0f, 1f, (float)r.Unit());
        float scale = r.Pick(1f, 1f, 1f, 2f, 0.5f, (float)(r.Unit() * 3));
        var node = new JsonObject
        {
            ["rt"] = Arr(min, r.Chance(0.7) ? min : (float)r.Unit(), max, r.Chance(0.7) ? max : (float)r.Unit(), pivot, r.Chance(0.7) ? pivot : (float)r.Unit(),
                FlexGen.Px(r, 400), FlexGen.Px(r, 300), r.Chance(0.4) ? 0f : X(r), r.Chance(0.4) ? 0f : X(r), scale, r.Chance(0.7) ? scale : X(r), r.Pick(1f, 1f, X(r))),
        };
        if (index > 0 && r.Chance(0.6)) node["parent"] = r.Int(0, index - 1);
        s.Groups.Add(r.Chance(0.6));
        if (s.Groups[index]) node["alpha"] = Floats.Encode(Unit(r));
        return node;
    }

    static JsonObject Start(State s, bool callbacks)
    {
        var r = s.R;
        string k = r.Pick(Kinds);
        int n = r.Int(0, s.Groups.Count - 1);
        if (k == "alpha" && !s.Groups[n])
        {
            n = s.Groups.IndexOf(true);
            if (n < 0) (k, n) = ("value", 0);
        }
        var a = k switch
        {
            "value" => Arr(X(r), X(r)),
            "value3" => new JsonArray([.. V3(r).Concat(V3(r)).Select(v => v!.DeepClone())]),
            "valueColor" => new JsonArray([.. Col(r).Concat(Col(r)).Select(v => v!.DeepClone())]),
            "color" => Col(r),
            "alpha" => Arr(Unit(r)),
            "scale" or "moveLocal" or "move" or "canvasScale" => V3(r),
            "size" => Arr(FlexGen.Px(r, 400), FlexGen.Px(r, 300)),
            "delayed" => Arr(),
            _ => Arr(X(r)),
        };
        var op = new JsonObject { ["op"] = "start", ["k"] = k, ["n"] = n, ["a"] = a, ["t"] = Floats.Encode(Time(r)) };
        if (k == "delayed") op["cb"] = Callback(s, callbacks);
        var set = new JsonArray();
        bool colour = k is "valueColor" or "color";
        if (callbacks && r.Chance(k is "value" or "value3" || colour ? 0.9 : 0.3)) set.Add(UpdateCallback(s, colour));
        for (int count = r.Pick(0, 1, 1, 2, 2, 3, 5); count > 0; count--) set.Add(Setter(s, callbacks, from: callbacks));
        op["set"] = set;
        return op;
    }

    /// A fresh callback id; some carry ops, run each time it fires. Never one that completes a tween: `cancel(id, true)` from an onComplete recurses for ever.
    static int Callback(State s, bool withOps)
    {
        int cb = s.NextCb++;
        if (withOps && s.R.Chance(0.2))
        {
            var ops = new JsonArray();
            for (int n = s.R.Int(1, 2); n > 0; n--) ops.Add(s.R.Chance(0.3) ? Start(s, callbacks: false) : Op(s, inCallback: true));
            s.Cbs[cb.ToString()] = ops;
        }
        return cb;
    }

    static JsonArray UpdateCallback(State s, bool colour)
    {
        var r = s.R;
        string name = colour ? r.Pick("onUpdateColor", "onUpdateColor", "onUpdateColorObject") : r.Pick("onUpdate", "onUpdate", "onUpdateRatio", "onUpdateObject", "onUpdateVector2", "onUpdateVector3", "onUpdateVector3Object");
        var set = new JsonArray { name, Callback(s, withOps: true) };
        if (name is "onUpdateObject" or "onUpdateVector2" or "onUpdateVector3" or "onUpdateVector3Object" && r.Chance(0.7)) set.Add(r.Int(1, 9));
        return set;
    }

    static JsonArray CompleteCallback(State s)
    {
        string name = s.R.Pick("onComplete", "onComplete", "onCompleteObject", "onStart");
        var set = new JsonArray { name, Callback(s, withOps: true) };
        if (name == "onCompleteObject" && s.R.Chance(0.5)) set.Add(s.R.Int(1, 9));
        return set;
    }

    /// `from` false: no `setFrom`, which runs the tween's init and so its onStart; from inside that callback it would recurse.
    static JsonArray Setter(State s, bool callbacks, bool from)
    {
        var r = s.R;
        JsonArray F(string name, float v) => [name, Floats.Encode(v)];
        return r.Int(0, 33) switch
        {
            11 or 12 when !from => ["none"],
            < 6 => ["ease", r.Int(0, 38)],
            6 => ["curve", Curve(r)],
            7 or 8 => F("delay", r.Pick(0f, 0.1f, 0.05f, (float)(r.Unit() * 0.3), -0.1f)),
            9 => F("overshoot", r.Pick(1f, 0f, 2f, 0.5f, (float)(r.Unit() * 3))),
            10 => F("period", r.Pick(0.3f, 0f, 1f, (float)r.Unit())),
            11 => ["from", V3(r)],
            12 => F("fromF", X(r)),
            13 => ["to", V3(r)],
            14 => r.Chance(0.3) ? ["diff", V3(r)] : F("passed", r.Pick(0f, 0.05f, (float)r.Unit(), -0.1f)),
            15 => F("time", Time(r)),
            16 => F("speed", r.Pick(1f, 10f, 100f, 0f, -1f, (float)(r.Unit() * 500))),
            17 => ["repeat", r.Pick(-1, 0, 1, 2, 3)],
            18 => ["loopType", r.Pick(35, 36, 37, 37, 1)],
            19 => ["loopCount", r.Pick(-1, 0, 1, 2, 3)],
            20 => [r.Pick("loopOnce", "loopClamp", "loopPingPong", "loopPingPong")],
            21 => [r.Pick("loopClampN", "loopPingPongN", "loopPingPongN"), r.Pick(-1, 0, 1, 2)],
            22 or 23 => [r.Pick("ignoreTimeScale", "ignoreTimeScale", "estimated", "frames", "manual"), r.Chance(0.8)],
            24 => [r.Pick("onCompleteOnRepeat", "onCompleteOnStart", "hasInitialized"), r.Chance(0.7)],
            25 => [r.Pick("point", "axis"), V3(r)],
            26 => r.Chance(0.5) ? F("direction", r.Pick(1f, -1f, -1f, 0f, 2f)) : ["fromColor", Col(r)],
            27 => [r.Pick("pause", "resume")],
            < 31 when callbacks => CompleteCallback(s),
            31 when callbacks => UpdateCallback(s, r.Chance(0.3)),
            32 => [r.Pick("onUpdateParam", "onCompleteParam"), r.Chance(0.3) ? null : r.Int(1, 9)],
            _ => ["none"],
        };
    }

    static JsonArray Curve(Rng r)
    {
        var keys = new JsonArray();
        float t = r.Pick(0f, 0f, 0.1f);
        for (int n = r.Int(1, 5); n > 0; n--)
        {
            float tangent() => r.Pick(0f, 0f, 1f, -2f, (float)(r.Unit() * 6 - 3), float.PositiveInfinity);
            keys.Add(Arr(t, r.Pick(0f, 1f, (float)(r.Unit() * 2 - 0.5)), tangent(), tangent()));
            t += r.Pick(0.25f, 0.5f, 1f, 0.00005f, (float)r.Unit());
        }
        return keys;
    }

    static JsonObject Op(State s, bool inCallback)
    {
        var r = s.R;
        int h = r.Int(0, 7);
        bool complete = !inCallback && r.Chance(0.4);
        return r.Int(0, inCallback ? 11 : 15) switch
        {
            < 3 => new JsonObject { ["op"] = "cancel", ["h"] = h, ["c"] = complete },
            3 => new JsonObject { ["op"] = "cancelNode", ["n"] = r.Int(0, s.Groups.Count - 1), ["c"] = complete },
            4 => new JsonObject { ["op"] = r.Pick("pause", "resume"), ["h"] = h },
            5 => new JsonObject { ["op"] = r.Pick("tweening", "tweening", "descr"), ["h"] = h },
            < 11 => new JsonObject { ["op"] = "set", ["h"] = h, ["set"] = new JsonArray(Setter(s, callbacks: false, from: !inCallback)) },
            11 => new JsonObject { ["op"] = "running" },
            12 => new JsonObject { ["op"] = r.Pick("pauseAll", "resumeAll") },
            13 => new JsonObject { ["op"] = "cancelAll", ["c"] = complete },
            14 => new JsonObject { ["op"] = "manual", ["v"] = Floats.Encode(Dt(r)) },
            _ => new JsonObject { ["op"] = "update" },
        };
    }
}
