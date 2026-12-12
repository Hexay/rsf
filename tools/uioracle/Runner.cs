using System.Reflection;
using System.Runtime.Loader;
using System.Text;
using System.Text.Json;
using System.Text.Json.Nodes;
using TMPro;
using UnityEngine;

namespace UiOracle;

/// <summary>Builds each scenario's hierarchy on the shim, runs the install's own layout code, records every node per pass.</summary>
internal sealed class Runner
{
    const BindingFlags Any = BindingFlags.Instance | BindingFlags.Public | BindingFlags.NonPublic;

    readonly Assembly _flex;
    readonly Type _node;
    readonly Type _base;
    readonly MethodInfo _performLayout;
    readonly MethodInfo _setLayoutDirty;
    readonly PropertyInfo _isDirty;

    Runner(string dll)
    {
        _flex = AssemblyLoadContext.Default.LoadFromAssemblyPath(Path.GetFullPath(dll));
        _node = Type("IFlexNode");
        _base = Type("FlexElementBase");
        _performLayout = _base.GetMethod("PerformLayout", Any)!;
        _setLayoutDirty = _node.GetMethod("SetLayoutDirty")!;
        _isDirty = _node.GetProperty("IsDirty")!;
    }

    public static int Run(string dll, Args args)
    {
        var runner = new Runner(dll);
        int from = int.Parse(args.Value("--from") ?? "0");
        using var o = args.Value("--out") is { } path ? new StreamWriter(path, append: from > 0) { NewLine = "\n" } : new StreamWriter(Console.OpenStandardOutput()) { NewLine = "\n" };
        int scenarios = 0, nodes = 0, threw = 0, index = -1;
        foreach (var line in File.ReadLines(args.Positional(0)).Where(l => l.Length > 0))
        {
            if (++index < from) continue;
            var scenario = JsonNode.Parse(line)!.AsObject();
            scenario.Remove("post");
            var work = Task.Run(() => runner.Layout(JsonDocument.Parse(line).RootElement));
            try
            {
                if (!work.Wait(TimeSpan.FromSeconds(5)))
                {
                    // The original can loop forever (research/client/exp-ui-transpile.md § Findings), and the spinning
                    // worker shares the DLL's statics with every later scenario: the rest runs in a fresh process.
                    Console.Error.WriteLine($"{scenario["src"]}: HUNG, no result in 5 s (dropped); {scenarios} scenarios, {nodes} node rects, {threw} threw before it");
                    o.Dispose();
                    string[] again = [.. Environment.GetCommandLineArgs().TakeWhile(a => a != "--from"), "--from", (index + 1).ToString()];
                    using var rest = System.Diagnostics.Process.Start(Environment.ProcessPath!, again);
                    rest.WaitForExit();
                    Environment.Exit(rest.ExitCode);
                }
            }
            catch (AggregateException e) when (e.InnerException is TargetInvocationException t)
            {
                threw++;
                Console.Error.WriteLine($"{scenario["src"]}: {t.InnerException?.GetType().Name}: {t.InnerException?.Message} (dropped)");
                continue;
            }
            scenario["post"] = work.Result;
            scenarios++;
            nodes += work.Result.Sum(pass => pass!.AsArray().Count);
            o.WriteLine(scenario.ToJsonString());
        }
        Console.Error.WriteLine($"uioracle: {scenarios} scenarios, {nodes} node rects, {threw} threw{(from > 0 ? $" (from scenario {from})" : "")}");
        return 0;
    }

    Type Type(string name) => _flex.GetType("Facepunch.Flexbox." + name, throwOnError: true)!;

