using Mono.Cecil;
using Mono.Cecil.Cil;

namespace Rsre.Surface;

/// <summary>
/// Basic blocks of one method body over normal control flow (exception edges ignored), to tell
/// whether an instruction always runs at a fixed point of the method.
/// </summary>
internal sealed class Cfg
{
    private readonly List<Instruction[]> _blocks = new();
    private readonly Dictionary<Instruction, int> _blockOf = new();
    private readonly List<int>[] _succ;
    private readonly Dictionary<int, bool> _conditional = new();

    /// <param name="initialPathOnly">For an async/iterator MoveNext: branches on the state local only take
    /// their fall-through (the first run), so code before the first await counts as straight-line.</param>
    public Cfg(MethodBody body, bool initialPathOnly = false)
    {
        var state = initialPathOnly ? StateLocal(body) : null;
        var ins = body.Instructions;
        var leaders = new HashSet<Instruction> { ins[0] };
        foreach (var h in body.ExceptionHandlers)
        {
            leaders.Add(h.TryStart);
            leaders.Add(h.HandlerStart);
            if (h.FilterStart != null) leaders.Add(h.FilterStart);
        }
        foreach (var i in ins)
        {
            foreach (var t in Targets(i)) leaders.Add(t);
            if (EndsBlock(i) && i.Next != null) leaders.Add(i.Next);
        }
        var cur = new List<Instruction>();
        foreach (var i in ins)
        {
            if (leaders.Contains(i) && cur.Count > 0) { _blocks.Add(cur.ToArray()); cur.Clear(); }
            _blockOf[i] = _blocks.Count;
            cur.Add(i);
        }
        _blocks.Add(cur.ToArray());

        _succ = new List<int>[_blocks.Count];
        for (var b = 0; b < _blocks.Count; b++)
        {
            var last = _blocks[b][^1];
            var test = last.Previous?.OpCode.Code is >= Code.Ldc_I4_M1 and <= Code.Ldc_I4 ? last.Previous.Previous : last.Previous;
            var onState = state != null && last.OpCode.FlowControl == FlowControl.Cond_Branch && LocalIndex(test) == state;
            var s = onState ? new List<int>() : Targets(last).Select(t => _blockOf[t]).ToList();
            if (FallsThrough(last) && b + 1 < _blocks.Count) s.Add(b + 1);
            _succ[b] = s;
        }
    }

    /// <summary>
    /// True when <paramref name="i"/> is skipped on some path that later rejoins real work (a call or
    /// store reachable from it), or sits in a loop or exception handler. Paths that skip it and only
    /// return (guard exits) do not count: the payload layout is the same either way.
    /// </summary>
    public bool IsConditional(Instruction i)
    {
        var b = _blockOf[i];
        if (_conditional.TryGetValue(b, out var c)) return c;
        var after = Reach(_succ[b], -1);
        if (b == 0) c = after.Contains(b);
        else if (!Reach(new[] { 0 }, -1).Contains(b)) c = true;
        else
        {
            var avoid = Reach(new[] { 0 }, b);
            c = after.Contains(b) || after.Any(x => avoid.Contains(x) && !Trivial(_blocks[x]));
        }
        return _conditional[b] = c;
    }

    /// <summary>True when some path from the method entry returns without passing <paramref name="i"/>.</summary>
    public bool CanReturnBefore(Instruction i)
    {
        var b = _blockOf[i];
        return b != 0 && Reach(new[] { 0 }, b).Any(x => _blocks[x][^1].OpCode.FlowControl == FlowControl.Return);
    }

    private HashSet<int> Reach(IEnumerable<int> from, int blocked)
    {
        var seen = new HashSet<int>();
        var stack = new Stack<int>(from.Where(x => x != blocked));
        while (stack.Count > 0)
        {
            var x = stack.Pop();
            if (!seen.Add(x)) continue;
            foreach (var s in _succ[x]) if (s != blocked) stack.Push(s);
        }
        return seen;
    }

    /// <summary>Roslyn's MoveNext prologue: <c>ldarg.0; ldfld &lt;&gt;1__state; stloc N</c>.</summary>
    private static int? StateLocal(MethodBody body)
    {
        var i = body.Instructions;
        return i.Count > 2 && i[1].Operand is FieldReference { Name: "<>1__state" } ? LocalIndex(i[2], store: true) : null;
    }

