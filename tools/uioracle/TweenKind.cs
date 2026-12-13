using System.Reflection;
using System.Text;
using System.Text.Json;
using System.Text.Json.Nodes;
using UiNative;
using UnityEngine;

namespace UiOracle;

/// <summary>LeanTween's statics between scenarios, and the `Update` its `~LeanTween` object gets once `init` has run.</summary>
internal static class TweenStatics
{
    const BindingFlags Hidden = BindingFlags.Static | BindingFlags.NonPublic | BindingFlags.Public;

    static FieldInfo F(string name) => typeof(LeanTween).GetField(name, Hidden) ?? throw new MissingFieldException("LeanTween." + name);

    public static T Get<T>(string name) => (T)F(name).GetValue(null)!;

    public static void Reset(uint counter)
    {
        foreach (string name in new[] { "tweens", "tweensFinished", "tweensFinishedIds", "tween", "_tweenEmpty", "sequences" }) F(name).SetValue(null, null);
        foreach (string name in new[] { "tweenMaxSearch", "frameRendered" }) F(name).SetValue(null, -1);
        foreach (string name in new[] { "startSearch", "maxTweenReached", "finishedCnt" }) F(name).SetValue(null, 0);
        F("maxTweens").SetValue(null, 4096);
        F("global_counter").SetValue(null, counter);
        (LeanTween.dtEstimated, LeanTween.dtManual, LeanTween.dtActual) = (-1f, 0f, 0f);
        (LTDescr.val, LTDescr.dt, LTDescr.newVect) = (0f, 0f, Vector3.zero);
    }

    public static void Update()
    {
        if (Get<LTDescr[]>("tweens") is not null) LeanTween.update();
    }
}

/// <summary>
/// LeanTween stepped frame by frame: `pre` = {max?, counter?, nodes, cbs}, each step = {dt, sdt?, ops} (the ops,
/// then one frame). A pass records the statics, each searched descr, each node's tweened values and what the
/// callbacks and queries of the step traced, in order (docs/client/UI-PORT.md § Oracle kinds).
/// </summary>
internal sealed partial class TweenKind : IKind
{
    static readonly FieldInfo Diff = typeof(LTDescr).GetField("diff", BindingFlags.Instance | BindingFlags.NonPublic)!;
    static readonly FieldInfo DiffDiv2 = typeof(LTDescr).GetField("diffDiv2", BindingFlags.Instance | BindingFlags.NonPublic)!;

    readonly List<GameObject> _nodes = new();
    readonly List<LTDescr> _started = new();
    readonly List<int> _ids = new();
    readonly List<string> _trace = new();
    JsonElement _cbs;

    public JsonArray Run(JsonElement scenario)
    {
        World.Reset();
        var pre = scenario.GetProperty("pre");
        TweenStatics.Reset(pre.TryGetProperty("counter", out var counter) ? counter.GetUInt32() : 0u);
        World.Update = TweenStatics.Update;
        _cbs = pre.GetProperty("cbs");
        _nodes.Clear();
        _started.Clear();
        _ids.Clear();
        _trace.Clear();
        foreach (var n in pre.GetProperty("nodes").EnumerateArray()) _nodes.Add(Node(n));
        if (pre.TryGetProperty("max", out var max)) LeanTween.init(max.GetInt32());
        var post = new JsonArray();
        foreach (var step in scenario.GetProperty("steps").EnumerateArray())
        {
            World.UnscaledDeltaTime = Floats.Decode(step.GetProperty("dt"));
            World.DeltaTime = step.TryGetProperty("sdt", out var sdt) ? Floats.Decode(sdt) : World.UnscaledDeltaTime;
            foreach (var op in step.GetProperty("ops").EnumerateArray()) Do(op);
            World.Frame();
            post.Add(Snapshot());
        }
        return post;
    }

    static float[] A(JsonElement e) => [.. e.EnumerateArray().Select(Floats.Decode)];

    GameObject Node(JsonElement n)
    {
        var go = new GameObject();
        var rt = (RectTransform)go.transform;
        if (n.TryGetProperty("parent", out var parent)) rt.SetParent(_nodes[parent.GetInt32()].transform, false);
        float[] a = A(n.GetProperty("rt"));
        rt.anchorMin = new Vector2(a[0], a[1]);
        rt.anchorMax = new Vector2(a[2], a[3]);
        rt.pivot = new Vector2(a[4], a[5]);
        rt.sizeDelta = new Vector2(a[6], a[7]);
        rt.anchoredPosition = new Vector2(a[8], a[9]);
        rt.localScale = new Vector3(a[10], a[11], a[12]);
        if (n.TryGetProperty("alpha", out var alpha)) go.AddComponent<CanvasGroup>().alpha = Floats.Decode(alpha);
        return go;
    }

