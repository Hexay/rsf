using Mono.Cecil;
using Mono.Cecil.Cil;

namespace Rsre.Surface;

/// <summary>
/// The top-level <c>Message.Type</c>s the server accepts from clients: the cases of
/// <c>ServerMgr.OnNetworkMessage</c>'s switch, each with the handler it calls and that handler's reads.
/// </summary>
internal static class SurfaceMessages
{
    private const string Dispatcher = "ServerMgr";
    private const string Entry = "OnNetworkMessage";
    private const string MessageType = "Network.Message/Type";
    /// <summary><c>Network.Defines.lowestUserPacket</c>: wire byte = type + 140.</summary>
    private const int WireOffset = 140;

    public static List<MessageEntry> All(LoadedBuild b)
    {
        var entry = b.Types.First(t => t.FullName == Dispatcher).Methods.First(m => m.Name == Entry && m.HasBody);
        var names = b.Types.First(t => Xref.Name(t) == MessageType).Fields.Where(f => f.HasConstant && f.Name is not ("First" or "Last" or "Count"))
            .ToDictionary(f => Convert.ToInt32(f.Constant), f => f.Name);
        var reads = new NetReads(b, maxDepth: 2, followVirtual: false);
        var rows = new List<MessageEntry>();
        foreach (var (value, target) in Cases(entry.Body))
        {
            if (!names.TryGetValue(value, out var name) || Handler(target) is not { } handler) continue;
            var args = Arg.From(SurfaceRpcs.Ordered(reads.Walk(handler)));
            rows.Add(new MessageEntry(name, value, value + WireOffset, b.KeyOf(handler), args,
                args.Select(a => a.Proto).FirstOrDefault(p => p != null)));
        }
        return rows.OrderBy(r => r.Id).ToList();
    }

    /// <summary>
    /// <c>ldc K; beq T</c> and <c>ldc K; sub; switch</c> dispatch (Roslyn's lowering of a switch over
    /// the type). Targets shared by several switch slots are the default case and are dropped.
    /// </summary>
    private static IEnumerable<(int Value, Instruction Target)> Cases(MethodBody body)
    {
        var cases = new List<(int, Instruction)>();
        var slots = new List<Instruction>();
        foreach (var i in body.Instructions)
        {
            if (i.OpCode.Code is Code.Beq or Code.Beq_S && Const(i.Previous) is { } k && i.Operand is Instruction t)
                cases.Add((k, t));
            if (i.OpCode.Code != Code.Switch) continue;
            var baseValue = i.Previous?.OpCode.Code == Code.Sub ? Const(i.Previous.Previous) ?? 0 : 0;
            var targets = (Instruction[])i.Operand;
            for (var n = 0; n < targets.Length; n++) cases.Add((baseValue + n, targets[n]));
            slots.AddRange(targets);
        }
        var fallback = slots.GroupBy(t => t).Where(g => g.Count() > 1).Select(g => g.Key).ToHashSet();
        return cases.Where(c => !fallback.Contains(c.Item2));
    }

    /// <summary>The first call from the case body that takes the message itself.</summary>
    private static MethodDefinition? Handler(Instruction from)
    {
        for (var i = from; i != null; i = i.Next)
            if (i.OpCode.Code is Code.Call or Code.Callvirt && i.Operand is MethodReference r
                && r.Parameters.Any(p => Xref.Name(p.ParameterType) == "Network.Message"))
                return LoadedBuild.TryResolve(r);
        return null;
    }

    private static int? Const(Instruction? i) => i?.OpCode.Code switch
    {
        >= Code.Ldc_I4_0 and <= Code.Ldc_I4_8 => i.OpCode.Code - Code.Ldc_I4_0,
        Code.Ldc_I4_S => (sbyte)i.Operand,
        Code.Ldc_I4 => (int)i.Operand,
        _ => null,
    };
}
