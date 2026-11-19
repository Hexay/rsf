using Mono.Cecil;
using Mono.Cecil.Cil;

namespace Rsre.Packet;

/// <summary>A method of a packet: how it was reached and whether its callees were followed.</summary>
internal sealed class Node(MethodDefinition def, string key, int depth, string? via)
{
    public MethodDefinition Def { get; } = def;
    public string Key { get; } = key;
    public int Depth { get; } = depth;
    public string? Via { get; } = via;
    public SortedSet<string> Kinds { get; } = new(StringComparer.Ordinal);
    /// <summary><c>shared</c> (a [closure] shared glob) or <c>frontier</c> (past the depth bound): callees not followed.</summary>
    public string? Stop { get; set; }
}

/// <summary>
/// Entry points of a system and their call-graph closure (README § packet): breadth-first over
/// call/callvirt/newobj/ldftn of the method and its folded lambdas, Assembly-CSharp only; a virtual
/// call also reaches the system's overrides of it.
/// </summary>
internal sealed class Closure
{
    public const string GameAssembly = "Assembly-CSharp";

    private static readonly HashSet<string> UnityMessages =
    [
        "Awake", "Start", "OnEnable", "OnDisable", "OnDestroy", "Update", "FixedUpdate", "LateUpdate",
        "OnTriggerEnter", "OnTriggerExit", "OnTriggerStay", "OnCollisionEnter", "OnCollisionExit", "OnCollisionStay",
    ];

    private static readonly HashSet<string> InvokeCalls = ["Invoke", "InvokeRepeating", "InvokeRandomized", "CancelInvoke", "IsInvoking"];

    private readonly LoadedBuild _b;
    private readonly SystemsConfig _cfg;
    private readonly Globs _shared, _exclude;
    private readonly ILookup<string, MethodDefinition> _overrides;

    public HashSet<TypeDefinition> Types { get; }
    public Dictionary<MethodDefinition, Node> Nodes { get; } = new();
    public List<string> Warnings { get; } = new();

    public Closure(LoadedBuild b, SystemsConfig cfg, SystemDef sys)
    {
        _b = b;
        _cfg = cfg;
        _shared = new Globs(cfg.Shared);
        _exclude = new Globs(sys.Exclude);
        var isSystem = cfg.Systems.Any(s => s.Name == sys.Name);
        Types = ResolveTypes(sys.Types, isSystem ? cfg.Systems.Where(s => s.Name != sys.Name).SelectMany(s => s.Types).ToList() : []);
        _overrides = Types.SelectMany(t => t.Methods).Where(m => m.IsVirtual && !m.IsNewSlot).ToLookup(Signature);
    }

    public static string Dotted(LoadedBuild b, MethodDefinition m) => Xref.Name(m.DeclaringType).Replace('/', '.') + "." + m.Name;

    /// <param name="typeEntries">false: only <paramref name="extraEntries"/> (a single-method packet).</param>
    public void Build(IEnumerable<(MethodDefinition Method, string Kind)> extraEntries, bool typeEntries = true)
    {
        var queue = new Queue<Node>();
        void Enter(MethodDefinition m, string kind)
        {
            var owner = _b.OwnerOf(m);
            if (!Nodes.TryGetValue(owner, out var n))
            {
                Nodes[owner] = n = new Node(owner, _b.KeyOf(owner), 0, null);
                queue.Enqueue(n);
            }
            n.Kinds.Add(kind);
        }
        foreach (var (m, kind) in (typeEntries ? Entries() : []).Concat(extraEntries)) Enter(m, kind);

        while (queue.Count > 0)
        {
            var n = queue.Dequeue();
            if (n.Stop is null && _shared.Match(Dotted(_b, n.Def)) && n.Depth > 0) n.Stop = "shared";
            if (n.Stop is null && n.Depth >= _cfg.Depth) n.Stop = "frontier";
            if (n.Stop is not null) continue;
            foreach (var callee in Callees(n.Def))
            {
                if (Nodes.ContainsKey(callee) || _exclude.Match(Dotted(_b, callee))) continue;
                var c = new Node(callee, _b.KeyOf(callee), n.Depth + 1, n.Key);
                Nodes[callee] = c;
                queue.Enqueue(c);
            }
        }
    }

    /// <summary>RPCs, invoke/delegate targets, lifecycle names (<c>[closure] entry_methods</c>) and Unity messages of the system's types.</summary>
    private IEnumerable<(MethodDefinition, string)> Entries()
    {
        var lifecycle = _cfg.EntryMethods.ToHashSet();
        foreach (var t in Types)
        foreach (var m in t.Methods.Where(m => !IlHasher.IsGenerated(m)))
        {
            if (m.CustomAttributes.Any(a => Xref.Name(a.AttributeType) == Rpcs.Attribute)) yield return (m, "rpc");
            if (lifecycle.Contains(m.Name)) yield return (m, "lifecycle");
            if (UnityMessages.Contains(m.Name) && m.Parameters.Count <= 1) yield return (m, "unity");
            foreach (var target in InvokeTargets(t, m)) yield return (target, "invoke");
        }
    }

