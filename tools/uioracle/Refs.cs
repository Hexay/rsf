using Mono.Cecil;
using Mono.Cecil.Cil;

namespace UiOracle;

/// <summary>What each method of a UI DLL touches outside its own assembly: the shim surface and the pure/glue split.</summary>
internal static class Refs
{
    /// Value types and static math: a port needs nothing from the engine for these.
    static readonly HashSet<string> ValueMath =
    [
        "UnityEngine.Mathf", "UnityEngine.Vector2", "UnityEngine.Vector3", "UnityEngine.Vector4", "UnityEngine.Rect",
        "UnityEngine.Quaternion", "UnityEngine.Color", "UnityEngine.Color32", "UnityEngine.Bounds", "UnityEngine.Matrix4x4",
    ];

    /// The object model a small shim stands in for (hierarchy, rects, component lookup, activity).
    static readonly HashSet<string> ObjectModel =
    [
        "UnityEngine.RectTransform", "UnityEngine.Transform", "UnityEngine.GameObject", "UnityEngine.Component",
        "UnityEngine.Object", "UnityEngine.Behaviour", "UnityEngine.MonoBehaviour", "UnityEngine.EventSystems.UIBehaviour",
    ];

    enum Kind { Pure, Transform, Glue }

    public static int Run(string dll, Args args)
    {
        using var asm = AssemblyDefinition.ReadAssembly(dll);
        var surfaceTypes = args.Value("--surface")?.Split(',').ToHashSet();
        var surface = new SortedSet<string>();
        var rows = new List<(Kind Kind, string Method, List<string> Ext)>();
        bool InSurface(TypeDefinition t) => surfaceTypes is not null && (surfaceTypes.Contains("*") || surfaceTypes.Contains(Outer(t).Name));
        foreach (var type in AllTypes(asm.MainModule))
        {
            foreach (var m in type.Methods.Where(m => m.HasBody))
            {
                var ext = External(m).Distinct().ToList();
                rows.Add((Classify(ext), type.FullName + "::" + m.Name, ext));
                if (InSurface(type)) surface.UnionWith(ext);
            }
            if (InSurface(type) && type.BaseType is { } b && b.Scope != type.Module)
                surface.Add("base " + b.FullName + " [" + b.Scope.Name + "]");
        }
        Console.WriteLine($"{Path.GetFileName(dll)}: {rows.Count} methods with a body");
        Console.WriteLine("  through its same-assembly callees (declared targets only): " + string.Join(", ", Transitive(asm.MainModule).GroupBy(k => k).OrderBy(g => g.Key).Select(g => $"{g.Key} {g.Count()} ({100.0 * g.Count() / rows.Count:F1}%)")));
        foreach (var g in rows.GroupBy(r => r.Kind).OrderBy(g => g.Key))
        {
            Console.WriteLine($"  {g.Key,-9} {g.Count(),5}  {100.0 * g.Count() / rows.Count:F1}%");
            if (!args.Flag("--methods")) continue;
            foreach (var r in g) Console.WriteLine($"    {r.Method}{(r.Ext.Count == 0 ? "" : "  <- " + string.Join("; ", r.Ext.Select(Short).Distinct().Take(6)))}");
        }
        var engine = rows.SelectMany(r => r.Ext.Select(e => e.Split("::")[0].Split(" [")[0]).Distinct()).Where(t => !ValueMath.Contains(t) && !ObjectModel.Contains(t));
        Console.WriteLine("  glue types by referencing methods: " + string.Join(", ", engine.GroupBy(t => t).OrderByDescending(g => g.Count()).Take(16).Select(g => $"{Short(g.Key)} {g.Count()}")));
        Console.WriteLine("  by type (pure/transform/glue):");
        foreach (var g in rows.GroupBy(r => r.Method.Split("::")[0].Split('/')[0]).OrderBy(g => g.Key))
            Console.WriteLine($"    {g.Key,-48} {g.Count(r => r.Kind == Kind.Pure),3} {g.Count(r => r.Kind == Kind.Transform),3} {g.Count(r => r.Kind == Kind.Glue),3}");
        if (surfaceTypes is not null)
        {
            Console.WriteLine($"  shim surface for {string.Join(",", surfaceTypes)}: {surface.Count} members");
            Console.WriteLine("  per assembly: " + string.Join(", ", surface.GroupBy(s => s.Split(" [")[^1].TrimEnd(']')).OrderByDescending(g => g.Count()).Select(g => $"{g.Key} {g.Count()}")));
            foreach (var s in surface) Console.WriteLine("    " + s);
        }
        return 0;
    }

