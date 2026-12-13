using System.Reflection;
using System.Text;
using System.Text.Json;
using System.Text.Json.Nodes;
using TMPro;
using UiNative;
using UnityEngine;
using UnityEngine.EventSystems;
using UnityEngine.Events;
using UnityEngine.UI;

namespace UiOracle;

/// <summary>
/// Rust.UI's style controls, judged by what they write. `pre.styles` are StyleAssets the components name by index.
/// A step is the uGUI step plus `ops`, then one frame. A pass records the node rects, one state per component
/// (WritesState), every node's activeSelf, and the trace since the last pass, in order:
/// `n` native calls (SetActive, anchorMin, anchorMax, sizeDelta: every call), `t` text setter calls (every call),
/// `e` UnityEvents raised, `g` / `u` what a poll after each op and each frame found changed on a Graphic / UIGradient.
/// </summary>
internal sealed class WritesKind : IKind
{
    const BindingFlags Any = BindingFlags.Instance | BindingFlags.Public | BindingFlags.NonPublic;

    static readonly Lazy<Assembly> RustUi = new(() => Assembly.Load("Rust.UI"));
    static readonly Lazy<Assembly> UiEffect = new(() => Assembly.Load("UIEffect"));

    readonly List<string> _trace = [];
    readonly Dictionary<object, string> _ids = new(ReferenceEqualityComparer.Instance);
    readonly Dictionary<string, string> _polled = [];

    internal static Type Type(string name) => name switch
    {
        "Canvas" or "CanvasGroup" => typeof(Canvas).Assembly.GetType("UnityEngine." + name, throwOnError: true)!,
        "UIGradient" => UiEffect.Value.GetType("Coffee.UIEffects.UIGradient", throwOnError: true)!,
        "FlexGraphicTransform" => GraphicKind.Type(name),
        _ => typeof(Image).Assembly.GetType("UnityEngine.UI." + name) ?? RustUi.Value.GetType("Rust.UI." + name, throwOnError: true)!,
    };

    public JsonArray Run(JsonElement scenario)
    {
        var pre = scenario.GetProperty("pre");
        var style = RustUi.Value.GetType("Rust.UI.StyleAsset", throwOnError: true)!;
        var nodes = pre.GetProperty("nodes");
        var scene = Scene.Build(nodes, Type, s =>
        {
            var styles = s.Assets[style] = [];
            foreach (var e in pre.GetProperty("styles").EnumerateArray())
            {
                var asset = ScriptableObject.CreateInstance(style);
                Scene.SetFields(asset, e, s);
                styles.Add(asset);
            }
        });
        RustUi.Value.GetType("Rust.UI.RustControl")!.GetField("IsDragging", BindingFlags.Static | BindingFlags.NonPublic)!.SetValue(null, false);
        _trace.Clear();
        _ids.Clear();
        _polled.Clear();
        for (int n = 0; n < scene.Objects.Count; n++)
        {
            // Every node: the name store is keyed by a pointer a later scenario reuses.
            scene.Objects[n].name = nodes[n].TryGetProperty("name", out var name) ? name.GetString()! : "";
            _ids[scene.Objects[n]] = n.ToString();
            var declared = nodes[n].TryGetProperty("c", out var list) ? list.EnumerateArray().ToArray() : [];
            for (int i = 0; i < scene.Components[n].Count; i++)
            {
                var c = scene.Components[n][i];
                _ids[c] = $"{n}.{i}";
                if (c is TMP_Text text && declared[i].TryGetProperty("text", out var shim) && shim.TryGetProperty("s", out var spacing)) text.ShimSpacingOffset = Floats.Decode(spacing);
                if (c.GetType().Assembly == RustUi.Value) Listen(c);
            }
        }
        World.Trace = (o, member, value) => _trace.Add($"n{_ids[o]}:{member}={Text(value)}");
        TMP_Text.ShimTrace = (o, member, value) => _trace.Add($"t{_ids[o]}:{member}={Text(value)}");
        TweenStatics.Reset(0);
        World.Update = TweenStatics.Update;
        // Rust.Application.Startup sets it when the player loads; StyleAsset.ShouldTween reads it.
        Assembly.Load("Rust.Global").GetType("Rust.Application", throwOnError: true)!.GetField("isPlaying")!.SetValue(null, true);
        World.UnscaledDeltaTime = World.DeltaTime = Floats.Decode(pre.GetProperty("dt"));
        scene.Activate();
        Poll(scene);
        var post = new JsonArray { Pass(scene) };
        foreach (var step in scenario.GetProperty("steps").EnumerateArray())
        {
            World.UnscaledDeltaTime = Floats.Decode(step.GetProperty("dt"));
            World.DeltaTime = step.TryGetProperty("sdt", out var sdt) ? Floats.Decode(sdt) : World.UnscaledDeltaTime;
            UguiKind.Apply(scene, step);
            Poll(scene);
            if (step.TryGetProperty("ops", out var ops))
            {
                foreach (var op in ops.EnumerateArray())
                {
                    Op(scene, scene.Components[op[0].GetInt32()][op[1].GetInt32()], op[2].GetString()!, op[3]);
                    Poll(scene);
                }
            }
            post.Add(Pass(scene));
        }
        TMP_Text.ShimTrace = null;
        return post;
    }

