using Mono.Cecil;
using Mono.Cecil.Cil;

namespace Rsre;

/// <summary><c>R</c> = a member name the method loads (<c>*</c>: it invokes a delegate, so anything), <c>C</c> = a method it
/// calls, <c>V</c> = an override or implementation of it.</summary>
internal sealed record ReadSetRow(string Kind, string Key, string To) : IRow
{
    public string Text() => $"{Kind}\t{Key}\t{To}";
}

/// <summary><c>xref read-sets</c>: what each method reads itself; tools/vector-reads.py follows the calls.</summary>
internal static class ReadSets
{
    public static List<IRow> All(LoadedBuild b)
    {
        var rows = new HashSet<ReadSetRow>();
        foreach (var m in b.Methods.Where(m => !IlHasher.IsGenerated(m)))
        {
            var key = b.KeyOf(m);
            foreach (var ins in b.WithFolds(m).Where(f => f.HasBody).SelectMany(f => f.Body.Instructions))
                Add(b, rows, key, ins);
            if (m.IsVirtual)
                foreach (var of in Overridden(m)) rows.Add(new ReadSetRow("V", b.KeyOf(of), key));
        }
        return rows.OrderBy(r => r.Key, StringComparer.Ordinal).ThenBy(r => r.Kind).ThenBy(r => r.To, StringComparer.Ordinal).Cast<IRow>().ToList();
    }

    private static void Add(LoadedBuild b, HashSet<ReadSetRow> rows, string key, Instruction ins)
    {
        if (ins.OpCode.Code is Code.Ldfld or Code.Ldflda or Code.Ldsfld or Code.Ldsflda && ins.Operand is FieldReference f)
            rows.Add(new ReadSetRow("R", key, f.Name));
        if (ins.Operand is not MethodReference r || ins.OpCode.Code == Code.Ldtoken) return;
        if (r.Name.StartsWith("get_", StringComparison.Ordinal)) rows.Add(new ReadSetRow("R", key, r.Name[4..]));
        if (r.Name == "Invoke" && IsDelegate(r.DeclaringType)) rows.Add(new ReadSetRow("R", key, "*"));
        rows.Add(new ReadSetRow("C", key, b.KeyOf(r)));
    }

    private static bool IsDelegate(TypeReference t) => Resolve(t) is not { } d || d.BaseType?.Name == "MulticastDelegate";

    /// <summary>By name and parameter count in every ancestor and interface: a wrong match only widens a read set.</summary>
    private static IEnumerable<MethodDefinition> Overridden(MethodDefinition m)
    {
        var todo = new Stack<TypeDefinition>([m.DeclaringType]);
        var seen = new HashSet<TypeDefinition>();
        var name = m.Name[(m.Name.LastIndexOf('.') + 1)..];
        while (todo.Count > 0)
        {
            var t = todo.Pop();
            if (!seen.Add(t)) continue;
            foreach (var up in t.Interfaces.Select(i => i.InterfaceType).Append(t.BaseType))
                if (up is not null && Resolve(up) is { } d) todo.Push(d);
            if (t == m.DeclaringType) continue;
            foreach (var o in t.Methods.Where(o => o.IsVirtual && o.Name == name && o.Parameters.Count == m.Parameters.Count)) yield return o;
        }
    }

    internal static TypeDefinition? Resolve(TypeReference t)
    {
        try { return t.Resolve(); }
        catch (AssemblyResolutionException) { return null; }
    }
}
