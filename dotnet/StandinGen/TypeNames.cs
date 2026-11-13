using Mono.Cecil;

namespace StandinGen;

/// C# syntax for a Cecil type reference (fully qualified with global::). Fails, with the reason in Missing,
/// when the reference names a type that is neither emitted nor external, or has no C# spelling.
sealed class TypeNames(Func<string, bool> resolvable)
{
    static readonly Dictionary<string, string> Keywords = new()
    {
        ["System.Void"] = "void", ["System.Boolean"] = "bool", ["System.Char"] = "char", ["System.SByte"] = "sbyte",
        ["System.Byte"] = "byte", ["System.Int16"] = "short", ["System.UInt16"] = "ushort", ["System.Int32"] = "int",
        ["System.UInt32"] = "uint", ["System.Int64"] = "long", ["System.UInt64"] = "ulong", ["System.Single"] = "float",
        ["System.Double"] = "double", ["System.Decimal"] = "decimal", ["System.String"] = "string", ["System.Object"] = "object",
    };

    public string? Missing { get; private set; }
    public Func<GenericParameter, string?>? Subst { get; init; }

    string? Fail(string why) { Missing = why; return null; }

    public string? Render(TypeReference t)
    {
        switch (t)
        {
            case GenericParameter gp:
                if (Subst?.Invoke(gp) is { } s) return s;
                return Meta.IsIdent(gp.Name) ? Meta.Ident(gp.Name) : Fail($"bad name: generic parameter {gp.Name}");
            case IModifierType m: return Render(m.ElementType);
            case FunctionPointerType: return Fail("function pointer: " + t.FullName);
            case ByReferenceType: return Fail("nested byref: " + t.FullName);
            case PointerType p: return Render(p.ElementType) is { } e ? e + "*" : null;
            case ArrayType:
            {
                var suffix = new System.Text.StringBuilder();
                var cur = t;
                for (; cur is ArrayType at; cur = at.ElementType) suffix.Append('[').Append(',', at.Rank - 1).Append(']');
                return Render(cur) is { } elem ? elem + suffix : null;
            }
            case GenericInstanceType g: return Named(g.ElementType, g.GenericArguments);
            case TypeSpecification: return Fail("unsupported type: " + t.FullName);
            default: return Named(t, null);
        }
    }

    string? Named(TypeReference t, IList<TypeReference>? args)
    {
        if (args == null && Keywords.TryGetValue(t.FullName, out var kw)) return kw;
        if (!resolvable(t.FullName)) return Fail("unmapped: " + t.FullName);
        if (args == null && t is TypeDefinition { HasGenericParameters: true } td) args = [.. td.GenericParameters];
        var chain = new List<TypeReference>();
        for (var c = t; c != null; c = c.DeclaringType) chain.Insert(0, c);
        var sb = new System.Text.StringBuilder("global::");
        if (chain[0].Namespace.Length > 0) sb.Append(string.Join('.', chain[0].Namespace.Split('.').Select(Meta.Ident))).Append('.');
        int next = 0;
        for (int i = 0; i < chain.Count; i++)
        {
            if (i > 0) sb.Append('.');
            var name = chain[i].Name;
            int tick = name.IndexOf('`');
            int own = tick < 0 ? 0 : int.Parse(name[(tick + 1)..]);
            sb.Append(Meta.Ident(Meta.StripArity(name)));
            if (own == 0) continue;
            if (args == null || next + own > args.Count) return Fail("open generic: " + t.FullName);
            sb.Append('<');
            for (int a = 0; a < own; a++)
            {
                if (a > 0) sb.Append(", ");
                if (Render(args[next + a]) is not { } r) return null;
                sb.Append(r);
            }
            sb.Append('>');
            next += own;
        }
        return sb.ToString();
    }
}
