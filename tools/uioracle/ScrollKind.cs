using System.Text;
using System.Text.Json;
using System.Text.Json.Nodes;
using UiNative;
using UnityEngine;
using UnityEngine.EventSystems;
using UnityEngine.UI;

namespace UiOracle;

/// <summary>
/// ScrollRect among scrollbars and layout components: the control step plus `dt` (the frame's
/// Time.unscaledDeltaTime; `pre.dt` for the first frame) and `OnScroll` with a scroll delta. A pass records
/// the node rects, one state per ScrollRect / Scrollbar, every node's activeSelf and the events raised.
/// `pre.statics` sets ScrollRect's static tuning fields (reset to their initializers otherwise).
/// </summary>
internal sealed class ScrollKind : IKind
{
    static readonly (string Name, float Initial)[] Tuning = [("GlobalSensitivity", 1f), ("ScrollSpeed", 150f), ("ScrollDecay", 0.0001f), ("ScrollMaxVelocity", 8000f)];

    readonly List<string> _events = [];

    public JsonArray Run(JsonElement scenario)
    {
        var pre = scenario.GetProperty("pre");
        foreach (var (name, initial) in Tuning)
        {
            float value = pre.TryGetProperty("statics", out var statics) && statics.TryGetProperty(name, out var v) ? Floats.Decode(v) : initial;
            typeof(ScrollRect).GetField(name)!.SetValue(null, value);
        }
        var scene = Scene.Build(pre.GetProperty("nodes"), ControlKind.Type);
        _events.Clear();
        for (int n = 0; n < scene.Components.Count; n++)
        {
            foreach (var c in scene.Components[n]) Listen(c, n);
        }
        scene.Activate();
        var post = new JsonArray { Pass(scene, pre) };
        foreach (var step in scenario.GetProperty("steps").EnumerateArray())
        {
            UguiKind.Apply(scene, step);
            if (step.TryGetProperty("ops", out var ops))
            {
                foreach (var op in ops.EnumerateArray())
                {
                    var c = scene.Components[op[0].GetInt32()][op[1].GetInt32()];
                    if (op[2].GetString() == "OnScroll") ((ScrollRect)c).OnScroll(new PointerEventData(null) { scrollDelta = Scene.Vec(op[3]) });
                    else ControlKind.Op(scene, c, op[2].GetString()!, op[3]);
                }
            }
            post.Add(Pass(scene, step));
        }
        return post;
    }

    void Listen(Component c, int node)
    {
        switch (c)
        {
            case Scrollbar s: s.onValueChanged.AddListener(v => _events.Add($"{node}={Floats.Hex(v)}")); break;
            case ScrollRect s: s.onValueChanged.AddListener(v => _events.Add($"{node}={Floats.Hex(v.x)}{Floats.Hex(v.y)}")); break;
        }
    }

    JsonArray Pass(Scene scene, JsonElement at)
    {
        World.UnscaledDeltaTime = at.TryGetProperty("dt", out var dt) ? Floats.Decode(dt) : 0f;
        var pass = UguiKind.Pass(scene);
        foreach (var c in scene.Components.SelectMany(list => list))
        {
            if (State(c) is { } state) pass.Add(state);
        }
        pass.Add(string.Concat(scene.Objects.Select(g => g.activeSelf ? '1' : '0')));
        pass.Add(string.Join(",", _events));
        _events.Clear();
        return pass;
    }

    static T Private<T>(ScrollRect s, string field) => (T)Scene.Field(typeof(ScrollRect), field)!.GetValue(s)!;

    /// Private fields, read without the getters: `normalizedPosition` would run UpdateBounds.
    static string? State(Component c)
    {
        var s = new StringBuilder();
        void V(params float[] values)
        {
            foreach (float v in values) s.Append(Floats.Hex(v));
        }
        void B(Bounds b) => V(b.center.x, b.center.y, b.center.z, b.extents.x, b.extents.y, b.extents.z);
        switch (c)
        {
            case ScrollRect x:
                V(x.velocity.x, x.velocity.y);
                B(Private<Bounds>(x, "m_ContentBounds"));
                B(Private<Bounds>(x, "m_ViewBounds"));
                var prev = Private<Vector2>(x, "m_PrevPosition");
                V(prev.x, prev.y, Private<float>(x, "m_HSliderHeight"), Private<float>(x, "m_VSliderWidth"));
                foreach (string flag in new[] { "m_HasRebuiltLayout", "m_HSliderExpand", "m_VSliderExpand", "m_Scrolling", "m_ScrollWheelVelocity" }) s.Append(Private<bool>(x, flag) ? '1' : '0');
                break;
            case Scrollbar x:
                V((float)Scene.Field(typeof(Scrollbar), "m_Value")!.GetValue(x)!, x.value, x.size);
                break;
            default:
                return null;
        }
        return s.ToString();
    }
}