    JsonArray Layout(JsonElement scenario)
    {
        var objects = new List<GameObject>();
        var flex = new List<Component?>();
        foreach (var n in scenario.GetProperty("pre").GetProperty("nodes").EnumerateArray())
        {
            var go = new GameObject();
            int parent = n.GetProperty("p").GetInt32();
            if (parent >= 0) go.transform.SetParent(objects[parent].transform);
            if (n.TryGetProperty("active", out var active)) go.activeSelf = active.GetBoolean();
            if (n.TryGetProperty("rt", out var rt)) SetRect(go.transform, rt);
            Component? c = null;
            if (n.TryGetProperty("t", out var t))
            {
                c = go.AddComponent(Type(t.GetString()!));
                if (n.TryGetProperty("f", out var f)) SetFields(c, f);
                if (n.TryGetProperty("enabled", out var enabled)) ((Behaviour)c).enabled = enabled.GetBoolean();
                if (n.TryGetProperty("text", out var text))
                {
                    ((TMP_Text)c).ShimTextWidth = Floats.Decode(text.GetProperty("w"));
                    ((TMP_Text)c).ShimLineHeight = Floats.Decode(text.GetProperty("h"));
                }
            }
            objects.Add(go);
            flex.Add(c);
        }
        foreach (var go in objects.Where(g => g.transform.parent is null)) ShimRuntime.Activate(go);

        var post = new JsonArray { Pass(objects, flex) };
        foreach (var step in scenario.GetProperty("steps").EnumerateArray())
        {
            if (step.TryGetProperty("size", out var size)) objects[0].transform.sizeDelta = Vec(size);
            if (step.TryGetProperty("dirty", out var dirty))
            {
                foreach (var i in dirty.EnumerateArray())
                {
                    if (flex[i.GetInt32()] is { } c) _setLayoutDirty.Invoke(c, [true]);
                }
            }
            post.Add(Pass(objects, flex));
        }
        return post;
    }

    /// One frame's flush: every layout root (absolute, or no flex parent) in hierarchy order.
    JsonArray Pass(List<GameObject> objects, List<Component?> flex)
    {
        for (int i = 0; i < objects.Count; i++)
        {
            if (flex[i] is not { } c || !_base.IsInstanceOfType(c) || !objects[i].activeInHierarchy) continue;
            bool absolute = (bool)_base.GetField("IsAbsolute")!.GetValue(c)!;
            var parent = objects[i].transform.parent;
            if (absolute || parent is null || !parent.gameObject.Components.Any(_node.IsInstanceOfType)) _performLayout.Invoke(c, null);
        }
        var nodes = new JsonArray();
        for (int i = 0; i < objects.Count; i++) nodes.Add(Snapshot(objects[i].transform, flex[i]));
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

    static float Pref(Component? c, string a, string b) => c is null ? 0f : (float)(Field(c.GetType(), a) ?? Field(c.GetType(), b))!.GetValue(c)!;

    static FieldInfo? Field(Type? type, string name)
    {
        for (; type is not null; type = type.BaseType)
        {
            if (type.GetField(name, Any | BindingFlags.DeclaredOnly) is { } f) return f;
        }
        return null;
    }

    static void SetRect(RectTransform rt, JsonElement e)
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

    static Vector2 Vec(JsonElement e) => new(Floats.Decode(e[0]), Floats.Decode(e[1]));

    static void SetFields(object target, JsonElement e)
    {
        foreach (var p in e.EnumerateObject())
        {
            var f = Field(target.GetType(), p.Name) ?? throw new ArgumentException($"{target.GetType().Name} has no field {p.Name}");
            f.SetValue(target, Value(f.FieldType, p.Value));
        }
    }

    static object Value(Type type, JsonElement e)
    {
        if (type == typeof(float)) return Floats.Decode(e);
        if (type == typeof(int)) return e.GetInt32();
        if (type == typeof(bool)) return e.GetBoolean();
        if (type.IsEnum) return Enum.ToObject(type, e.GetInt32());
        if (!type.IsValueType) throw new ArgumentException("no JSON form for " + type);
        object boxed = Activator.CreateInstance(type)!;
        SetFields(boxed, e);
        return boxed;
    }
}
