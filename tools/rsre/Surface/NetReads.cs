using Mono.Cecil;
using Mono.Cecil.Cil;

namespace Rsre.Surface;

/// <summary>One read from the message stream. <see cref="Via"/> names a helper the walker did not enter.</summary>
internal sealed record ReadOp(string Read, string Name, bool Dynamic, string? Proto, string? Via = null, bool Guarded = false);

/// <summary>
/// The ordered <c>Network.NetRead</c> calls a handler makes, following helpers that receive the
/// message (<c>RPCMessage</c>, <c>NetRead</c> or <c>Message</c>) up to <see cref="_maxDepth"/> levels.
/// </summary>
internal sealed class NetReads(LoadedBuild build, int maxDepth, bool followVirtual)
{
    public const string NetRead = "Network.NetRead";
    private static readonly HashSet<string> Carriers = new() { "BaseEntity/RPCMessage", NetRead, "Network.Message" };

    private static readonly HashSet<string> Plain = new()
    {
        "Int8", "UInt8", "Int16", "UInt16", "Int32", "UInt32", "Int64", "UInt64", "Float", "Double", "Bool", "Bit",
        "VarUInt32", "Vector3", "Quaternion", "Ray", "Color", "Color32", "EntityID", "ItemID", "ItemContainerID",
        "GroupID", "PacketID", "String", "StringMultiLine", "StringRaw", "BytesWithSize", "BytesSegmentWithSize",
        "TemporaryBytesWithSize",
    };

    private static readonly Dictionary<string, string> Unmanaged = new()
    {
        ["System.Boolean"] = "Bool", ["System.Byte"] = "UInt8", ["System.SByte"] = "Int8", ["System.Int16"] = "Int16",
        ["System.UInt16"] = "UInt16", ["System.Int32"] = "Int32", ["System.UInt32"] = "UInt32", ["System.Int64"] = "Int64",
        ["System.UInt64"] = "UInt64", ["System.Single"] = "Float", ["System.Double"] = "Double",
        ["UnityEngine.Vector3"] = "Vector3", ["UnityEngine.Quaternion"] = "Quaternion", ["UnityEngine.Ray"] = "Ray",
        ["UnityEngine.Color"] = "Color", ["UnityEngine.Color32"] = "Color32", ["NetworkableId"] = "EntityID",
        ["ItemId"] = "ItemID", ["ItemContainerId"] = "ItemContainerID",
    };

    private readonly int _maxDepth = maxDepth;

    /// <summary>A local hoisted into a state machine: <c>&lt;requestId&gt;5__2</c>.</summary>
    private static readonly System.Text.RegularExpressions.Regex Hoisted = new(@"^<(\w+)>5__\d+$");

    public List<ReadOp> Walk(MethodDefinition m) => Walk(m, 0, new HashSet<MethodDefinition>());

    private List<ReadOp> Walk(MethodDefinition m, int depth, HashSet<MethodDefinition> active)
    {
        var ops = new List<ReadOp>();
        if (!m.HasBody || !active.Add(m)) return ops;
        var sm = StateMachine(m);
        var body = (sm ?? m).Body;
        var cfg = new Cfg(body, initialPathOnly: sm != null);
        foreach (var ins in body.Instructions)
        {
            if (ins.OpCode.Code is not (Code.Call or Code.Callvirt) || ins.Operand is not MethodReference r) continue;
            if (Xref.Name(r.DeclaringType) == NetRead)
            {
                if (ReadOf(r) is { } op) ops.Add(new ReadOp(op.Read, NameOf(ins), cfg.IsConditional(ins), op.Proto, Guarded: cfg.CanReturnBefore(ins)));
                continue;
            }
            if (IsBytesDeserialize(r) && ops.LastOrDefault(o => o.Read == "BytesWithSize" && o.Proto is null) is { } bytes)
            {
                ops[ops.LastIndexOf(bytes)] = bytes with { Proto = Xref.Name(r.DeclaringType) };
                continue;
            }
            if (!r.Parameters.Any(p => Carriers.Contains(Xref.Name(p.ParameterType)))) continue;
            if (LoadedBuild.TryResolve(r) is not { HasBody: true } def || active.Contains(def)) continue;
            var overridable = ins.OpCode.Code == Code.Callvirt && def.IsVirtual && !def.IsFinal;
            if (depth + 1 > _maxDepth || (overridable && !followVirtual))
            {
                if (overridable || MayRead(def)) ops.Add(new ReadOp("?", "?", true, null, build.KeyOf(def)));
                continue;
            }
            var dyn = cfg.IsConditional(ins) || overridable;
            var guarded = cfg.CanReturnBefore(ins);
            ops.AddRange(Walk(def, depth + 1, active).Select(o => o with { Dynamic = o.Dynamic || dyn, Guarded = o.Guarded || guarded }));
        }
        active.Remove(m);
        return ops;
    }

