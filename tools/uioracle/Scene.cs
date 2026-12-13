using System.Reflection;
using System.Text.Json;
using TMPro;
using UiNative;
using UnityEngine;

namespace UiOracle;

/// <summary>A scenario's `pre.nodes` built on the overlay through Unity's own API; serialized fields set by their C# names.</summary>
internal sealed class Scene
{
    const BindingFlags Any = BindingFlags.Instance | BindingFlags.Public | BindingFlags.NonPublic;

    public readonly List<GameObject> Objects = [];

    /// Per node, the components the scenario declares, in order.
    public readonly List<List<Component>> Components = [];

    /// Assets a field names by index (-1 = none), per field type; a kind fills it from `pre` through Build's `assets`.
    public readonly Dictionary<Type, List<UnityEngine.Object>> Assets = [];

    public RectTransform Rect(int node) => (RectTransform)Objects[node].transform;

    /// A node carries one component inline (`t`, `f`, `set`, `enabled`, `text`) or a list of such under `c`. `set` writes
    /// properties, for a component whose state is native (CanvasGroup).
    public static Scene Build(JsonElement nodes, Func<string, Type> type, Action<Scene>? assets = null)
    {
        World.Reset();
        var scene = new Scene();
        assets?.Invoke(scene);
        var fields = new List<(Component, JsonElement)>();
        Component Add(GameObject go, JsonElement e)
        {
            var c = go.AddComponent(type(e.GetProperty("t").GetString()!));
            if (e.TryGetProperty("f", out var f)) fields.Add((c, f));
            if (e.TryGetProperty("set", out var set))
            {
                foreach (var p in set.EnumerateObject())
                {
                    var property = c.GetType().GetProperty(p.Name)!;
                    property.SetValue(c, Value(property.PropertyType, p.Value, scene));
                }
            }
            if (e.TryGetProperty("enabled", out var enabled)) ((Behaviour)c).enabled = enabled.GetBoolean();
            if (e.TryGetProperty("text", out var text))
            {
                ((TMP_Text)c).ShimTextWidth = Floats.Decode(text.GetProperty("w"));
                ((TMP_Text)c).ShimLineHeight = Floats.Decode(text.GetProperty("h"));
            }
            return c;
        }
        foreach (var n in nodes.EnumerateArray())
        {
            var go = new GameObject();
            int parent = n.GetProperty("p").GetInt32();
            if (parent >= 0) go.transform.SetParent(scene.Objects[parent].transform, false);
            if (n.TryGetProperty("active", out var active)) go.SetActive(active.GetBoolean());
            if (n.TryGetProperty("rt", out var rt)) SetRect((RectTransform)go.transform, rt);
            var components = new List<Component>();
            if (n.TryGetProperty("t", out _)) components.Add(Add(go, n));
            if (n.TryGetProperty("c", out var list))
            {
                foreach (var c in list.EnumerateArray()) components.Add(Add(go, c));
            }
            scene.Objects.Add(go);
            scene.Components.Add(components);
        }
        // After every node exists: a field may name a later node (nothing is live yet, so the order is free).
        foreach (var (c, f) in fields) SetFields(c, f, scene);
        return scene;
    }

    public void Activate()
    {
        foreach (var go in Objects.Where(g => g.transform.parent is null)) World.Activate(go);
    }

    public static void SetRect(RectTransform rt, JsonElement e)
    {
        foreach (var p in e.EnumerateObject())
        {
            var v = Vec(p.Value);
            switch (p.Name)
            {
                case "anchorMin": rt.anchorMin = v; break;
                case "anchorMax": rt.anchorMax = v; break;
                case "pivot": rt.pivot = v; break;
                case "sizeDelta": rt.sizeDelta = v; break;
                case "anchoredPosition": rt.anchoredPosition = v; break;
                case "localScale": rt.localScale = new Vector3(v.x, v.y, 1f); break;
                default: throw new ArgumentException("rt." + p.Name);
            }
        }
    }

    public static Vector2 Vec(JsonElement e) => new(Floats.Decode(e[0]), Floats.Decode(e[1]));

    public static FieldInfo? Field(Type? type, string name)
    {
        for (; type is not null; type = type.BaseType)
        {
            if (type.GetField(name, Any | BindingFlags.DeclaredOnly) is { } f) return f;
        }
        return null;
    }

    /// `scene`: what a RectTransform[] field's node indices refer to.
    public static void SetFields(object target, JsonElement e, Scene? scene = null)
    {
        foreach (var p in e.EnumerateObject())
        {
            var f = Field(target.GetType(), p.Name) ?? throw new ArgumentException($"{target.GetType().Name} has no field {p.Name}");
            f.SetValue(target, Value(f.FieldType, p.Value, scene));
        }
    }

    public static object Value(Type type, JsonElement e, Scene? scene)
    {
        if (scene is not null && scene.Assets.TryGetValue(type, out var assets)) return e.GetInt32() is var asset && asset >= 0 ? assets[asset] : null!;
        if (type == typeof(RectTransform[])) return e.EnumerateArray().Select(i => i.GetInt32() is var node && node >= 0 ? scene!.Rect(node) : null).ToArray();
        if (type == typeof(GameObject)) return e.GetInt32() is var go && go >= 0 ? scene!.Objects[go] : null!;
        if (type == typeof(RectTransform) || type == typeof(Transform)) return e.GetInt32() is var at && at >= 0 ? scene!.Rect(at) : null!;
        if (type.IsArray && typeof(Component).IsAssignableFrom(type.GetElementType()))
        {
            var items = Array.CreateInstance(type.GetElementType()!, e.GetArrayLength());
            for (int i = 0; i < items.Length; i++) items.SetValue(Value(type.GetElementType()!, e[i], scene), i);
            return items;
        }
        // A reference to a component: [node, index in the node's declared components], or -1.
        if (typeof(Component).IsAssignableFrom(type)) return e.ValueKind == JsonValueKind.Array ? scene!.Components[e[0].GetInt32()][e[1].GetInt32()] : null!;
        if (type == typeof(AnimationCurve)) return new AnimationCurve([.. e.EnumerateArray().Select(k => new Keyframe(Floats.Decode(k[0]), Floats.Decode(k[1]), Floats.Decode(k[2]), Floats.Decode(k[3])))]);
        if (type == typeof(float)) return Floats.Decode(e);
        if (type == typeof(int)) return e.GetInt32();
        if (type == typeof(bool)) return e.GetBoolean();
        if (type.IsEnum) return Enum.ToObject(type, e.GetInt32());
        if (type == typeof(RectOffset)) return new RectOffset(e.GetProperty("left").GetInt32(), e.GetProperty("right").GetInt32(), e.GetProperty("top").GetInt32(), e.GetProperty("bottom").GetInt32());
        if (!type.IsValueType && !type.IsSerializable) throw new ArgumentException("no JSON form for " + type);
        object boxed = Activator.CreateInstance(type)!;
        SetFields(boxed, e, scene);
        return boxed;
    }
}
