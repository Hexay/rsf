using System.Reflection;
using System.Text;
using System.Text.Json;
using System.Text.Json.Nodes;
using UnityEngine;

namespace UiOracle;

/// <summary>Facepunch.Flexbox: `FlexElementBase.PerformLayout` on every layout root, once per pass.</summary>
internal sealed class FlexKind : IKind
{
    const BindingFlags Any = BindingFlags.Instance | BindingFlags.Public | BindingFlags.NonPublic;

    readonly Assembly _flex = Assembly.Load(new AssemblyName("Facepunch.Flexbox"));
    readonly Type _node;
    readonly Type _base;
    readonly MethodInfo _performLayout;
    readonly MethodInfo _setLayoutDirty;
    readonly PropertyInfo _isDirty;

    public FlexKind()
    {
        _node = Type("IFlexNode");
        _base = Type("FlexElementBase");
        _performLayout = _base.GetMethod("PerformLayout", Any)!;
        _setLayoutDirty = _node.GetMethod("SetLayoutDirty")!;
        _isDirty = _node.GetProperty("IsDirty")!;
    }

    internal Type Type(string name) => _flex.GetType("Facepunch.Flexbox." + name) ?? Assembly.Load("Rust.UI").GetType("Rust.UI." + name, throwOnError: true)!;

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

    internal void Apply(Scene scene, JsonElement step)
    {
        if (step.TryGetProperty("size", out var size)) scene.Rect(0).sizeDelta = Scene.Vec(size);
        if (!step.TryGetProperty("dirty", out var dirty)) return;
        foreach (var i in dirty.EnumerateArray())
        {
            if (scene.Components[i.GetInt32()].FirstOrDefault() is { } c) _setLayoutDirty.Invoke(c, [true]);
        }
    }

    /// One frame's flush: every layout root (absolute, or no flex parent) in hierarchy order.
    internal JsonArray Pass(Scene scene)
    {
        for (int i = 0; i < scene.Objects.Count; i++)
        {
            if (scene.Components[i].FirstOrDefault() is not { } c || !_base.IsInstanceOfType(c) || !scene.Objects[i].activeInHierarchy) continue;
            bool absolute = (bool)_base.GetField("IsAbsolute")!.GetValue(c)!;
            var parent = scene.Objects[i].transform.parent;
            if (absolute || parent is null || parent.GetComponent(_node) is null) _performLayout.Invoke(c, null);
        }
        var nodes = new JsonArray();
        for (int i = 0; i < scene.Objects.Count; i++) nodes.Add(Snapshot(scene.Rect(i), scene.Components[i].FirstOrDefault()));
        return nodes;
    }

    string Snapshot(RectTransform rt, Component? c)
    {
        var s = new StringBuilder(50);
        s.Append(Floats.Hex(rt.anchoredPosition.x)).Append(Floats.Hex(rt.anchoredPosition.y));
        s.Append(Floats.Hex(rt.sizeDelta.x)).Append(Floats.Hex(rt.sizeDelta.y));
        s.Append(Floats.Hex(Pref(c, "PrefWidth", "_preferredWidth"))).Append(Floats.Hex(Pref(c, "PrefHeight", "_preferredHeight")));
        s.Append(c is not null && (bool)_isDirty.GetValue(c)! ? '1' : '0');
        bool setUp = rt.pivot is { x: 0f, y: 1f } && rt.anchorMin is { x: 0f, y: 1f } && rt.anchorMax is { x: 0f, y: 1f };
        s.Append(setUp ? '1' : '0');
        return s.ToString();
    }

    static float Pref(Component? c, string a, string b) => c is null ? 0f : (float)(Scene.Field(c.GetType(), a) ?? Scene.Field(c.GetType(), b))!.GetValue(c)!;
}
