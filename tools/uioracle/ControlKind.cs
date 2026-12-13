using System.Reflection;
using System.Text;
using System.Text.Json;
using System.Text.Json.Nodes;
using UnityEngine;
using UnityEngine.UI;

namespace UiOracle;

/// <summary>
/// UnityEngine.UI's value controls (Slider, Scrollbar, Toggle, ToggleGroup): a step is the uGUI step plus
/// `ops` ([node, component, member, argument]: a property write or a call), then one frame. A pass records the
/// node rects, one state string per control and the value-changed events raised since the last pass.
/// </summary>
internal sealed class ControlKind : IKind
{
    const BindingFlags Any = BindingFlags.Instance | BindingFlags.Public | BindingFlags.NonPublic;

    readonly List<string> _events = [];

    internal static Type Type(string name) => typeof(Slider).Assembly.GetType("UnityEngine.UI." + name, throwOnError: true)!;

    public JsonArray Run(JsonElement scenario)
    {
        var scene = Scene.Build(scenario.GetProperty("pre").GetProperty("nodes"), Type);
        _events.Clear();
        for (int n = 0; n < scene.Components.Count; n++)
        {
            foreach (var c in scene.Components[n]) Listen(c, n);
        }
        scene.Activate();
        var post = new JsonArray { Pass(scene) };
        foreach (var step in scenario.GetProperty("steps").EnumerateArray())
        {
            UguiKind.Apply(scene, step);
            if (step.TryGetProperty("ops", out var ops))
            {
                foreach (var op in ops.EnumerateArray()) Op(scene, scene.Components[op[0].GetInt32()][op[1].GetInt32()], op[2].GetString()!, op[3]);
            }
            post.Add(Pass(scene));
        }
        return post;
    }

    void Listen(Component c, int node)
    {
        switch (c)
        {
            case Slider s: s.onValueChanged.AddListener(v => _events.Add($"{node}={Floats.Hex(v)}")); break;
            case Scrollbar s: s.onValueChanged.AddListener(v => _events.Add($"{node}={Floats.Hex(v)}")); break;
            case Toggle t: t.onValueChanged.AddListener(v => _events.Add($"{node}={(v ? 1 : 0)}")); break;
        }
    }

    /// A member of the control by its C# name: a settable property takes the argument, a method is called with it (null = no argument).
    internal static void Op(Scene scene, Component c, string member, JsonElement arg)
    {
        if (c.GetType().GetProperty(member, Any) is { CanWrite: true } p)
        {
            p.SetValue(c, Scene.Value(p.PropertyType, arg, scene));
            return;
        }
        if (c.GetType().GetField(member, BindingFlags.Instance | BindingFlags.Public) is { } field)
        {
            field.SetValue(c, Scene.Value(field.FieldType, arg, scene));
            return;
        }
        var m = c.GetType().GetMethods(Any).Single(x => x.Name == member && x.GetParameters().Length == (arg.ValueKind == JsonValueKind.Null ? 0 : 1));
        if (arg.ValueKind == JsonValueKind.Null) m.Invoke(c, null);
        // An event handler that never reads its event data (Toggle.OnSubmit) gets none.
        else if (m.GetParameters()[0].ParameterType.Namespace == "UnityEngine.EventSystems") m.Invoke(c, [null]);
        else m.Invoke(c, [Scene.Value(m.GetParameters()[0].ParameterType, arg, scene)]);
    }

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

    static string? State(Component c)
    {
        var s = new StringBuilder();
        switch (c)
        {
            case Slider x:
                s.Append(Floats.Hex((float)Scene.Field(typeof(Slider), "m_Value")!.GetValue(x)!)).Append(Floats.Hex(x.value)).Append(Floats.Hex(x.normalizedValue));
                break;
            case Scrollbar x:
                s.Append(Floats.Hex((float)Scene.Field(typeof(Scrollbar), "m_Value")!.GetValue(x)!)).Append(Floats.Hex(x.value)).Append(Floats.Hex(x.size)).Append(x.numberOfSteps);
                break;
            case Toggle x:
                s.Append(x.isOn ? '1' : '0');
                break;
            case Image x:
                s.Append(Floats.Hex(x.fillAmount)).Append((int)x.type);
                break;
            case ToggleGroup x:
                s.Append(x.AnyTogglesOn() ? '1' : '0').Append(((System.Collections.ICollection)Scene.Field(typeof(ToggleGroup), "m_Toggles")!.GetValue(x)!).Count);
                break;
            default:
                return null;
        }
        return s.ToString();
    }
}