    /// <summary>An async or iterator method's body lives in its state machine's MoveNext.</summary>
    private static MethodDefinition? StateMachine(MethodDefinition m) =>
        m.CustomAttributes.FirstOrDefault(a => a.AttributeType.Name is "AsyncStateMachineAttribute" or "IteratorStateMachineAttribute")
            ?.ConstructorArguments[0].Value is TypeReference t
            ? t.Resolve()?.Methods.FirstOrDefault(x => x.Name == "MoveNext" && x.HasBody)
            : null;

    /// <summary>A helper outside the walk depth that touches the stream or passes the message on.</summary>
    private static bool MayRead(MethodDefinition m) =>
        m.Body.Instructions.Any(i => i.Operand is MethodReference r && (Xref.Name(r.DeclaringType) == NetRead
            || r.Parameters.Any(p => Carriers.Contains(Xref.Name(p.ParameterType)))));

    private static bool IsBytesDeserialize(MethodReference r) =>
        !r.HasThis && r.Name == "Deserialize" && r.Parameters.Count == 1 && r.Parameters[0].ParameterType.FullName == "System.Byte[]";

    /// <summary>The wire read a NetRead method makes; null for stream bookkeeping (Position, Unread, scopes, Peek).</summary>
    private static (string Read, string? Proto)? ReadOf(MethodReference r)
    {
        if (Plain.Contains(r.Name)) return (r.Name, null);
        if (r.Name == "ReadByte") return ("UInt8", null);
        if (r is not GenericInstanceMethod g || g.GenericArguments.Count != 1) return r.Name == "Read" ? ("Bytes", null) : null;
        var t = Xref.Name(g.GenericArguments[0]);
        return r.Name switch
        {
            "Read" => (Unmanaged.GetValueOrDefault(t, "Read<" + t + ">"), null),
            "Proto" or "ProtoDelta" => ("Proto", t),
            _ => null,
        };
    }

    /// <summary>Where the value goes: the field it is stored to, or the parameter it is passed as.</summary>
    private static string NameOf(Instruction read)
    {
        var next = read.Next;
        while (next != null && (next.OpCode.Name.StartsWith("conv.", StringComparison.Ordinal) || next.OpCode.Code == Code.Box)) next = next.Next;
        return next switch
        {
            { OpCode.Code: Code.Stfld or Code.Stsfld, Operand: FieldReference f } => Hoisted.Match(f.Name) is { Success: true } h ? h.Groups[1].Value : f.Name,
            { OpCode.Code: Code.Call or Code.Callvirt or Code.Newobj, Operand: MethodReference m } when m.Parameters.Count > 0
                && Xref.Name(m.DeclaringType) != NetRead && !m.Name.StartsWith("op_", StringComparison.Ordinal) =>
                m.Name.StartsWith("set_", StringComparison.Ordinal) ? m.Name[4..] : m.Parameters[^1].Name is { Length: > 0 } n ? n : "?",
            _ => "?",
        };
    }
}
