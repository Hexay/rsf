using System.Reflection;
using System.Text.Json;
using System.Text.Json.Nodes;
using UiNative;
using UnityEngine;

namespace UiOracle;

/// <summary>
/// Facepunch.Flexbox's FlexTransition: `pre` = a flex scene + {transitions: [{n, play, defs: [{o, f}]}]}, each
/// step = {dt, sdt?, size?, dirty?, ops}: the ops, LeanTween's update, then the flex kind's pass. A pass adds to
/// the flex records each node's scale (and a FlexElement's tweened fields), each transition's state and
/// LeanTween's search bound and running count, then what the ops traced (docs/client/UI-PORT.md § Oracle kinds).
/// </summary>
internal sealed class TransitionKind : IKind
{
    readonly FlexKind _flex = new();
    readonly Assembly _assembly = Assembly.Load(new AssemblyName("Facepunch.Flexbox"));
    readonly List<Behaviour> _transitions = [];
    readonly List<string> _trace = [];

    Type Type(string name) => _assembly.GetType("Facepunch.Flexbox." + name, throwOnError: true)!;

    public JsonArray Run(JsonElement scenario)
    {
        var pre = scenario.GetProperty("pre");
        var scene = Scene.Build(pre.GetProperty("nodes"), _flex.Type);
        TweenStatics.Reset(0);
        _transitions.Clear();
        _trace.Clear();
        var type = Type("FlexTransition");
        var definition = type.GetNestedType("Definition")!;
        foreach (var t in pre.GetProperty("transitions").EnumerateArray())
        {
            var c = (Behaviour)scene.Objects[t.GetProperty("n").GetInt32()].AddComponent(type);
            Scene.Field(type, "_playOnAwake")!.SetValue(c, t.GetProperty("play").GetBoolean());
            var defs = t.GetProperty("defs");
            var array = Array.CreateInstance(definition, defs.GetArrayLength());
            for (int i = 0; i < array.Length; i++)
            {
                object boxed = Activator.CreateInstance(definition)!;
                Scene.SetFields(boxed, defs[i].GetProperty("f"));
                int o = defs[i].GetProperty("o").GetInt32();
                definition.GetField("Object")!.SetValue(boxed, o >= 0 ? scene.Components[o].FirstOrDefault() : null);
                array.SetValue(boxed, i);
            }
            type.GetField("Transitions")!.SetValue(c, array);
            if (t.TryGetProperty("enabled", out var on) && !on.GetBoolean()) c.enabled = false;
            _transitions.Add(c);
        }
        scene.Activate();
        var post = new JsonArray { Pass(scene) };
        foreach (var step in scenario.GetProperty("steps").EnumerateArray())
        {
            World.UnscaledDeltaTime = Floats.Decode(step.GetProperty("dt"));
            World.DeltaTime = step.TryGetProperty("sdt", out var sdt) ? Floats.Decode(sdt) : World.UnscaledDeltaTime;
            _flex.Apply(scene, step);
            foreach (var op in step.GetProperty("ops").EnumerateArray()) Do(op);
            World.FrameCount++;
            TweenStatics.Update();
            post.Add(Pass(scene));
        }
        return post;
    }

    void Do(JsonElement op)
    {
        var c = _transitions[op[0].GetInt32()];
        string name = op[1].GetString()!;
        switch (name)
        {
            case "enabled": c.enabled = op[2].GetBoolean(); break;
            case "time": _trace.Add("T" + Floats.Hex((float)c.GetType().GetMethod("GetTransitionTime")!.Invoke(c, null)!)); break;
            case "SwitchState2": c.GetType().GetMethod("SwitchState", [typeof(bool), typeof(bool)])!.Invoke(c, [op[2].GetBoolean(), op[3].GetBoolean()]); break;
            case "SwitchState": c.GetType().GetMethod("SwitchState", [typeof(bool)])!.Invoke(c, [op[2].GetBoolean()]); break;
            default: c.GetType().GetMethod(name, System.Type.EmptyTypes)!.Invoke(c, null); break;
        }
    }

    static string Hex(params float[] values) => string.Concat(values.Select(Floats.Hex));

    static T Get<T>(object o, string field) => (T)Scene.Field(o.GetType(), field)!.GetValue(o)!;

    JsonArray Pass(Scene scene)
    {
        var pass = _flex.Pass(scene);
        for (int i = 0; i < scene.Objects.Count; i++)
        {
            var scale = scene.Rect(i).localScale;
            string s = "p" + Hex(scale.x, scale.y, scale.z);
            if (scene.Components[i].FirstOrDefault() is { } c && c.GetType().Name == "FlexElement")
            {
                object padding = Get<object>(c, "Padding");
                s += Hex(Get<float>(padding, "left"), Get<float>(padding, "right"), Get<float>(padding, "top"), Get<float>(padding, "bottom"), Get<float>(c, "Gap"));
                foreach (string length in new[] { "MinWidth", "MinHeight", "MaxWidth", "MaxHeight" }) s += Hex(Get<float>(Get<object>(c, length), "Value"));
            }
            if (scene.Components[i].FirstOrDefault() is TMPro.TMP_Text text) s += Hex(text.color.r, text.color.g, text.color.b, text.color.a);
            pass.Add(s);
        }
        foreach (var t in _transitions)
            pass.Add($"t{(Get<bool>(t, "_currentState") ? 1 : 0)}{(Get<bool>(t, "_hasSwitchedState") ? 1 : 0)}{Get<List<int>>(t, "_pendingIds").Count}");
        var tweens = TweenStatics.Get<LTDescr[]>("tweens");
        pass.Add(tweens is null ? "s-" : $"s{TweenStatics.Get<int>("tweenMaxSearch")}:{LeanTween.tweensRunning}");
        foreach (string t in _trace) pass.Add(t);
        _trace.Clear();
        return pass;
    }
}
