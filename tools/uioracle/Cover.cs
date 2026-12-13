using System.Text.Json;
using Mono.Cecil;

namespace UiOracle;

/// <summary>Checks a vector file against the DLL: every serialized leaf of every component of its kind is set somewhere, every enum value used.</summary>
internal static class Cover
{
    static readonly string[] Ugui = ["HorizontalLayoutGroup", "VerticalLayoutGroup", "GridLayoutGroup", "LayoutElement", "ContentSizeFitter", "AspectRatioFitter"];

    /// Public fields the component overwrites in Awake: no scenario input.
    static readonly string[] Derived = ["RustLayout.ParentLayout"];

    public static int Run(string managed, string vectors)
    {
        var seen = new Dictionary<string, HashSet<string>>();
        string fn = "";
        foreach (var line in File.ReadLines(vectors).Where(l => l.Length > 0))
        {
            using var doc = JsonDocument.Parse(line);
            fn = doc.RootElement.GetProperty("fn").GetString()!;
            var pre = doc.RootElement.GetProperty("pre");
            if (pre.TryGetProperty("f", out var own)) Walk("CanvasScaler", own, seen);
            foreach (var step in doc.RootElement.GetProperty("steps").EnumerateArray())
            {
                if (step.TryGetProperty("f", out var f)) Walk("CanvasScaler", f, seen);
            }
            if (!pre.TryGetProperty("nodes", out var nodes)) continue;
            foreach (var n in nodes.EnumerateArray())
            {
                Component(n, seen);
                if (!n.TryGetProperty("c", out var list)) continue;
                foreach (var c in list.EnumerateArray()) Component(c, seen);
            }
        }

        var (dll, wanted) = fn switch
        {
            "FlexElementBase.PerformLayout" => ("Facepunch.Flexbox", (Func<TypeDefinition, bool>)(t => Chain(t).Any(c => c.Interfaces.Any(i => i.InterfaceType.Name == "IFlexNode")))),
            "LayoutRebuilder.Rebuild" => ("UnityEngine.UI", t => Ugui.Contains(t.Name)),
            "CanvasScaler.Handle" => ("UnityEngine.UI", t => t.Name == "CanvasScaler"),
            "RustLayout.DoLayout" => ("Rust.UI", t => t.Name == "RustLayout"),
            "RustLayoutOrder.ApplyOrder" => ("Rust.UI", t => t.Name is "RustLayout" or "RustLayoutOrder"),
            "Slider.Set" => ("UnityEngine.UI", t => t.Name is "Slider" or "Scrollbar" or "Toggle" or "ToggleGroup"),
            "ScrollRect.LateUpdate" => ("UnityEngine.UI", t => t.Name == "ScrollRect"),
            "Selectable.DoStateTransition" => ("UnityEngine.UI", t => t.Name is "Selectable" or "Button"),
            EventsGen.Fn => ("UnityEngine.UI", t => t.Name is "Selectable" or "Button" or "EventSystem"),
            EventsGen.DragFn => ("UnityEngine.UI", t => t.Name is "Slider" or "Scrollbar" or "ScrollRect"),
            "RustControl.ApplyStyles" => ("Rust.UI", t => t.Name is "RustButton" or "RustToggle" or "RustSlider" or "RustWrapper" or "RustStyler"),
            _ => throw new ArgumentException("no cover rule for fn " + fn),
        };
        var resolver = new DefaultAssemblyResolver();
        resolver.AddSearchDirectory(managed);
        using var asm = AssemblyDefinition.ReadAssembly(Path.Combine(managed, dll + ".dll"), new ReaderParameters { AssemblyResolver = resolver });
        int leaves = 0, missing = 0;
        foreach (var type in asm.MainModule.Types.Where(t => t.IsClass && !t.IsAbstract && wanted(t)))
        {
            foreach (var (path, field) in Chain(type).Reverse().SelectMany(c => c.Fields).Where(f => Serialized(f) && !OtherFamily(fn, f)).SelectMany(f => Leaves(f.Name, f)))
            {
                if (Derived.Contains(type.Name + "." + path)) continue;
                leaves++;
                seen.TryGetValue(type.Name + "." + path, out var values);
                var want = field.FieldType.Resolve() is { IsEnum: true } e
                    ? e.Fields.Where(x => x.HasConstant).Select(x => Convert.ToInt32(x.Constant).ToString()).ToList()
                    : field.FieldType.FullName == "System.Boolean" ? ["True", "False"] : [];
                var lack = values is null ? ["never set"] : want.Where(w => !values.Contains(w)).ToList();
                if (lack.Count == 0) continue;
                missing++;
                Console.WriteLine($"uncovered {type.Name}.{path}: {string.Join(",", lack)}");
            }
        }
        Console.WriteLine($"cover: {leaves} serialized leaves, {missing} uncovered");
        return missing == 0 ? 0 : 1;
    }

