using System.Text.Json;
using Mono.Cecil;

namespace UiOracle;

/// <summary>Checks a vector file against the DLL: every serialized leaf of every flex component is set somewhere, every enum value used.</summary>
internal static class Cover
{
    public static int Run(string dll, string vectors)
    {
        var seen = new Dictionary<string, HashSet<string>>();
        foreach (var line in File.ReadLines(vectors).Where(l => l.Length > 0))
        {
            using var doc = JsonDocument.Parse(line);
            foreach (var n in doc.RootElement.GetProperty("pre").GetProperty("nodes").EnumerateArray())
            {
                if (n.TryGetProperty("t", out var t) && n.TryGetProperty("f", out var f)) Walk(t.GetString()!, f, seen);
            }
        }

        using var asm = AssemblyDefinition.ReadAssembly(dll);
        int leaves = 0, missing = 0;
        foreach (var type in asm.MainModule.Types.Where(t => t.IsClass && !t.IsAbstract && Chain(t).Any(c => c.Interfaces.Any(i => i.InterfaceType.Name == "IFlexNode"))))
        {
            foreach (var (path, field) in Chain(type).Reverse().SelectMany(c => c.Fields).Where(Serialized).SelectMany(f => Leaves(f.Name, f)))
            {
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

    static bool Serialized(FieldDefinition f) => f.IsPublic && !f.IsStatic && !f.IsNotSerialized && !f.IsInitOnly;

    /// A struct declared in the DLL (or a Unity vector) is covered leaf by leaf.
    static IEnumerable<(string, FieldDefinition)> Leaves(string path, FieldDefinition f)
    {
        var type = f.FieldType.Scope == f.Module ? f.FieldType.Resolve() : null;
        if (type is not { IsValueType: true, IsEnum: false })
        {
            if (f.FieldType.FullName is "UnityEngine.Vector2") return new[] { "x", "y" }.Select(a => (path + "." + a, f));
            return [(path, f)];
        }
        return type.Fields.Where(x => !x.IsStatic).SelectMany(x => Leaves(path + "." + x.Name, x));
    }
}
