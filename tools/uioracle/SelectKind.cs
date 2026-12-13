using System.Reflection;
using System.Text;
using System.Text.Json;
using System.Text.Json.Nodes;
using UiNative;
using UnityEngine;
using UnityEngine.EventSystems;
using UnityEngine.UI;

namespace UiOracle;

/// <summary>
/// Selectable's state machine and the colour tween it drives on its target graphic. A step sets `dt` (the
/// frame's Time.unscaledDeltaTime, read by coroutines the ops start too), applies the uGUI step and its `ops`,
/// then runs one frame. A pass records the node rects, per Graphic the canvas renderer's colour, per
/// Selectable its pointer / selection flags and state, then the Button clicks raised.
/// </summary>
internal sealed class SelectKind : IKind
{
    const BindingFlags Any = BindingFlags.Instance | BindingFlags.Public | BindingFlags.NonPublic;

    readonly List<string> _events = [];

    static Type Type(string name) => name is "Canvas" or "CanvasGroup" ? typeof(Canvas).Assembly.GetType("UnityEngine." + name, throwOnError: true)! : ControlKind.Type(name);

    public JsonArray Run(JsonElement scenario)
    {
        var pre = scenario.GetProperty("pre");
        var scene = Scene.Build(pre.GetProperty("nodes"), Type);
        _events.Clear();
        for (int n = 0; n < scene.Components.Count; n++)
        {
            int node = n;
            foreach (var c in scene.Components[n])
            {
                if (c is Button b) b.onClick.AddListener(() => _events.Add(node.ToString()));
                if (c is Toggle t) t.onValueChanged.AddListener(v => _events.Add($"{node}={(v ? 1 : 0)}"));
            }
        }
        World.UnscaledDeltaTime = Floats.Decode(pre.GetProperty("dt"));
        scene.Activate();
        var post = new JsonArray { Pass(scene) };
        foreach (var step in scenario.GetProperty("steps").EnumerateArray())
        {
            World.UnscaledDeltaTime = Floats.Decode(step.GetProperty("dt"));
            UguiKind.Apply(scene, step);
            if (step.TryGetProperty("ops", out var ops))
            {
                foreach (var op in ops.EnumerateArray()) Op(scene, scene.Components[op[0].GetInt32()][op[1].GetInt32()], op[2].GetString()!, op[3]);
            }
            post.Add(Pass(scene));
        }
        return post;
    }

    static void Op(Scene scene, Component c, string member, JsonElement arg)
    {
        switch (member)
        {
            case "OnPointerDown": ((Selectable)c).OnPointerDown(Pointer(arg)); break;
            case "OnPointerUp": ((Selectable)c).OnPointerUp(Pointer(arg)); break;
            case "OnPointerClick": ((IPointerClickHandler)c).OnPointerClick(Pointer(arg)); break;
            case "CrossFadeColor": ((Graphic)c).CrossFadeColor((Color)Scene.Value(typeof(Color), arg[0], scene), Floats.Decode(arg[1]), true, arg[2].GetBoolean(), arg[3].GetBoolean()); break;
            case "CrossFadeAlpha": ((Graphic)c).CrossFadeAlpha(Floats.Decode(arg[0]), Floats.Decode(arg[1]), true); break;
            default: ControlKind.Op(scene, c, member, arg); break;
        }
    }

    static PointerEventData Pointer(JsonElement button) => new(null) { button = (PointerEventData.InputButton)button.GetInt32() };

    JsonArray Pass(Scene scene)
    {
        var pass = UguiKind.Pass(scene);
        foreach (var c in scene.Components.SelectMany(list => list))
        {
            if (State(c) is { } state) pass.Add(state);
        }
        pass.Add(string.Join(",", _events));
        _events.Clear();
        return pass;
    }

    static T Member<T>(Selectable s, string property) => (T)typeof(Selectable).GetProperty(property, Any)!.GetValue(s)!;

    static string? State(Component c)
    {
        switch (c)
        {
            case Graphic g:
                var color = g.canvasRenderer.GetColor();
                return Floats.Hex(color.r) + Floats.Hex(color.g) + Floats.Hex(color.b) + Floats.Hex(color.a);
            case Selectable s:
                var b = new StringBuilder();
                foreach (string flag in new[] { "isPointerInside", "isPointerDown", "hasSelection" }) b.Append(Member<bool>(s, flag) ? '1' : '0');
                b.Append((bool)Scene.Field(typeof(Selectable), "m_GroupsAllowInteraction")!.GetValue(s)! ? '1' : '0');
                b.Append(s.IsInteractable() ? '1' : '0').Append((int)typeof(Selectable).GetProperty("currentSelectionState", Any)!.GetValue(s)!);
                if (s is Toggle toggle) b.Append(toggle.isOn ? '1' : '0');
                return b.ToString();
            default:
                return null;
        }
    }
}
