using System.Text;
using System.Text.Json;
using System.Text.Json.Nodes;
using UiNative;
using UnityEngine;
using UnityEngine.UI;

namespace UiOracle;

/// <summary>UnityEngine.UI layout: the install's LayoutRebuilder / CanvasUpdateRegistry, one frame per pass.</summary>
internal sealed class UguiKind : IKind
{
    static readonly Lazy<System.Reflection.Assembly> RustUi = new(() => System.Reflection.Assembly.Load("Rust.UI"));

    static Type Type(string name) =>
        typeof(LayoutRebuilder).Assembly.GetType("UnityEngine.UI." + name) ?? RustUi.Value.GetType("Rust.UI." + name, throwOnError: true)!;

    public JsonArray Run(JsonElement scenario)
    {
        var scene = Scene.Build(scenario.GetProperty("pre").GetProperty("nodes"), Type);
        scene.Activate();
        var post = new JsonArray { Pass(scene) };
        foreach (var step in scenario.GetProperty("steps").EnumerateArray())
        {
            Apply(scene, step);
            post.Add(Pass(scene));
        }
        return post;
    }

    /// A step's hierarchy half, in this fixed order: rt, active, enabled, sibling, parent, dirty.
    public static void Apply(Scene scene, JsonElement step)
    {
        void Each(string key, Action<JsonElement> apply)
        {
            if (!step.TryGetProperty(key, out var list)) return;
            foreach (var e in list.EnumerateArray()) apply(e);
        }
        Each("rt", r => Scene.SetRect(scene.Rect(r[0].GetInt32()), r[1]));
        Each("active", a => scene.Objects[a[0].GetInt32()].SetActive(a[1].GetInt32() != 0));
        Each("enabled", e => ((Behaviour)scene.Components[e[0].GetInt32()][e[1].GetInt32()]).enabled = e[2].GetInt32() != 0);
        Each("sibling", s => scene.Rect(s[0].GetInt32()).SetSiblingIndex(s[1].GetInt32()));
        Each("parent", p => scene.Rect(p[0].GetInt32()).SetParent(p[1].GetInt32() is var to && to >= 0 ? scene.Rect(to) : null, false));
        Each("dirty", i => LayoutRebuilder.MarkLayoutForRebuild(scene.Rect(i.GetInt32())));
    }

    public static JsonArray Pass(Scene scene)
    {
        World.Frame();
        var nodes = new JsonArray();
        for (int i = 0; i < scene.Objects.Count; i++) nodes.Add(Snapshot(scene.Rect(i), scene.Components[i]));
        return nodes;
    }

    /// 18 floats (anchoredPosition, sizeDelta, anchorMin, anchorMax, rect, LayoutUtility min / preferred / flexible) + one enabled flag per component.
    public static string Snapshot(RectTransform rt, List<Component> components)
    {
        var s = new StringBuilder(150);
        void V(Vector2 v) => s.Append(Floats.Hex(v.x)).Append(Floats.Hex(v.y));
        V(rt.anchoredPosition);
        V(rt.sizeDelta);
        V(rt.anchorMin);
        V(rt.anchorMax);
        var r = rt.rect;
        V(new Vector2(r.x, r.y));
        V(new Vector2(r.width, r.height));
        V(new Vector2(LayoutUtility.GetMinWidth(rt), LayoutUtility.GetMinHeight(rt)));
        V(new Vector2(LayoutUtility.GetPreferredWidth(rt), LayoutUtility.GetPreferredHeight(rt)));
        V(new Vector2(LayoutUtility.GetFlexibleWidth(rt), LayoutUtility.GetFlexibleHeight(rt)));
        foreach (var c in components) s.Append(((Behaviour)c).enabled ? '1' : '0');
        return s.ToString();
    }
}

/// <summary>CanvasScaler: enable, then one frame per step; what it wrote to its Canvas after each.</summary>
internal sealed class ScalerKind : IKind
{
    public JsonArray Run(JsonElement scenario)
    {
        World.Reset();
        var pre = scenario.GetProperty("pre");
        Apply(pre);
        var go = new GameObject();
        if (pre.TryGetProperty("nested", out var nested) && nested.GetBoolean())
        {
            var outer = new GameObject();
            outer.AddComponent(typeof(Canvas));
            go.transform.SetParent(outer.transform, false);
        }
        var canvas = (Canvas)go.AddComponent(typeof(Canvas));
        if (pre.TryGetProperty("world", out var world) && world.GetBoolean()) canvas.renderMode = RenderMode.WorldSpace;
        var scaler = (CanvasScaler)go.AddComponent(typeof(CanvasScaler));
        Scene.SetFields(scaler, pre.GetProperty("f"));
        World.Activate(go.transform.parent is null ? go : go.transform.parent.gameObject);
        var post = new JsonArray { Snapshot(canvas), Pass(canvas) };
        foreach (var step in scenario.GetProperty("steps").EnumerateArray())
        {
            Apply(step);
            if (step.TryGetProperty("f", out var f)) Scene.SetFields(scaler, f);
            if (step.TryGetProperty("enabled", out var enabled)) scaler.enabled = enabled.GetBoolean();
            post.Add(Pass(canvas));
        }
        return post;
    }

    static void Apply(JsonElement e)
    {
        if (e.TryGetProperty("screen", out var screen)) World.ScreenSize = Scene.Vec(screen);
        if (e.TryGetProperty("dpi", out var dpi)) World.Dpi = Floats.Decode(dpi);
    }

    static string Pass(Canvas canvas)
    {
        World.Frame();
        return Snapshot(canvas);
    }

    static string Snapshot(Canvas canvas) => Floats.Hex(canvas.scaleFactor) + Floats.Hex(canvas.referencePixelsPerUnit);
}