    static string Hex(params float[] values) => string.Concat(values.Select(EaseKind.Hex));

    static string Hex(Vector3 v) => Hex(v.x, v.y, v.z);

    static string Hex(Color c) => Hex(c.r, c.g, c.b, c.a);

    JsonArray Snapshot()
    {
        var pass = new JsonArray();
        int maxSearch = TweenStatics.Get<int>("tweenMaxSearch");
        pass.Add($"s:{maxSearch}:{LeanTween.startSearch}:{TweenStatics.Get<uint>("global_counter")}:{TweenStatics.Get<int>("frameRendered")}:" +
            Hex(LeanTween.dtEstimated, LeanTween.dtActual, LTDescr.val, LTDescr.dt) + Hex(LTDescr.newVect));
        var tweens = TweenStatics.Get<LTDescr[]>("tweens");
        for (int i = 0; tweens is not null && i <= maxSearch && i < tweens.Length; i++) pass.Add($"d{i}:" + Descr(tweens[i]));
        for (int i = 0; i < _nodes.Count; i++)
        {
            var rt = (RectTransform)_nodes[i].transform;
            var group = _nodes[i].GetComponent<CanvasGroup>();
            pass.Add($"n{i}:" + Hex(rt.localScale) + Hex(rt.localPosition) + Hex(rt.anchoredPosition.x, rt.anchoredPosition.y, rt.sizeDelta.x, rt.sizeDelta.y) + (group is null ? "" : Hex(group.alpha)));
        }
        foreach (string t in _trace) pass.Add(t);
        _trace.Clear();
        return pass;
    }

    static string Descr(LTDescr d)
    {
        bool[] flags = [d.toggle, d.useEstimatedTime, d.useFrames, d.useManualTime, d.usesNormalDt, d.hasInitiliazed, d.hasExtraOnCompletes, d.onCompleteOnRepeat, d.onCompleteOnStart, d.hasUpdateCallback];
        var s = new StringBuilder();
        foreach (bool f in flags) s.Append(f ? '1' : '0');
        // A slot never used has no type yet: `reset` leaves the last one in place.
        s.Append($":{d.uniqueId}:{(d.trans is null ? "-" : d.type)}:{(int)d.loopType}:{d.loopCount}:{d.optional.initFrameCount}:");
        s.Append(Hex(d.passed, d.ratioPassed, d.delay, d.time, d.speed, d.direction, d.directionLast, d.overshoot, d.period));
        s.Append(Hex(d.from)).Append(Hex(d.to)).Append(Hex((Vector3)Diff.GetValue(d)!)).Append(Hex((Vector3)DiffDiv2.GetValue(d)!)).Append(Hex(d.optional.point)).Append(Hex(d.optional.axis));
        return s.ToString();
    }

    void Fire(int cb, string args)
    {
        _trace.Add($"c{cb}:{args}");
        if (_cbs.TryGetProperty(cb.ToString(), out var ops))
            foreach (var op in ops.EnumerateArray()) Do(op);
    }

    static string Param(object? p) => p?.ToString() ?? "-";

    Action Cb(int cb) => () => Fire(cb, "");

    Action<object> CbObject(int cb) => p => Fire(cb, "O" + Param(p));

    Action<float> CbFloat(int cb) => v => Fire(cb, "f" + Hex(v));

    Action<float, float> CbRatio(int cb) => (v, r) => Fire(cb, "r" + Hex(v, r));

    Action<float, object> CbFloatObject(int cb) => (v, p) => Fire(cb, "o" + Hex(v) + Param(p));

    Action<Vector2> CbVector2(int cb) => v => Fire(cb, "2" + Hex(v.x, v.y));

    Action<Vector3> CbVector3(int cb) => v => Fire(cb, "v" + Hex(v));

    Action<Vector3, object> CbVector3Object(int cb) => (v, p) => Fire(cb, "w" + Hex(v) + Param(p));

    Action<Color> CbColor(int cb) => c => Fire(cb, "k" + Hex(c));

    Action<Color, object> CbColorObject(int cb) => (c, p) => Fire(cb, "K" + Hex(c) + Param(p));
}
