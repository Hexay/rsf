using System.Reflection;
using System.Text.Json;
using System.Text.Json.Nodes;
using UiNative;
using UnityEngine;
using UnityEngine.UI;

namespace UiOracle;

/// <summary>
/// RectMask2D clipping: every pass runs `ClipperRegistry.Cull` once (no frame, no rebuild). A step is the uGUI
/// step plus `ops` (property writes, method calls) and `moved` (`CanvasRenderer.hasMoved` for the pass). Records,
/// in component order: a mask's canvas rect, root canvas rect, last clip rect, softness and cached clippers; a
/// graphic's parent mask, clip state as its renderer was told, the calls that told it and its culls this pass.
/// </summary>
internal sealed class ClipKind : IKind
{
    const BindingFlags Any = BindingFlags.Instance | BindingFlags.Static | BindingFlags.Public | BindingFlags.NonPublic;

    readonly Dictionary<MaskableGraphic, int> _culls = [];
    readonly Dictionary<MaskableGraphic, int> _calls = [];

    static Type Type(string name) => name is "Canvas" or "CanvasGroup" ? typeof(Canvas).Assembly.GetType("UnityEngine." + name, throwOnError: true)! : ControlKind.Type(name);

    public JsonArray Run(JsonElement scenario)
    {
        // The registry outlives a scenario's objects.
        typeof(ClipperRegistry).GetField("s_Instance", Any)!.SetValue(null, null);
        _culls.Clear();
        _calls.Clear();
        var scene = Scene.Build(scenario.GetProperty("pre").GetProperty("nodes"), Type);
        foreach (var g in scene.Components.SelectMany(list => list).OfType<MaskableGraphic>())
        {
            // The renderer's cull is no store here (get: false), so every cull reaches the listener and no un-cull does.
            g.onCullStateChanged.AddListener(_ => _culls[g] = _culls.GetValueOrDefault(g) + 1);
        }
        scene.Activate();
        // Enable order decides how often a renderer heard of a mask before the first pass; only later calls are recorded.
        foreach (var g in scene.Components.SelectMany(list => list).OfType<MaskableGraphic>()) Calls(g);
        var post = new JsonArray { Pass(scene, true) };
        foreach (var step in scenario.GetProperty("steps").EnumerateArray())
        {
            UguiKind.Apply(scene, step);
            if (step.TryGetProperty("ops", out var ops))
            {
                foreach (var op in ops.EnumerateArray()) ControlKind.Op(scene, scene.Components[op[0].GetInt32()][op[1].GetInt32()], op[2].GetString()!, op[3]);
            }
            post.Add(Pass(scene, !step.TryGetProperty("moved", out var moved) || moved.GetBoolean()));
        }
        return post;
    }

    int Calls(MaskableGraphic g)
    {
        int total = Clips.Of(g.canvasRenderer).Calls;
        int since = total - _calls.GetValueOrDefault(g);
        _calls[g] = total;
        return since;
    }

    static string Hex(Rect r) => Floats.Hex(r.x) + Floats.Hex(r.y) + Floats.Hex(r.width) + Floats.Hex(r.height);

    static T Get<T>(object o, Type declaring, string member) =>
        (T)(declaring.GetField(member, Any) is { } field ? field.GetValue(o) : declaring.GetProperty(member, Any)!.GetValue(o))!;

    static int Node(Scene scene, Component? c) => c == null ? -1 : scene.Objects.IndexOf(c.gameObject);

    JsonArray Pass(Scene scene, bool moved)
    {
        Clips.Moved = moved;
        foreach (var g in _culls.Keys.ToList()) _culls[g] = 0;
        ClipperRegistry.instance.Cull();
        var pass = new JsonArray();
        foreach (var c in scene.Components.SelectMany(list => list))
        {
            switch (c)
            {
                case RectMask2D m:
                    var clippers = Get<List<RectMask2D>>(m, typeof(RectMask2D), "m_Clippers").Select(x => Node(scene, x));
                    pass.Add($"M{Hex(m.canvasRect)}{Hex(Get<Rect>(m, typeof(RectMask2D), "rootCanvasRect"))}{Hex(Get<Rect>(m, typeof(RectMask2D), "m_LastClipRectCanvasSpace"))}{m.softness.x},{m.softness.y};{string.Join(',', clippers)}");
                    break;
                case MaskableGraphic g:
                    var clip = Clips.Of(g.canvasRenderer);
                    string state = (clip.Enabled ? "1" + Hex(clip.Rect) : "0") + Floats.Hex(clip.Softness.x) + Floats.Hex(clip.Softness.y);
                    pass.Add($"G{Node(scene, Get<RectMask2D>(g, typeof(MaskableGraphic), "m_ParentMask"))};{state};{Calls(g)};{_culls.GetValueOrDefault(g)};{Hex(Get<Rect>(g, typeof(MaskableGraphic), "rootCanvasRect"))}");
                    break;
            }
        }
        return pass;
    }
}