    /// <summary><c>Invoke(Action, …)</c> family via <c>ldftn</c>, and Unity's string form via <c>ldstr</c>.</summary>
    private IEnumerable<MethodDefinition> InvokeTargets(TypeDefinition t, MethodDefinition m)
    {
        foreach (var body in _b.WithFolds(m).Where(x => x.HasBody))
        foreach (var ins in body.Body.Instructions)
        {
            var next = NextCall(ins);
            if (next is null || !InvokeCalls.Contains(next.Name)) continue;
            if (ins.OpCode.Code == Code.Ldftn && ins.Operand is MethodReference r && LoadedBuild.TryResolve(r) is { } d && !IlHasher.IsGenerated(d))
                yield return d;
            else if (ins.OpCode.Code == Code.Ldstr && ins.Operand is string name)
                foreach (var d2 in Hierarchy(t).SelectMany(x => x.Methods).Where(x => x.Name == name && x.Parameters.Count == 0).Take(1))
                    yield return d2;
        }
    }

    private static MethodReference? NextCall(Instruction ins)
    {
        for (var i = ins.Next; i is not null && i.Offset - ins.Offset < 24; i = i.Next)
            if (i.OpCode.Code is Code.Call or Code.Callvirt) return i.Operand as MethodReference;
        return null;
    }

    /// <summary>Distinct Assembly-CSharp callees of the method and its folds, plus (<paramref name="overrides"/>) the system's overrides of virtual ones.</summary>
    public IEnumerable<MethodDefinition> Callees(MethodDefinition m, bool overrides = true)
    {
        var seen = new HashSet<MethodDefinition>();
        foreach (var body in _b.WithFolds(m).Where(x => x.HasBody))
        foreach (var ins in body.Body.Instructions)
        {
            if (ins.OpCode.Code is not (Code.Call or Code.Callvirt or Code.Newobj or Code.Ldftn or Code.Ldvirtftn)
                || ins.Operand is not MethodReference r || LoadedBuild.TryResolve(r) is not { } d) continue;
            if (d.Module.Assembly.Name.Name != GameAssembly || IlHasher.IsGenerated(d)) continue;
            if (seen.Add(d)) yield return d;
            if (!overrides || !d.IsVirtual || ins.OpCode.Code == Code.Call) continue;
            foreach (var o in _overrides[Signature(d)].Where(o => o != d && Inherits(o.DeclaringType, d.DeclaringType)))
                if (seen.Add(o)) yield return o;
        }
    }

    private static string Signature(MethodDefinition m) => m.Name + "(" + string.Join(",", m.Parameters.Select(p => p.ParameterType.FullName)) + ")";

    private static IEnumerable<TypeDefinition> Hierarchy(TypeDefinition t)
    {
        for (TypeDefinition? cur = t; cur is not null; cur = cur.BaseType is { } bt ? Resolve(bt) : null) yield return cur;
    }

    private static bool Inherits(TypeDefinition t, TypeDefinition ancestor) =>
        Hierarchy(t).Any(x => x == ancestor) || (ancestor.IsInterface && Hierarchy(t).Any(x => x.Interfaces.Any(i => Xref.Name(i.InterfaceType) == Xref.Name(ancestor))));

    private static TypeDefinition? Resolve(TypeReference t)
    {
        try { return t.Resolve(); }
        catch (AssemblyResolutionException) { return null; }
    }

    /// <summary>
    /// <c>T</c> = the type, <c>T+</c> = it and its subclasses, minus subclass trees another system names
    /// (IOEntity+ leaves AutoTurret to turrets); nested types come along.
    /// </summary>
    private HashSet<TypeDefinition> ResolveTypes(string[] patterns, List<string> otherSystems)
    {
        var all = _b.Types.Where(t => t.Module.Assembly.Name.Name == GameAssembly).ToList();
        var byName = all.GroupBy(Xref.Name).ToDictionary(g => g.Key, g => g.First());
        var claimed = new HashSet<string>();
        foreach (var o in otherSystems.Select(p => p.TrimEnd('+')))
        {
            claimed.UnionWith(all.Where(t => MemberQuery.NameMatches(Xref.Name(t), o)).Select(Xref.Name));
            claimed.UnionWith(Xref.Subclasses(_b, o).Cast<TypeRow>().Select(r => r.Type));
        }
        var set = new HashSet<TypeDefinition>();
        foreach (var p in patterns)
        {
            var withSubs = p.EndsWith('+');
            var q = p.TrimEnd('+');
            var roots = all.Where(t => MemberQuery.NameMatches(Xref.Name(t), q)).ToList();
            if (roots.Count == 0) { Warnings.Add($"type {q}: no match"); continue; }
            set.UnionWith(roots);
            if (withSubs)
                foreach (var row in Xref.Subclasses(_b, q).Cast<TypeRow>())
                    if (!claimed.Contains(row.Type) && byName.TryGetValue(row.Type, out var sub)) set.Add(sub);
        }
        foreach (var t in set.ToList()) AddNested(t, set);
        return set;
    }

    private static void AddNested(TypeDefinition t, HashSet<TypeDefinition> set)
    {
        foreach (var n in t.NestedTypes.Where(n => !IlHasher.IsGenerated(n)))
            if (set.Add(n)) AddNested(n, set);
    }
}
