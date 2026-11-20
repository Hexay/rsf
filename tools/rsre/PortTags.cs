using System.Text.RegularExpressions;

namespace Rsre;

/// <summary>One <c>/// port: Type.Method[(Params)]</c> doc line (convention: docs/server/SERVER.md).</summary>
internal sealed record PortTag(string File, int Line, string Tag, string[]? Hint)
{
    public string Where => $"{File}:{Line}";
}

internal sealed record Resolution(PortTag Tag, string Kind, List<MethodEntry> Methods, string? Error)
{
    public bool Ok => Error is null;
}

internal static partial class PortTags
{
    // The name is the first dotted token (`+` = reflection's nested-type separator, `Outer+Inner.M`);
    // "(Params)" counts as an overload hint only when it touches it.
    [GeneratedRegex(@"^\s*///\s*port:\s*(?<tag>[A-Za-z_][A-Za-z0-9_.+]*[A-Za-z0-9_])(?:\((?<hint>[^)]*)\))?")]
    private static partial Regex TagLine();

    // A second method after the tag (`A / B`, `A, B`, `A + B`, `A and B`); mirrors tools/porttags/src/tagline.rs.
    [GeneratedRegex(@"^\s*(?:,|/|\+|&|(?<=\s)and\s)\s*(?<next>[A-Z][A-Za-z0-9_.+]*[A-Za-z0-9_])(?:\([^)]*\))?(?![A-Za-z0-9_'`’(]|[.+][A-Za-z0-9_.+])")]
    private static partial Regex MultiMethod();

    /// <summary>The tag of a <c>/// port:</c> line; throws on a line naming several methods (only the first would count).</summary>
    public static PortTag? Parse(string line, string file, int lineNo)
    {
        var m = TagLine().Match(line);
        if (!m.Success) return null;
        // a bare `B` counts only after a dotted tag, which qualifies it (`T.A / B` = `T.B`)
        var next = MultiMethod().Match(line[m.Length..]);
        if (next.Success && (m.Groups["tag"].Value.Contains('.') || next.Groups["next"].Value.Contains('.')))
            throw new FormatException($"{file}:{lineNo}: a `/// port:` line names several methods; one line per method (`porttags fix-multi`)");
        var hint = m.Groups["hint"].Success ? MemberQuery.SplitParams(m.Groups["hint"].Value) : null;
        return new PortTag(file, lineNo, m.Groups["tag"].Value, hint);
    }

    /// <summary>Every tag under <c>&lt;repo&gt;/crates</c>, skipping cargo <c>target</c> dirs.</summary>
    public static List<PortTag> Scan(string repo)
    {
        var tags = new List<PortTag>();
        var errors = new List<string>();
        var crates = Path.Combine(repo, "crates");
        foreach (var path in Directory.EnumerateFiles(crates, "*.rs", SearchOption.AllDirectories).Order(StringComparer.Ordinal))
        {
            var rel = Path.GetRelativePath(repo, path).Replace('\\', '/');
            if (rel.Split('/').Contains("target")) continue;
            var lines = File.ReadAllLines(path);
            for (var i = 0; i < lines.Length; i++)
            {
                try
                {
                    if (Parse(lines[i], rel, i + 1) is { } tag) tags.Add(tag);
                }
                catch (FormatException e)
                {
                    errors.Add(e.Message);
                }
            }
        }
        if (errors.Count > 0) throw new FormatException(string.Join("\n", errors));
        return tags;
    }
}

/// <summary>
/// Resolves tags to index entries: <c>A.B.C</c> is method <c>C</c> of a type whose dotted full name is
/// (or ends with) <c>A.B</c>; failing that, the whole tag as a type ports all its methods.
/// </summary>
internal sealed class TagResolver
{
    private const int MaxListed = 6;

    private sealed record Method(MethodEntry Entry, string Name, string[] Params);

    private readonly Dictionary<string, List<Method>> _byType = new();

    public TagResolver(BuildIndex index)
    {
        foreach (var e in index.Methods.Where(m => !m.Generated))
        {
            var dotted = e.Type.Replace('/', '.');
            if (!_byType.TryGetValue(dotted, out var list)) _byType[dotted] = list = new List<Method>();
            var (name, ps) = ParseKey(e.Key);
            list.Add(new Method(e, name, ps));
        }
    }

    public Resolution Resolve(PortTag tag)
    {
        var dotted = tag.Tag.Replace('+', '.');
        var dot = dotted.LastIndexOf('.');
        if (dot > 0)
        {
            var types = MatchTypes(dotted[..dot]);
            var member = dotted[(dot + 1)..];
            var named = types.SelectMany(t => _byType[t]).Where(m => m.Name == member).ToList();
            if (named.Count == 0)
                named = types.SelectMany(t => _byType[t]).Where(m => m.Name == "get_" + member || m.Name == "set_" + member).ToList();
            var hits = tag.Hint is null ? named : named.Where(m => MemberQuery.ParamsMatch(m.Params, tag.Hint)).ToList();
            var owners = hits.Select(m => m.Entry.Type).Distinct().ToList();
            if (owners.Count > 1)
                return Fail(tag, "ambiguous: " + string.Join(", ", owners));
            if (hits.Count > 1 && tag.Hint is null && !hits.All(m => m.Name.StartsWith("get_") || m.Name.StartsWith("set_")))
                return Fail(tag, $"ambiguous: {hits.Count} overloads; add a hint: " + string.Join(" | ", hits.Take(MaxListed).Select(m => "(" + string.Join(",", m.Params) + ")"))
                                 + (hits.Count > MaxListed ? " | …" : ""));
            if (hits.Count > 0) return new Resolution(tag, "method", hits.Select(m => m.Entry).ToList(), null);
            if (named.Count > 0) return Fail(tag, "no overload matches the hint");
        }

        var whole = MatchTypes(dotted);
        return whole.Count switch
        {
            1 => new Resolution(tag, "type", _byType[whole[0]].Select(m => m.Entry).ToList(), null),
            > 1 => Fail(tag, "ambiguous type: " + string.Join(", ", whole)),
            _ => Fail(tag, "no such method or type"),
        };
    }

    private static Resolution Fail(PortTag tag, string error) => new(tag, "-", new List<MethodEntry>(), error);

    /// <summary>Exact dotted name wins; otherwise every type whose name ends with it at a boundary.</summary>
    private List<string> MatchTypes(string dotted)
    {
        if (_byType.ContainsKey(dotted)) return [dotted];
        return _byType.Keys.Where(k => k.EndsWith("." + dotted, StringComparison.Ordinal)).ToList();
    }

    /// <summary><c>Type::Name`n(P1,P2)</c> → (Name, [P1, P2]).</summary>
    public static (string Name, string[] Params) ParseKey(string key)
    {
        var member = key[(key.IndexOf("::", StringComparison.Ordinal) + 2)..];
        var open = member.IndexOf('(');
        var name = member[..open];
        var tick = name.IndexOf('`');
        if (tick >= 0) name = name[..tick];
        return (name, MemberQuery.SplitParams(member[(open + 1)..member.LastIndexOf(')')]));
    }
}
