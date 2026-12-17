using Mono.Cecil;
using Mono.Cecil.Cil;

namespace Rsre;

/// <summary>What <c>Key</c> can read with a <c>This</c>: by calls that run whatever else is in the world, and
/// (<c>Override</c>) only through an override on some other object. <c>Invokes</c>: it can also call a delegate.</summary>
internal sealed record ReadsByRow(string Key, string This, IReadOnlyCollection<string> Direct, IReadOnlyCollection<string> Override, bool Invokes) : IRow
{
    public string Text() => $"{Key}\t{This}\t{string.Join(',', Direct)}\t{string.Join(',', Override)}\t{(Invokes ? 1 : 0)}";
}

/// <summary><see cref="Reaches"/> the other way round, for one type of <c>this</c> and the entity types around it.</summary>
internal sealed class ReadsBy
{
    private sealed record Call(MethodDefinition To, bool Virtual, bool OnThis);
    private sealed record Body(HashSet<string> Reads, List<Call> Calls, bool Invokes);

    private static readonly string[] Library =
        ["System.", "UnityEngine.", "Unity.", "Mono.", "Microsoft.", "Newtonsoft.", "TMPro.", "ProtoBuf.", "SilentOrbit.", "<PrivateImplementationDetails>"];

    private readonly LoadedBuild _build;
    private readonly Dictionary<MethodDefinition, Body> _bodies = new();
    private readonly Dictionary<(TypeDefinition, MethodDefinition), MethodDefinition?> _dispatch = new();
    private readonly ILookup<MethodDefinition, MethodDefinition> _overrides;

    private ReadsBy(LoadedBuild b)
    {
        _build = b;
        _overrides = b.Methods.Where(m => m.IsVirtual).SelectMany(m => Reaches.Overridden(m).Select(of => (of, m))).ToLookup(x => x.of, x => x.m);
    }

    /// <summary><c>xref reads-by &lt;file&gt;</c>: <c>method key, type of this (empty: static), node types</c> per line. The row
    /// <c>*</c>: every name any method reads.</summary>
    public static List<IRow> All(LoadedBuild b, IEnumerable<string> lines)
    {
        var r = new ReadsBy(b);
        var methods = b.Methods.ToLookup(b.KeyOf);
        var types = b.Types.ToLookup(t => t.Name);
        var every = new SortedSet<string>(b.Methods.SelectMany(m => r.BodyOf(m).Reads), StringComparer.Ordinal);
        var rows = new List<IRow> { new ReadsByRow("*", "", every, [], false) };
        foreach (var c in lines.Select(l => l.Split('\t')))
        foreach (var m in methods[c[0]].Take(1))
        {
            var self = types[c[1]].FirstOrDefault(t => Up(t).Contains(m.DeclaringType));
            var around = c[2].Split(',').SelectMany(t => types[t]).SelectMany(Up).ToHashSet();
            rows.Add(r.Walk(m, self, around) with { This = c[1] });
        }
        return rows;
    }

    private ReadsByRow Walk(MethodDefinition start, TypeDefinition? self, HashSet<TypeDefinition> around)
    {
        var seen = new HashSet<(MethodDefinition, bool)>();
        var sets = new[] { new SortedSet<string>(StringComparer.Ordinal), new SortedSet<string>(StringComparer.Ordinal) };
        var invokes = false;
        var queue = new PriorityQueue<(MethodDefinition Method, bool OnSelf, int Over), int>();
        void Go(MethodDefinition m, bool onSelf, int over) => queue.Enqueue((m, onSelf, over), over);
        Go(start, self is not null, 0);
        while (queue.TryDequeue(out var at, out _))
        {
            if (!seen.Add((at.Method, at.OnSelf))) continue;
            var body = BodyOf(at.Method);
            sets[at.Over].UnionWith(body.Reads);
            invokes |= body.Invokes;
            foreach (var c in body.Calls)
            {
                var onSelf = c.OnThis && at.OnSelf;
                var runs = c.Virtual && onSelf ? Dispatch(self!, c.To) : null;
                Go(runs ?? c.To, onSelf, at.Over);
                if (!c.Virtual || runs is not null) continue;
                foreach (var o in _overrides[c.To].Where(o => !IsEntity(o.DeclaringType) || around.Contains(o.DeclaringType))) Go(o, false, 1);
            }
        }
        sets[1].ExceptWith(sets[0]);
        return new(_build.KeyOf(start), "", sets[0], sets[1], invokes);
    }