    /// Serialized UnityEvents exist on a loaded component; each one reports its invocations.
    void Listen(Component c)
    {
        for (var t = c.GetType(); t is not null && t.Assembly == RustUi.Value; t = t.BaseType)
        {
            foreach (var f in t.GetFields(Any | BindingFlags.DeclaredOnly).Where(f => typeof(UnityEventBase).IsAssignableFrom(f.FieldType)))
            {
                if (f.GetValue(c) is null) f.SetValue(c, Activator.CreateInstance(f.FieldType));
                string id = $"e{_ids[c]}:{f.Name}";
                switch (f.GetValue(c))
                {
                    case UnityEvent e: e.AddListener(() => _trace.Add(id)); break;
                    case UnityEvent<bool> e: e.AddListener(v => _trace.Add($"{id}={(v ? 1 : 0)}")); break;
                    case UnityEvent<float> e: e.AddListener(v => _trace.Add($"{id}={Floats.Hex(v)}")); break;
                }
            }
        }
    }

    static string Text(object value) => value switch
    {
        bool b => b ? "1" : "0",
        float f => Floats.Hex(f),
        Vector2 v => Floats.Hex(v.x) + Floats.Hex(v.y),
        Vector4 v => Floats.Hex(v.x) + Floats.Hex(v.y) + Floats.Hex(v.z) + Floats.Hex(v.w),
        Color c => Floats.Hex(c.r) + Floats.Hex(c.g) + Floats.Hex(c.b) + Floats.Hex(c.a),
        string s => string.Join(".", s.Select(ch => ((int)ch).ToString("x"))),
        _ => throw new ArgumentException("no trace form for " + value?.GetType()),
    };

    static void Op(Scene scene, Component c, string member, JsonElement arg)
    {
        if (member == "IsDragging")
        {
            c.GetType().GetField(member, BindingFlags.Static | BindingFlags.NonPublic | BindingFlags.FlattenHierarchy)!.SetValue(null, arg.GetBoolean());
            return;
        }
        // A derived getter-only override (RustToggle.Styles) hides the base setter from GetProperty.
        for (var t = c.GetType(); t is not null; t = t.BaseType)
        {
            if (t.GetProperty(member, Any | BindingFlags.DeclaredOnly) is { CanWrite: true } p)
            {
                p.SetValue(c, Scene.Value(p.PropertyType, arg, scene));
                return;
            }
        }
        int arity = arg.ValueKind switch { JsonValueKind.Null => 0, JsonValueKind.Array => arg.GetArrayLength(), _ => 1 };
        var m = c.GetType().GetMethods(Any).Single(x => x.Name == member && x.GetParameters().Length == arity);
        var parameters = m.GetParameters();
        if (arity == 1 && parameters[0].ParameterType == typeof(PointerEventData))
        {
            // A number is the button; an object carries the screen position (`pos`) of a left press or drag.
            var data = new PointerEventData(null);
            if (arg.ValueKind == JsonValueKind.Object) data.position = Scene.Vec(arg.GetProperty("pos"));
            else data.button = (PointerEventData.InputButton)arg.GetInt32();
            m.Invoke(c, [data]);
            return;
        }
        m.Invoke(c, [.. parameters.Select((x, i) => Scene.Value(x.ParameterType, arity == 1 ? arg : arg[i], scene))]);
    }

