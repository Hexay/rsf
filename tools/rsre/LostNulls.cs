using Mono.Cecil;
using Mono.Cecil.Cil;

namespace Rsre;

/// <summary>A member of a type the probe tap wrote as null whatever it held (docs/net/PROBES.md § Lost nulls).
/// <c>Holders</c>: the short names of the types it is such a member on, by inheritance too.</summary>
internal sealed record LostMemberRow(string Member, string Type, string Holders) : IRow
{
    public string Text() => $"member\t{Member}\t{Type}\t{Holders}";
}

/// <summary>A method reading one, directly or through its getter. <c>Saved</c>: some Save and some Load read it too, so an
/// entity's disk save carries it.</summary>
internal sealed record LostReadRow(string Key, string Member, bool Saved) : IRow
{
    public string Text() => $"read\t{Key}\t{Member}\t{(Saved ? "saved" : "unsaved")}";
}

internal static class LostNulls
{
    /// <summary><c>xref lost-nulls</c>: the members, then their readers.</summary>
    public static List<IRow> All(LoadedBuild b)
    {
        var rows = Members(b).Cast<IRow>().ToList();
        var reads = b.Methods.Where(m => m.HasBody).Select(m => (Method: m, Members: Reads(m))).Where(r => r.Members.Count > 0).ToList();
        HashSet<string> By(string name) => reads.Where(r => r.Method.Name == name).SelectMany(r => r.Members).ToHashSet(StringComparer.Ordinal);
        var saved = By("Save");
        saved.IntersectWith(By("Load"));
        rows.AddRange(reads.SelectMany(r => r.Members.Select(m => new LostReadRow(b.KeyOf(r.Method), m[(m.IndexOf("::", StringComparison.Ordinal) + 2)..], saved.Contains(m))))
            .Distinct().OrderBy(r => r.Key, StringComparer.Ordinal).ThenBy(r => r.Member, StringComparer.Ordinal));
        return rows;
    }

    private static IEnumerable<LostMemberRow> Members(LoadedBuild b)
    {
        var lost = new SortedDictionary<string, (string Type, SortedSet<string> On)>(StringComparer.Ordinal);
        foreach (var t in b.Types)
        foreach (var (name, type) in Resolved(t))
        {
            if (Kind(type) is not { } kind) continue;
            if (!lost.TryGetValue(name, out var l)) lost[name] = l = (kind, new SortedSet<string>(StringComparer.Ordinal));
            l.On.Add(t.Name);
        }
        return lost.Select(l => new LostMemberRow(l.Key, l.Value.Type, string.Join(',', l.Value.On)));
    }

    /// <summary>What the tap's member lookup finds on an instance: a field of any base before a property.</summary>
    private static Dictionary<string, TypeReference> Resolved(TypeDefinition t)
    {
        var found = new Dictionary<string, TypeReference>(StringComparer.Ordinal);
        for (TypeDefinition? x = t; x is not null; x = Base(x))
            foreach (var f in x.Fields) found.TryAdd(f.Name, f.FieldType);
        for (TypeDefinition? x = t; x is not null; x = Base(x))
            foreach (var p in x.Properties.Where(p => p.GetMethod is { HasParameters: false })) found.TryAdd(p.Name, p.PropertyType);
        return found;
    }

    private static TypeDefinition? Base(TypeDefinition t)
    {
        try { return t.BaseType?.Resolve(); }
        catch (AssemblyResolutionException) { return null; }
    }

    private static SortedSet<string> Reads(MethodDefinition m)
    {
        var into = new SortedSet<string>(StringComparer.Ordinal);
        foreach (var i in m.Body.Instructions)
        {
            if (i.OpCode.Code is Code.Ldfld or Code.Ldflda or Code.Ldsfld or Code.Ldsflda && i.Operand is FieldReference f && Kind(f.FieldType) != null)
                into.Add(Id(LoadedBuild.TryResolve(f)?.DeclaringType ?? f.DeclaringType, f.Name));
            else if (i.Operand is MethodReference { HasParameters: false } c && c.Name.StartsWith("get_", StringComparison.Ordinal) && Kind(c.ReturnType) != null
                     && LoadedBuild.TryResolve(c) is { HasBody: true } getter && getter != m)
            {
                into.Add(Id(getter.DeclaringType, c.Name[4..]));
                into.UnionWith(Reads(getter));
            }
        }
        return into;
    }

    private static string Id(TypeReference on, string member) => $"{Xref.Name(on)}::{member}";

    /// <summary>The C# type when the tap lost it: an <c>EntityRef</c>, or a collection of them. TODO: the other types, from the capture line's list.</summary>
    internal static string? Kind(TypeReference t) => t switch
    {
        ArrayType a => Kind(a.ElementType) is { } k ? $"{k}[]" : null,
        _ when t.Name is "EntityRef" or "EntityRef`1" => "EntityRef",
        GenericInstanceType g when g.ElementType.Namespace.StartsWith("System.Collections", StringComparison.Ordinal) => g.GenericArguments.Select(Kind).FirstOrDefault(k => k != null) is { } k ? $"{g.ElementType.Name.Split('`')[0]}<{k}>" : null,
        _ => null,
    };
}