    private Body BodyOf(MethodDefinition m)
    {
        if (_bodies.TryGetValue(m, out var known)) return known;
        var body = new Body([], [], false);
        // library code reaches a game member only by a delegate or an override, and the callers' calls have those
        if (Library.Any(l => m.DeclaringType.FullName.StartsWith(l, StringComparison.Ordinal))) return _bodies[m] = body;
        foreach (var part in _build.WithFolds(m).Where(p => p.HasBody))
        foreach (var i in part.Body.Instructions)
        {
            if (i.OpCode.Code is Code.Ldfld or Code.Ldflda or Code.Ldsfld or Code.Ldsflda) body.Reads.Add(((FieldReference)i.Operand).Name);
            if (i.Operand is not MethodReference r || i.OpCode.Code == Code.Ldtoken) continue;
            if (r.Name.StartsWith("get_", StringComparison.Ordinal)) body.Reads.Add(r.Name[4..]);
            if (Invoked(r)) body = body with { Invokes = true };
            if (LoadedBuild.TryResolve(r) is not { } to) continue;
            // a struct's interface call names the struct (a using scope's Dispose)
            if (i.Previous is { OpCode.Code: Code.Constrained, Operand: TypeReference on } && Reaches.Def(on) is { } type && Dispatch(type, to) is { } exact)
            {
                body.Calls.Add(new(exact, false, false));
                continue;
            }
            var dispatched = i.OpCode.Code is Code.Callvirt or Code.Ldvirtftn && to.IsVirtual;
            body.Calls.Add(new(to, dispatched, part == m && !m.IsStatic && to.HasThis && OnThis(i, r)));
        }
        return _bodies[m] = body;
    }

    private static bool Invoked(MethodReference r) =>
        r.Name is "SendMessage" or "BroadcastMessage" or "SendMessageUpwards"
        || r.Name == "Invoke" && (r.DeclaringType.FullName.StartsWith("UnityEngine.Events.UnityEvent", StringComparison.Ordinal) || Reaches.Def(r.DeclaringType) is not { } d || d.BaseType?.Name == "MulticastDelegate");

    /// <summary>The call's receiver is the method's own <c>this</c>: what pushed it, back along straight code. Unsure = no.</summary>
    private static bool OnThis(Instruction call, MethodReference r)
    {
        if (call.OpCode.Code is not (Code.Call or Code.Callvirt)) return false;
        var need = r.Parameters.Count + 1;
        for (var i = call.Previous; i is not null; i = i.Previous)
        {
            if (i.OpCode.FlowControl is not (FlowControl.Next or FlowControl.Call or FlowControl.Meta)) return false;
            need -= Pushes(i);
            if (need <= 0) return need == 0 && i.OpCode.Code == Code.Ldarg_0;
            need += Pops(i);
        }
        return false;
    }

    private static int Pushes(Instruction i) => i.OpCode.StackBehaviourPush switch
    {
        StackBehaviour.Push0 => 0,
        StackBehaviour.Push1_push1 => 2,
        StackBehaviour.Varpush => i.Operand is MethodReference r && r.ReturnType.FullName == "System.Void" ? 0 : 1,
        _ => 1,
    };

    private static int Pops(Instruction i) => i.OpCode.StackBehaviourPop switch
    {
        StackBehaviour.Pop0 => 0,
        StackBehaviour.Pop1 or StackBehaviour.Popi or StackBehaviour.Popref => 1,
        StackBehaviour.Popi_popi_popi or StackBehaviour.Popref_popi_popi or StackBehaviour.Popref_popi_popi8 or StackBehaviour.Popref_popi_popr4
            or StackBehaviour.Popref_popi_popr8 or StackBehaviour.Popref_popi_popref => 3,
        StackBehaviour.Varpop => i.Operand is MethodReference r ? r.Parameters.Count + (r.HasThis && i.OpCode.Code != Code.Newobj ? 1 : 0) : 0,
        _ => 2,
    };

    /// <summary>What a <paramref name="self"/> runs for <paramref name="to"/>; null when that isn't found.</summary>
    private MethodDefinition? Dispatch(TypeDefinition self, MethodDefinition to)
    {
        if (_dispatch.TryGetValue((self, to), out var known)) return known;
        var over = Up(self).TakeWhile(t => t != to.DeclaringType)
            .SelectMany(t => t.Methods.Where(m => m.IsVirtual && m.Name.EndsWith(to.Name, StringComparison.Ordinal) && Reaches.Overridden(m).Contains(to))).FirstOrDefault();
        return _dispatch[(self, to)] = over ?? (to.IsAbstract ? null : to);
    }

    private static bool IsEntity(TypeDefinition t) => Up(t).Any(x => x.Name == "BaseNetworkable");

    private static IEnumerable<TypeDefinition> Up(TypeDefinition t)
    {
        for (TypeDefinition? x = t; x is not null; x = Reaches.Def(x.BaseType)) yield return x;
    }
}