    /// Serialized, but no input of this family: an event's listeners, and for the value controls what only a graphic reads.
    static bool OtherFamily(string fn, FieldDefinition f)
    {
        for (var t = f.FieldType.Resolve(); t is not null; t = t.BaseType?.Resolve())
            if (t.Name == "UnityEventBase") return true;
        // Navigation, sprite swap and animation triggers: not this family's.
        if (fn == EventsGen.Fn) return f.Name is "m_SpriteState" or "m_AnimationTriggers" or "m_UIToolkitInterop";
        if (fn == EventsGen.DragFn) return f.DeclaringType.Name == "Selectable" && f.Name != "m_Interactable";
        if (fn == "Selectable.DoStateTransition") return f.Name is "m_Navigation" or "m_SpriteState" or "m_AnimationTriggers";
        // RustSlider's number input (TMP_InputField) and RustWrapper.Add's parent: not ported.
        if (fn == "RustControl.ApplyStyles") return f.Name is "NumberInput" or "DecimalFormat" or "Canvas";
        if (fn != "Slider.Set") return false;
        return (f.DeclaringType.Name == "Selectable" && f.Name != "m_Interactable") || f.Name == "graphic";
    }

    static void Component(JsonElement c, Dictionary<string, HashSet<string>> seen)
    {
        if (c.TryGetProperty("t", out var t) && c.TryGetProperty("f", out var f)) Walk(t.GetString()!, f, seen);
    }

    static void Walk(string prefix, JsonElement obj, Dictionary<string, HashSet<string>> seen)
    {
        foreach (var p in obj.EnumerateObject())
        {
            var path = prefix + "." + p.Name;
            if (p.Value.ValueKind == JsonValueKind.Object)
            {
                Walk(path, p.Value, seen);
                continue;
            }
            if (!seen.TryGetValue(path, out var set)) seen[path] = set = [];
            set.Add(p.Value.ToString());
        }
    }

    static IEnumerable<TypeDefinition> Chain(TypeDefinition? t)
    {
        for (; t is not null; t = t.BaseType?.Scope == t.Module ? t.BaseType.Resolve() : null) yield return t;
    }

    static bool Serialized(FieldDefinition f) =>
        !f.IsStatic && !f.IsNotSerialized && !f.IsInitOnly && (f.IsPublic || f.CustomAttributes.Any(a => a.AttributeType.Name == "SerializeField"));

    /// A struct or [Serializable] class declared in the DLL (or a Unity vector / RectOffset) is covered leaf by leaf.
    static IEnumerable<(string, FieldDefinition)> Leaves(string path, FieldDefinition f)
    {
        var type = f.FieldType.Scope == f.Module ? f.FieldType.Resolve() : null;
        if (type is { IsValueType: false, IsSerializable: true, IsEnum: false }) return Chain(type).Reverse().SelectMany(c => c.Fields).Where(x => !x.IsStatic).SelectMany(x => Leaves(path + "." + x.Name, x));
        if (type is not { IsValueType: true, IsEnum: false })
        {
            if (f.FieldType.FullName is "UnityEngine.Vector2") return new[] { "x", "y" }.Select(a => (path + "." + a, f));
            if (f.FieldType.FullName is "UnityEngine.Vector4") return new[] { "x", "y", "z", "w" }.Select(a => (path + "." + a, f));
            if (f.FieldType.FullName is "UnityEngine.Color") return new[] { "r", "g", "b", "a" }.Select(a => (path + "." + a, f));
            if (f.FieldType.FullName is "UnityEngine.RectOffset") return new[] { "left", "right", "top", "bottom" }.Select(a => (path + "." + a, f));
            return [(path, f)];
        }
        return type.Fields.Where(x => !x.IsStatic).SelectMany(x => Leaves(path + "." + x.Name, x));
    }
}
