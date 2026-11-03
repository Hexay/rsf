using Mono.Cecil;

namespace Rsre;

/// <summary>
/// <c>Type::Member</c> or <c>Type::Method(ParamType,…)</c>. The type matches a full name (nested with
/// <c>/</c> or <c>.</c>) or any trailing part of one at a namespace/nesting boundary; parameter types
/// match by full or short name. No parameter list matches every overload.
/// </summary>
internal sealed partial record MemberQuery(string Type, string Member, string[]? Params)
{
    public static MemberQuery Parse(string query)
    {
        var sep = query.IndexOf("::", StringComparison.Ordinal);
        if (sep <= 0) throw new ArgumentException("expected Type::Member, got " + query);
        var member = query[(sep + 2)..];
        string[]? ps = null;
        var paren = member.IndexOf('(');
        if (paren >= 0)
        {
            ps = SplitParams(member[(paren + 1)..].TrimEnd(')'));
            member = member[..paren];
        }
        return new MemberQuery(query[..sep], member, ps);
    }

    public bool Matches(MethodReference m) =>
        m.Name == Member && TypeMatches(m.DeclaringType, Type) && (Params is null || ParamsMatch(m.Parameters.Select(p => p.ParameterType.FullName).ToArray(), Params));

    public bool Matches(FieldReference f) => f.Name == Member && TypeMatches(f.DeclaringType, Type);

    public static bool TypeMatches(TypeReference t, string query) => NameMatches(IlHasher.Normalize(t.GetElementType().FullName), query);

    /// <summary><paramref name="fullName"/> in Cecil form (<c>Ns.Outer/Inner</c>).</summary>
    public static bool NameMatches(string fullName, string query)
    {
        var dotted = fullName.Replace('/', '.');
        var q = query.Replace('/', '.');
        return dotted == q || dotted.EndsWith("." + q, StringComparison.Ordinal);
    }

    public static bool ParamsMatch(string[] actual, string[] wanted) =>
        actual.Length == wanted.Length && actual.Zip(wanted).All(p => ParamMatches(p.First, p.Second));

    /// <summary>Full name, or short names with C# aliases; a wanted name without <c>&lt;…&gt;</c> matches any generic arguments.</summary>
    private static bool ParamMatches(string actual, string wanted)
    {
        // Cecil names by-ref params `T&`; hints spell them `out T` / `ref T` / `in T`.
        foreach (var kw in new[] { "out ", "ref ", "in " })
            if (wanted.StartsWith(kw)) wanted = wanted[kw.Length..].Trim() + "&";
        if (IlHasher.Normalize(actual) == wanted) return true;
        var a = Short(actual);
        var w = Short(Alias().Replace(wanted, m => Aliases[m.Value]));
        return a == w || (!w.Contains('<') && a.Split('<')[0].Split('`')[0] == w);
    }

    /// <summary>Drops every namespace / outer-type qualifier, generic arguments included: <c>NativeArray`1/ReadOnly&lt;System.Int16&gt;</c> → <c>ReadOnly&lt;Int16&gt;</c>.</summary>
    private static string Short(string type) => Qualifier().Replace(type, "");

    private static readonly Dictionary<string, string> Aliases = new()
    {
        ["bool"] = "Boolean", ["byte"] = "Byte", ["sbyte"] = "SByte", ["short"] = "Int16", ["ushort"] = "UInt16",
        ["int"] = "Int32", ["uint"] = "UInt32", ["long"] = "Int64", ["ulong"] = "UInt64", ["float"] = "Single",
        ["double"] = "Double", ["string"] = "String", ["object"] = "Object",
    };

    [System.Text.RegularExpressions.GeneratedRegex(@"[\w`]+[./]")]
    private static partial System.Text.RegularExpressions.Regex Qualifier();

    [System.Text.RegularExpressions.GeneratedRegex(@"\b(bool|byte|sbyte|short|ushort|int|uint|long|ulong|float|double|string|object)\b")]
    private static partial System.Text.RegularExpressions.Regex Alias();

    /// <summary>Splits on commas outside generic brackets.</summary>
    public static string[] SplitParams(string list)
    {
        if (string.IsNullOrWhiteSpace(list)) return [];
        var parts = new List<string>();
        int depth = 0, start = 0;
        for (var i = 0; i < list.Length; i++)
        {
            switch (list[i])
            {
                case '<' or '[': depth++; break;
                case '>' or ']': depth--; break;
                case ',' when depth == 0:
                    parts.Add(list[start..i].Trim());
                    start = i + 1;
                    break;
            }
        }
        parts.Add(list[start..].Trim());
        return parts.ToArray();
    }
}
