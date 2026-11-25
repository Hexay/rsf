namespace Rsre.Packet;

internal sealed record PacketMethod(
    string Key, string Name, int Depth, string? Via, string[] Kinds, string? Stop, string Status, string[] Ours, string[] Pins,
    string? Decomp, string[] Reads, string[] Writes, SortedDictionary<string, int> Rng, string[] Convars, string[] Statics, string[] Externals);

internal sealed record PacketConvar(string Name, string Kind, string? Default, string Member);

internal sealed record PacketReport(
    string Build, string System, int Depth, string[] TypePatterns, int TypeCount, int Ported, int Pinned, int Unported,
    List<PacketMethod> Methods, List<PacketConvar> Convars, List<string> Warnings, List<PacketField> Fields, List<PacketField> Written);

/// <summary>Joins a system's closure with the port tags, the pin globs and the decompile (README § packet).</summary>
internal sealed class PacketBuilder
{
    private readonly BuildIndex _index;
    private readonly LoadedBuild _b;
    private readonly SystemsConfig _cfg;
    private readonly List<ConvarRow> _convars;
    private readonly MethodFacts _facts;
    private readonly FieldFacts _fields;
    private readonly DecompLines _lines;
    private readonly Dictionary<string, List<string>> _ported = new();
    private readonly List<(PinDef Pin, Globs Globs)> _pins;

    public PacketBuilder(BuildIndex index, LoadedBuild b, SystemsConfig cfg, string repo, string buildDir)
    {
        _index = index;
        _b = b;
        _cfg = cfg;
        _convars = Convars.All(b).Cast<ConvarRow>().ToList();
        _facts = new MethodFacts(b, _convars);
        _fields = new FieldFacts(b);
        _lines = new DecompLines(buildDir);
        _pins = cfg.Pins.Select(p => (p, new Globs(p.Methods))).ToList();
        var resolver = new TagResolver(index);
        foreach (var r in PortTags.Scan(repo).Select(resolver.Resolve).Where(r => r.Ok))
        foreach (var m in r.Methods)
        {
            if (!_ported.TryGetValue(m.Key, out var list)) _ported[m.Key] = list = new();
            list.Add(r.Tag.Where);
        }
    }

    public IReadOnlyDictionary<string, List<string>> Ported => _ported;

    public string[] PinsOf(string dotted) => _pins.Where(p => p.Globs.Match(dotted)).Select(p => p.Pin.Name).ToArray();

    /// <summary>The closure only (no facts or lines): for the census, which needs membership.</summary>
    public Closure Close(SystemDef sys)
    {
        var c = new Closure(_b, _cfg, sys);
        c.Build(ConvarEntries(sys).Concat(ExplicitEntries(sys, c.Warnings)));
        return c;
    }

    /// <summary>A packet rooted at one method (every overload of <c>Type.Method</c>) instead of a system.</summary>
    public PacketReport ForMethod(string typeDotMethod)
    {
        var (sys, c) = CloseMethod(typeDotMethod);
        return Report(sys, c);
    }

    public (SystemDef Sys, Closure Closure) CloseMethod(string typeDotMethod)
    {
        var dot = typeDotMethod.LastIndexOf('.');
        if (dot <= 0) throw new ArgumentException("expected Type.Method or a system name from data/systems.toml");
        // `Outer+Inner` (port-tag spelling) is Cecil's `Outer/Inner`; the packet keeps the name as given.
        var q = new MemberQuery(typeDotMethod[..dot].Replace('+', '/'), typeDotMethod[(dot + 1)..], null);
        var roots = _b.Methods.Where(m => !IlHasher.IsGenerated(m) && q.Matches(m)).ToList();
        if (roots.Count == 0) throw new ArgumentException("no method " + typeDotMethod);
        // Subclasses too: a virtual call in the closure reaches their overrides.
        var sys = new SystemDef(typeDotMethod, roots.Select(r => Xref.Name(r.DeclaringType) + "+").Distinct().ToArray(), [], [], []);
        var c = new Closure(_b, _cfg, sys);
        var overrides = c.Types.SelectMany(t => t.Methods)
            .Where(m => m.IsVirtual && !m.IsNewSlot && roots.Any(r => r.Name == m.Name && r.Parameters.Count == m.Parameters.Count) && !roots.Contains(m));
        c.Build(roots.Select(r => (r, "root")).Concat(overrides.Select(o => (o, "override"))), typeEntries: false);
        return (sys, c);
    }

