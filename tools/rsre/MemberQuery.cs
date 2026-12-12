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

    /// <summary>Member <c>*</c> matches every member of the type (<c>xref callers 'MapUploader::*'</c>).</summary>
    public bool NameMatches(string name) => Member == "*" || name == Member;

    public bool Matches(MethodReference m) =>
        NameMatches(m.Name) && TypeMatches(m.DeclaringType, Type) && (Params is null || ParamsMatch(m.Parameters.Select(p => p.ParameterType.FullName).ToArray(), Params));

    public bool Matches(FieldReference f) => NameMatches(f.Name) && TypeMatches(f.DeclaringType, Type);

    /// <summary>Type <c>*</c> matches every type (<c>xref writes '*::*'</c>: the build's field stores).</summary>
    public static bool TypeMatches(TypeReference t, string query) => query == "*" || NameMatches(IlHasher.Normalize(t.GetElementType().FullName), query);

    /// <summary><paramref name="fullName"/> in Cecil form (<c>Ns.Outer/Inner</c>).</summary>
    public static bool NameMatches(string fullName, string query)
    {
        var dotted = fullName.Replace('/', '.');
        var q = query.Replace('/', '.');
        return dotted == q || dotted.EndsWith("." + q, StringComparison.Ordinal);
    }

    public static bool ParamsMatch(string[] actual, string[] wanted) =>
        actual.Length == wanted.Length && actual.Zip(wanted).All(p => ParamMatches(p.First, p.Second));

    /// <summary>
    /// Full name, or short names with C# aliases; a wanted name without <c>&lt;…&gt;</c> matches any generic
    /// arguments, and generic arity is ignored. Signature spellings count: <c>bool cached</c> (a parameter
    /// name), <c>params T[]</c>, <c>T?</c>, and a by-ref parameter without its <c>ref</c>/<c>out</c>.
    /// </summary>
    private static bool ParamMatches(string actual, string wanted)
    {
        // Cecil names by-ref params `T&`; hints spell them `out T` / `ref T` / `in T`.
        var byRef = false;
        foreach (var kw in new[] { "out ", "ref ", "in " })
            if (wanted.StartsWith(kw)) (wanted, byRef) = (wanted[kw.Length..].Trim(), true);
        if (wanted.StartsWith("params ")) wanted = wanted["params ".Length..].Trim();
        wanted = DropName(wanted);
        if (wanted.EndsWith('?')) wanted = $"Nullable<{wanted[..^1]}>";
        // Cecil names an `in` param `T& modreq(System.Runtime.InteropServices.InAttribute)`
        actual = ModReq().Replace(actual, "");
        if (byRef) wanted += "&";
        else if (!wanted.EndsWith('&') && actual.EndsWith('&')) actual = actual[..^1];
        if (IlHasher.Normalize(actual) == wanted) return true;
        var a = Arity().Replace(Short(actual), "");
        var w = Arity().Replace(Short(Alias().Replace(wanted, m => Aliases[m.Value])), "");
        return a == w || (!w.Contains('<') && DropGenericArgs(a) == w);
    }

    /// <summary>A key's parameter type without by-ref <c>&amp;</c> and <c>modreq(…)</c>.</summary>
    public static string ByValue(string actual) => ModReq().Replace(actual, "").TrimEnd('&');

    /// <summary>
    /// A key's parameter type as a hint spells it: short, C# alias, <c>T?</c>, <c>ref</c> for by-ref, and no
    /// generic arguments or arity (<c>Prefab`1&lt;T&gt;</c> → <c>Prefab</c>): backticks and <c>&lt;…&gt;</c> break rustdoc.
    /// </summary>
    public static string HintOf(string actual)
    {
        var t = ByValue(actual);
        var prefix = t.Length < ModReq().Replace(actual, "").Length ? "ref " : "";
        t = Short(t);
        if (NullableOf().Match(t) is { Success: true } n) return prefix + HintOf(n.Groups["t"].Value) + "?";
        return prefix + ClrName().Replace(Arity().Replace(DropGenericArgs(t), ""), m => CSharpNames[m.Value]);
    }

    /// <summary><c>List&lt;Item&gt;[]</c> → <c>List[]</c> (nested argument lists included).</summary>
    private static string DropGenericArgs(string t)
    {
        for (var prev = ""; prev != t;) (prev, t) = (t, GenericArgs().Replace(t, ""));
        return t;
    }

    [System.Text.RegularExpressions.GeneratedRegex(@"<[^<>]*>")]
    private static partial System.Text.RegularExpressions.Regex GenericArgs();

    [System.Text.RegularExpressions.GeneratedRegex(@"^Nullable`1<(?<t>.+)>$")]
    private static partial System.Text.RegularExpressions.Regex NullableOf();

    [System.Text.RegularExpressions.GeneratedRegex(@"\b(Boolean|Byte|SByte|Int16|UInt16|Int32|UInt32|Int64|UInt64|Single|Double|String|Object)\b")]
    private static partial System.Text.RegularExpressions.Regex ClrName();

    /// <summary><c>List&lt;Item&gt; items</c> → <c>List&lt;Item&gt;</c>: the type of a parameter written with its name.</summary>
    private static string DropName(string p)
    {
        var depth = 0;
        for (var i = p.Length - 1; i > 0; i--)
        {
            switch (p[i])
            {
                case '>' or ']': depth++; break;
                case '<' or '[': depth--; break;
                case ' ' when depth == 0:
                    var name = p[(i + 1)..];
                    return name.Length > 0 && (char.IsLetter(name[0]) || name[0] == '_') && name.All(c => char.IsLetterOrDigit(c) || c == '_')
                        ? p[..i].TrimEnd()
                        : p;
            }
        }
        return p;
    }

    [System.Text.RegularExpressions.GeneratedRegex(@"`\d+")]
    private static partial System.Text.RegularExpressions.Regex Arity();

    [System.Text.RegularExpressions.GeneratedRegex(@" mod(req|opt)\([^)]*\)")]
    private static partial System.Text.RegularExpressions.Regex ModReq();

    /// <summary>Drops every namespace / outer-type qualifier, generic arguments included: <c>NativeArray`1/ReadOnly&lt;System.Int16&gt;</c> → <c>ReadOnly&lt;Int16&gt;</c>.</summary>
    private static string Short(string type) => Qualifier().Replace(type, "");

    private static readonly Dictionary<string, string> Aliases = new()
    {
        ["bool"] = "Boolean", ["byte"] = "Byte", ["sbyte"] = "SByte", ["short"] = "Int16", ["ushort"] = "UInt16",
        ["int"] = "Int32", ["uint"] = "UInt32", ["long"] = "Int64", ["ulong"] = "UInt64", ["float"] = "Single",
        ["double"] = "Double", ["string"] = "String", ["object"] = "Object",
    };

    // after Aliases: static initializers run in textual order
    private static readonly Dictionary<string, string> CSharpNames = Aliases.ToDictionary(kv => kv.Value, kv => kv.Key);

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