    public static int Il(string dll, string key)
    {
        using var asm = AssemblyDefinition.ReadAssembly(dll);
        var parts = key.Split("::");
        var hits = AllTypes(asm.MainModule).Where(t => t.Name == parts[0] || t.FullName == parts[0] || t.FullName.EndsWith("." + parts[0]) || Outer(t).Name == parts[0])
            .SelectMany(t => t.Methods).Where(m => m.HasBody && (m.Name == parts[1] || m.Name.Contains("g__" + parts[1] + "|") || m.Name.EndsWith("." + parts[1]))).ToList();
        foreach (var m in hits)
        {
            Console.WriteLine($"{m.FullName}  (locals init: {m.Body.InitLocals})");
            foreach (var i in m.Body.Instructions) Console.WriteLine("  " + i);
        }
        return hits.Count > 0 ? 0 : 1;
    }

    /// A method is as engine-bound as the worst thing it can reach inside its own assembly.
    static IEnumerable<Kind> Transitive(ModuleDefinition module)
    {
        var methods = AllTypes(module).SelectMany(t => t.Methods).Where(m => m.HasBody).ToList();
        var kind = methods.ToDictionary(m => m.FullName, m => Classify(External(m).ToList()));
        var callees = methods.ToDictionary(m => m.FullName, m => m.Body.Instructions.Select(i => i.Operand).OfType<MethodReference>()
            .Where(r => r.DeclaringType.GetElementType().Scope == module).Select(r => r.Resolve()?.FullName).Where(n => n is not null && kind.ContainsKey(n)).Distinct().ToList());
        for (bool changed = true; changed;)
        {
            changed = false;
            foreach (var (m, cs) in callees)
            {
                var worst = cs.Select(c => kind[c!]).Append(kind[m]).Max();
                if (worst == kind[m]) continue;
                kind[m] = worst;
                changed = true;
            }
        }
        return kind.Values;
    }

    internal static IEnumerable<TypeDefinition> AllTypes(ModuleDefinition module)
    {
        var stack = new Stack<TypeDefinition>(module.Types.Reverse());
        while (stack.Count > 0)
        {
            var t = stack.Pop();
            yield return t;
            foreach (var n in t.NestedTypes) stack.Push(n);
        }
    }

    static TypeDefinition Outer(TypeDefinition t) => t.DeclaringType is null ? t : Outer(t.DeclaringType);

    static IEnumerable<string> External(MethodDefinition m)
    {
        foreach (var ins in m.Body.Instructions)
        {
            var (owner, text) = ins.Operand switch
            {
                MethodReference r => (r.DeclaringType, r.DeclaringType.GetElementType().FullName + "::" + r.Name + "(" + string.Join(",", r.Parameters.Select(p => p.ParameterType.Name)) + ")"),
                FieldReference f => (f.DeclaringType, f.DeclaringType.GetElementType().FullName + "::" + f.Name),
                TypeReference t when ins.OpCode.Code is Code.Castclass or Code.Isinst or Code.Newobj => (t, t.GetElementType().FullName),
                _ => (null, ""),
            };
            if (owner is null) continue;
            var scope = owner.GetElementType().Scope;
            if (scope == m.Module || IsBcl(scope.Name)) continue;
            yield return text + " [" + scope.Name + "]";
        }
    }

    static bool IsBcl(string scope) => scope is "mscorlib" or "netstandard" or "System" or "System.Core" || scope.StartsWith("System.");

    static string Short(string member) => member.Split(" [")[0].Replace("UnityEngine.", "");

    static Kind Classify(List<string> ext)
    {
        var kind = Kind.Pure;
        foreach (var e in ext)
        {
            var type = e.Split("::")[0].Split(" [")[0];
            if (ValueMath.Contains(type)) continue;
            if (!ObjectModel.Contains(type)) return Kind.Glue;
            kind = Kind.Transform;
        }
        return kind;
    }
}