    public PacketReport ForSystem(SystemDef sys) => Report(sys, Close(sys));

    /// <summary><c>entries</c>: roots outside the type scan, e.g. a static queue <c>ServerMgr.Update</c> drives.</summary>
    private List<(Mono.Cecil.MethodDefinition, string)> ExplicitEntries(SystemDef sys, List<string> warnings)
    {
        var found = new List<(Mono.Cecil.MethodDefinition, string)>();
        foreach (var e in sys.Entries)
        {
            var dot = e.LastIndexOf('.');
            var q = new MemberQuery(e[..dot], e[(dot + 1)..], null);
            var hits = _b.Methods.Where(m => !IlHasher.IsGenerated(m) && q.Matches(m)).Select(m => (m, "entry")).ToList();
            if (hits.Count == 0) warnings.Add($"entry {e}: no match");
            found.AddRange(hits);
        }
        return found;
    }

    private IEnumerable<(Mono.Cecil.MethodDefinition, string)> ConvarEntries(SystemDef sys)
    {
        var commands = _convars.Where(c => c.Kind == "command" && sys.Convars.Any(p => c.Name.StartsWith(p, StringComparison.Ordinal)))
            .Select(c => c.Member).ToHashSet();
        return _b.Methods.Where(m => m.Module.Assembly.Name.Name == Closure.GameAssembly && commands.Contains(_b.KeyOf(m)))
            .Select(m => (m, "convar"));
    }

    private PacketReport Report(SystemDef sys, Closure c)
    {
        var methods = c.Nodes.Values
            .OrderBy(n => n.Depth).ThenBy(n => n.Key, StringComparer.Ordinal)
            .Select(Method).ToList();
        var read = methods.SelectMany(m => m.Convars).ToHashSet();
        var convars = _convars
            .Where(cv => read.Contains(cv.Name) || sys.Convars.Any(p => cv.Name.StartsWith(p, StringComparison.Ordinal)))
            .Select(cv => new PacketConvar(cv.Name, cv.Kind, cv.Default, cv.Member))
            .OrderBy(cv => cv.Name, StringComparer.Ordinal).ToList();
        return new PacketReport(_index.Build, sys.Name, _cfg.Depth, sys.Types, c.Types.Count,
            methods.Count(m => m.Status == "ported"), methods.Count(m => m.Status == "pinned"), methods.Count(m => m.Status == "unported"),
            methods, convars, c.Warnings, Fields(methods.SelectMany(m => m.Reads.Concat(m.Statics))), Written(methods));
    }

    private List<PacketField> Fields(IEnumerable<string> keys) =>
        keys.Distinct(StringComparer.Ordinal).Order(StringComparer.Ordinal)
            .Where(_facts.Defs.ContainsKey).Select(k => _fields.Describe(k, _facts.Defs[k])).ToList();

    /// Fields the closure writes and never reads (`creatorEntity` of a spawned rocket).
    private List<PacketField> Written(List<PacketMethod> methods)
    {
        var read = methods.SelectMany(m => m.Reads.Concat(m.Statics)).ToHashSet(StringComparer.Ordinal);
        return Fields(methods.SelectMany(m => m.Writes).Where(k => !read.Contains(k)));
    }

    private PacketMethod Method(Node n)
    {
        var f = _facts.Of(n.Def);
        var ours = _ported.GetValueOrDefault(n.Key)?.ToArray() ?? [];
        var pins = PinsOf(Closure.Dotted(_b, n.Def));
        var status = ours.Length > 0 ? "ported" : pins.Length > 0 ? "pinned" : "unported";
        return new PacketMethod(n.Key, Closure.Dotted(_b, n.Def), n.Depth, n.Via, n.Kinds.ToArray(), n.Stop, status, ours, pins,
            _lines.Find(n.Def), f.Reads.ToArray(), f.Writes.ToArray(), f.Rng, f.Convars.ToArray(), f.Statics.ToArray(), f.Externals.ToArray());
    }
}