    /// What changed since the last poll on a real Graphic (colour, fillAmount) or on a node's UIGradient, in node order.
    void Poll(Scene scene)
    {
        void Changed(string id, string value)
        {
            if (_polled.GetValueOrDefault(id) == value) return;
            _polled[id] = value;
            _trace.Add($"{id}={value}");
        }
        for (int n = 0; n < scene.Objects.Count; n++)
        {
            foreach (var c in scene.Components[n])
            {
                if (c is not Graphic g || c is TMP_Text) continue;
                Changed($"g{_ids[c]}:color", Text(g.color));
                if (c is Image image) Changed($"g{_ids[c]}:fill", Text(image.fillAmount));
            }
            if (WritesState.Gradient(scene.Objects[n]) is { } gradient) Changed($"u{n}", gradient);
        }
    }

    JsonArray Pass(Scene scene)
    {
        var pass = UguiKind.Pass(scene);
        Poll(scene);
        foreach (var c in scene.Components.SelectMany(list => list))
        {
            if (WritesState.Of(c) is { } state) pass.Add(state);
        }
        pass.Add(string.Concat(scene.Objects.Select(o => o.activeSelf ? '1' : '0')));
        pass.Add(string.Join(",", _trace));
        _trace.Clear();
        return pass;
    }
}

/// <summary>The per-component state strings of a `writes` pass.</summary>
internal static class WritesState
{
    const BindingFlags Any = BindingFlags.Instance | BindingFlags.Public | BindingFlags.NonPublic;

    static object? Get(object o, string member)
    {
        for (var t = o.GetType(); t is not null; t = t.BaseType)
        {
            if (t.GetField(member, Any | BindingFlags.DeclaredOnly) is { } f) return f.GetValue(o);
            if (t.GetProperty(member, Any | BindingFlags.DeclaredOnly) is { CanRead: true } p) return p.GetValue(o);
        }
        return null;
    }

    static string Hex(Color c) => Floats.Hex(c.r) + Floats.Hex(c.g) + Floats.Hex(c.b) + Floats.Hex(c.a);

    /// enabled, direction, color1, color2, offset of the object's UIGradient (RustButton adds one at run time).
    public static string? Gradient(GameObject o)
    {
        var g = (Behaviour)o.GetComponent(WritesKind.Type("UIGradient"));
        if (g == null) return null;
        return $"{(g.enabled ? 1 : 0)}{(int)Get(g, "direction")!}{Hex((Color)Get(g, "color1")!)}{Hex((Color)Get(g, "color2")!)}{Floats.Hex((float)Get(g, "offset")!)}";
    }

    /// RustControl: CurrentState (+ RustToggle.Value; RustSlider.ValueInternal, lastCallbackValue); a text: colour, margin; a Graphic: colour (+ Image.fillAmount).
    public static string? Of(Component c)
    {
        if (Get(c, "CurrentState") is { } state)
        {
            var s = new StringBuilder().Append((int)state);
            if (c.GetType().Name == "RustToggle") s.Append((bool)Get(c, "Value")! ? ":1" : ":0");
            if (c.GetType().Name == "RustSlider") s.Append(':').Append(Floats.Hex((float)Get(c, "ValueInternal")!)).Append(Floats.Hex((float)Get(c, "lastCallbackValue")!));
            return s.ToString();
        }
        switch (c)
        {
            case TMP_Text t:
                var m = t.margin;
                return Hex(t.color) + Floats.Hex(m.x) + Floats.Hex(m.y) + Floats.Hex(m.z) + Floats.Hex(m.w);
            case Image i:
                return Hex(i.color) + Floats.Hex(i.fillAmount);
            case Graphic g:
                return Hex(g.color);
            default:
                return null;
        }
    }
}
