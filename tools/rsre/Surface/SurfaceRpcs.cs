using Mono.Cecil;

namespace Rsre.Surface;

/// <summary>Every <c>[RPC_Server]</c> handler with its guards and the reads its body makes.</summary>
internal static class SurfaceRpcs
{
    private const int HelperDepth = 3;

    public static List<RpcEntry> All(LoadedBuild b)
    {
        var guards = Xref.Subclasses(b, Rpcs.Conditional).Cast<TypeRow>().Select(r => r.Type).ToHashSet();
        var reads = new NetReads(b, HelperDepth, followVirtual: true);
        var rows = new List<RpcEntry>();
        foreach (var t in b.Types)
        foreach (var m in t.Methods.Where(m => m.CustomAttributes.Any(a => Xref.Name(a.AttributeType) == Rpcs.Attribute)))
        {
            var args = Arg.From(Ordered(reads.Walk(m)));
            var g = m.CustomAttributes.Where(a => guards.Contains(Xref.Name(a.AttributeType))).Select(Guard).ToList();
            rows.Add(new RpcEntry(Xref.Name(t), m.Name, m.Name, Rpcs.ManifestHash(m.Name), g, args,
                args.Select(a => a.Proto).FirstOrDefault(p => p != null),
                m.CustomAttributes.Any(a => a.AttributeType.Name == "AsyncStateMachineAttribute") ? true : null));
        }
        return rows.OrderBy(r => r.Type, StringComparer.Ordinal).ThenBy(r => r.Name, StringComparer.Ordinal).ToList();
    }

    /// <summary>Once one read's position or presence is uncertain, so is every later one; once a
    /// return can come before one, it can before every later one.</summary>
    public static IEnumerable<ReadOp> Ordered(IEnumerable<ReadOp> ops)
    {
        var (dynamic, guarded) = (false, false);
        foreach (var o in ops)
        {
            dynamic |= o.Dynamic;
            guarded |= o.Guarded;
            yield return o with { Dynamic = dynamic, Guarded = guarded };
        }
    }

    private static List<object> Guard(CustomAttribute a) =>
        new object[] { a.AttributeType.Name }
            .Concat(a.ConstructorArguments.Select(c => Value(c.Value)))
            .Concat(a.Properties.Concat(a.Fields).Select(n => (object)(n.Name + "=" + Value(n.Argument.Value))))
            .ToList();

    private static object Value(object? v) => v switch
    {
        null => "null",
        CustomAttributeArgument nested => Value(nested.Value),
        CustomAttributeArgument[] list => list.Select(a => Value(a.Value)).ToList(),
        TypeReference t => t.Name,
        string or bool or float or double or int or uint or long or ulong or short or ushort or byte or sbyte => v,
        _ => v.ToString() ?? "",
    };
}