    private static int? LocalIndex(Instruction? i, bool store = false) => i?.OpCode.Code switch
    {
        Code.Ldloc_0 or Code.Stloc_0 when (i.OpCode.Code == Code.Stloc_0) == store => 0,
        Code.Ldloc_1 or Code.Stloc_1 when (i.OpCode.Code == Code.Stloc_1) == store => 1,
        Code.Ldloc_2 or Code.Stloc_2 when (i.OpCode.Code == Code.Stloc_2) == store => 2,
        Code.Ldloc_3 or Code.Stloc_3 when (i.OpCode.Code == Code.Stloc_3) == store => 3,
        Code.Ldloc_S or Code.Ldloc when !store => ((VariableDefinition)i.Operand).Index,
        Code.Stloc_S or Code.Stloc when store => ((VariableDefinition)i.Operand).Index,
        _ => null,
    };

    /// <summary>No real work: async completion (<c>&lt;&gt;1__state = -2; builder.SetResult()</c>) is the shared exit of every return.</summary>
    private static bool Trivial(Instruction[] block) => block.All(i => i.OpCode.Code is not (
        Code.Call or Code.Callvirt or Code.Newobj or Code.Stfld or Code.Stsfld or Code.Stelem_Any or Code.Stelem_Ref
        or Code.Stelem_I4 or Code.Stobj) || i.Operand is MethodReference { Name: "SetResult" } or FieldReference { Name: "<>1__state" }
        || (i.OpCode.Code == Code.Stfld && i.Previous?.OpCode.Code == Code.Ldnull));

    private static IEnumerable<Instruction> Targets(Instruction i) => i.Operand switch
    {
        Instruction t when i.OpCode.FlowControl is FlowControl.Branch or FlowControl.Cond_Branch => new[] { t },
        Instruction[] ts => ts,
        _ => Array.Empty<Instruction>(),
    };

    private static bool EndsBlock(Instruction i) =>
        i.OpCode.FlowControl is FlowControl.Branch or FlowControl.Cond_Branch or FlowControl.Return or FlowControl.Throw;

    private static bool FallsThrough(Instruction i) =>
        i.OpCode.FlowControl is not (FlowControl.Branch or FlowControl.Return or FlowControl.Throw);
}

/// <summary>Which instruction pushed a call's argument, by walking stack effects backwards.</summary>
internal static class StackArgs
{
    /// <summary>The instruction that pushed argument <paramref name="index"/> (0 = `this` for instance calls).</summary>
    public static Instruction? Pusher(Instruction call, int index)
    {
        var argc = ArgCount((MethodReference)call.Operand);
        var depth = argc - 1 - index;
        for (var p = call.Previous; p != null; p = p.Previous)
        {
            if (p.OpCode.FlowControl is FlowControl.Branch or FlowControl.Cond_Branch or FlowControl.Return or FlowControl.Throw) return null;
            var (pop, push) = Effect(p);
            if (depth < push) return p;
            depth = depth - push + pop;
        }
        return null;
    }

    public static int ArgCount(MethodReference m) => m.Parameters.Count + (m.HasThis ? 1 : 0);

    private static (int Pop, int Push) Effect(Instruction i)
    {
        if (i.Operand is MethodReference m && i.OpCode.Code is Code.Call or Code.Callvirt or Code.Newobj)
        {
            var pop = i.OpCode.Code == Code.Newobj ? m.Parameters.Count : ArgCount(m);
            var push = i.OpCode.Code == Code.Newobj || m.ReturnType.MetadataType != MetadataType.Void ? 1 : 0;
            return (pop, push);
        }
        return (Pops(i.OpCode.StackBehaviourPop), Pushes(i.OpCode.StackBehaviourPush));
    }

    private static int Pops(StackBehaviour s) => s switch
    {
        StackBehaviour.Pop0 => 0,
        StackBehaviour.Pop1 or StackBehaviour.Popi or StackBehaviour.Popref => 1,
        StackBehaviour.Pop1_pop1 or StackBehaviour.Popi_pop1 or StackBehaviour.Popi_popi or StackBehaviour.Popi_popi8
            or StackBehaviour.Popi_popr4 or StackBehaviour.Popi_popr8 or StackBehaviour.Popref_pop1 or StackBehaviour.Popref_popi => 2,
        StackBehaviour.Popi_popi_popi or StackBehaviour.Popref_popi_popi or StackBehaviour.Popref_popi_popi8
            or StackBehaviour.Popref_popi_popr4 or StackBehaviour.Popref_popi_popr8 or StackBehaviour.Popref_popi_popref => 3,
        _ => 0,
    };

    private static int Pushes(StackBehaviour s) => s switch
    {
        StackBehaviour.Push0 => 0,
        StackBehaviour.Push1_push1 => 2,
        _ => 1,
    };
}
