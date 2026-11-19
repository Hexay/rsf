using Mono.Cecil;

namespace Rsre.Packet;

internal sealed record QueueMethod(string Key, string Name, int Il, int? Lines, long Calls, string Owner, string? Decomp);

internal sealed record QueueEntry(QueueStep Step, QueueMethod[] Members);

/// <summary>
/// Joins a closure with the port tags, pins and census into a callee-first queue (README § queue).
/// Queued = unported, unpinned, census-called, IL (with folds) above <see cref="Trivial"/>, not a
/// <c>[closure] shared</c> helper unless it is an entry. Starts from the closure's queued nodes and
/// follows queued callees past its depth bound. Edges are direct calls only: a virtual call does not
/// wait on every override.
/// </summary>
internal sealed class QueuePlanner
{
    public const int Trivial = 12;

    private readonly LoadedBuild _b;
    private readonly PacketBuilder _builder;
    private readonly Globs _shared;
    private readonly IReadOnlyDictionary<string, CensusMethod> _calls;
    private readonly DecompLines _lines;
    private readonly List<MethodDefinition> _ported;

    public QueuePlanner(LoadedBuild b, PacketBuilder builder, SystemsConfig cfg, IReadOnlyDictionary<string, CensusMethod> calls, DecompLines lines)
    {
        _b = b;
        _builder = builder;
        _shared = new Globs(cfg.Shared);
        _calls = calls;
        _lines = lines;
        _ported = b.Methods.Where(m => m.Module.Assembly.Name.Name == Closure.GameAssembly && !IlHasher.IsGenerated(m)
                                       && builder.Ported.ContainsKey(b.KeyOf(m))).ToList();
    }

    public List<QueueEntry> Plan(Closure c)
    {
        var defs = new Dictionary<string, MethodDefinition>();
        var todo = new Queue<MethodDefinition>();
        void Add(MethodDefinition m)
        {
            if (defs.TryAdd(_b.KeyOf(m), m)) todo.Enqueue(m);
        }
        foreach (var n in c.Nodes.Values.OrderBy(n => n.Key, StringComparer.Ordinal))
            if (Queued(n.Def, entry: n.Depth == 0)) Add(n.Def);

        var edges = new Dictionary<string, string[]>();
        while (todo.TryDequeue(out var m))
        {
            var callees = c.Callees(m, overrides: false).Where(x => x != m && Queued(x, entry: false)).ToList();
            callees.ForEach(Add);
            edges[_b.KeyOf(m)] = callees.Select(_b.KeyOf).Distinct().Order(StringComparer.Ordinal).ToArray();
        }

        var waiters = new Dictionary<string, List<string>>();
        foreach (var p in _ported)
        foreach (var callee in c.Callees(p, overrides: false))
        {
            var k = _b.KeyOf(callee);
            if (!defs.ContainsKey(k)) continue;
            if (!waiters.TryGetValue(k, out var l)) waiters[k] = l = new();
            l.Add(_b.KeyOf(p));
        }

        return QueueGraph.Order(edges, k => waiters.GetValueOrDefault(k) ?? [])
            .Select(s => new QueueEntry(s, s.Members.Select(k => Describe(k, defs[k])).ToArray())).ToList();
    }

    private bool Queued(MethodDefinition m, bool entry)
    {
        var key = _b.KeyOf(m);
        if (_builder.Ported.ContainsKey(key) || !_calls.ContainsKey(key) || Il(m) <= Trivial) return false;
        var dotted = Closure.Dotted(_b, m);
        return _builder.PinsOf(dotted).Length == 0 && (entry || !_shared.Match(dotted));
    }

    private int Il(MethodDefinition m) => _b.WithFolds(m).Sum(x => x.HasBody ? x.Body.CodeSize : 0);

    private QueueMethod Describe(string key, MethodDefinition m)
    {
        var ps = string.Join(",", m.Parameters.Select(p => p.ParameterType.Name));
        var c = _calls[key];
        return new QueueMethod(key, $"{Closure.Dotted(_b, m)}({ps})", Il(m), _lines.BodyLines(m), c.Total,
            c.Systems.Length > 0 ? string.Join(",", c.Systems) : "-", _lines.Find(m));
    }
}
