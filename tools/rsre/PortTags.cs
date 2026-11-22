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

    /// <summary>Every tag under <c>&lt;repo&gt;/crates</c>, skipping cargo <c>target</c> dirs and <c>tests</c> (macro fixtures like <c>A.Ported</c>).</summary>
    public static List<PortTag> Scan(string repo)
    {
        var tags = new List<PortTag>();
        var errors = new List<string>();
        var crates = Path.Combine(repo, "crates");
        foreach (var path in Directory.EnumerateFiles(crates, "*.rs", SearchOption.AllDirectories).Order(StringComparer.Ordinal))
        {
            var rel = Path.GetRelativePath(repo, path).Replace('\\', '/');
            if (rel.Split('/') is var parts && (parts.Contains("target") || parts.Contains("tests"))) continue;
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
/// (or ends with) <c>A.B</c>. A tag naming only a type resolves to nothing (an error): prose like
/// "ServerMgr's …" would otherwise port every method of the type. Spellings that name the same
/// method also resolve: a generic type without its arity (<c>TimeCachedValue.Get</c>),
/// <c>T..ctor</c>, an explicit interface method in full or by its member
/// (<c>Item.Facepunch.Pool.IPooled.EnterPool</c>, <c>BaseAIBrain.SleepAI</c>), a local function
/// (<c>BasePlayer.ConnectedPlayersUpdate.UpdateMetabolism</c>); hint spellings: <see cref="MemberQuery.ParamsMatch"/>.
/// </summary>
internal sealed partial class TagResolver
{
    private const int MaxListed = 6;

    private sealed record Method(MethodEntry Entry, string Name, string[] Params);

    /// <summary>Dotted type name without generic arity → its methods (a generic and a plain type of one name share a key).</summary>
    private readonly Dictionary<string, List<Method>> _byType = new();

    [GeneratedRegex(@"`\d+")]
    private static partial Regex Arity();

    // `<Outer>g__Local|n_m`: C#'s name for local function `Local` of `Outer`
    [GeneratedRegex(@"^<(?<outer>\w+)>g__(?<local>\w+)\|")]
    private static partial Regex LocalFunction();

    public TagResolver(BuildIndex index)
    {
        foreach (var e in index.Methods)
        {
            var (name, ps) = ParseKey(e.Key);
            if (e.Generated)
            {
                // a local function resolves as `Outer.Local` (generated: it counts toward no coverage)
                if (e.Type.Contains('<') || LocalFunction().Match(name) is not { Success: true } lf) continue;
                name = lf.Groups["outer"].Value + "." + lf.Groups["local"].Value;
            }
            var dotted = Arity().Replace(e.Type.Replace('/', '.'), "");
            if (!_byType.TryGetValue(dotted, out var list)) _byType[dotted] = list = new List<Method>();
            list.Add(new Method(e, name, ps));
        }
    }

    public Resolution Resolve(PortTag tag)
    {
        var dotted = tag.Tag.Replace('+', '.');
        foreach (var (type, member) in Splits(dotted))
        {
            var types = MatchTypes(type);
            if (types.Count > 0 && ResolveIn(tag, types, member) is { } r) return r;
        }
        return MatchTypes(dotted).Count > 0
            ? Fail(tag, TypeOnly)
            : Fail(tag, "no such method or type");
    }

    public const string TypeOnly = "names a type, not a method: tag each ported method, or reword the line (not a tag)";

    /// <summary>(type, member) readings of a dotted tag, the last dot first; <c>T..ctor</c> is T's constructor.</summary>
    private static IEnumerable<(string Type, string Member)> Splits(string dotted)
    {
        foreach (var ctor in new[] { ".ctor", ".cctor" })
            if (dotted.EndsWith("." + ctor, StringComparison.Ordinal) && dotted.Length > ctor.Length + 1)
            {
                yield return (dotted[..^(ctor.Length + 1)], ctor);
                yield break;
            }
        for (var dot = dotted.LastIndexOf('.'); dot > 0; dot = dotted.LastIndexOf('.', dot - 1))
            yield return (dotted[..dot], dotted[(dot + 1)..]);
    }

    /// <summary>The tag's method among <paramref name="types"/>' <paramref name="member"/>s; null when none is so named.</summary>
    private Resolution? ResolveIn(PortTag tag, List<string> types, string member)
    {
        var all = types.SelectMany(t => _byType[t]).ToList();
        var named = all.Where(m => m.Name == member).ToList();
        if (named.Count == 0)
            named = all.Where(m => m.Name == "get_" + member || m.Name == "set_" + member).ToList();
        if (named.Count == 0)
            named = all.Where(m => m.Name.EndsWith("." + member, StringComparison.Ordinal)).ToList();
        if (named.Count == 0) return null;
        var hits = ByValueFirst(tag.Hint is null ? named : named.Where(m => MemberQuery.ParamsMatch(m.Params, tag.Hint)).ToList());
        var owners = hits.Select(m => m.Entry.Type).Distinct().ToList();
        if (owners.Count > 1)
            return Fail(tag, "ambiguous: " + string.Join(", ", owners));
        if (hits.Count > 1 && tag.Hint is null && !hits.All(m => m.Name.StartsWith("get_") || m.Name.StartsWith("set_")))
            return Fail(tag, $"ambiguous: {hits.Count} overloads; add a hint: " + Overloads(hits));
        if (hits.Count > 0) return new Resolution(tag, "method", hits.Select(m => m.Entry).ToList(), null);
        return Fail(tag, "no overload matches the hint: " + Overloads(named));
    }

    /// <summary>
    /// Of overloads that differ only in by-ref parameters, the one with the fewest: Unity pairs many
    /// statics with an <c>in</c> twin (<c>Vector3.Dot(Vector3,Vector3)</c> / <c>(in Vector3,in Vector3)</c>),
    /// and a hint that doesn't spell <c>in</c>/<c>ref</c> names the by-value one.
    /// </summary>
    private static List<Method> ByValueFirst(List<Method> hits)
    {
        if (hits.Count < 2) return hits;
        static string Twin(Method m) => m.Entry.Type + "::" + m.Name + "(" + string.Join(",", m.Params.Select(MemberQuery.ByValue)) + ")";
        var fewest = hits.GroupBy(Twin).ToDictionary(g => g.Key, g => g.Min(RefCount));
        return hits.Where(m => RefCount(m) == fewest[Twin(m)]).ToList();
    }

    private static int RefCount(Method m) => m.Params.Count(p => MemberQuery.ByValue(p) != p);

    /// <summary>The overloads as hints spell them (<see cref="MemberQuery.HintOf"/>), for an error to copy from.</summary>
    private static string Overloads(List<Method> ms) =>
        string.Join(" | ", ms.Take(MaxListed).Select(m => "(" + string.Join(",", m.Params.Select(MemberQuery.HintOf)) + ")")) + (ms.Count > MaxListed ? " | …" : "");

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
