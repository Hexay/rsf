using Mono.Cecil;
using Mono.Cecil.Cil;
using Rsre.Surface;

namespace Rsre;

/// <summary>One client-bound RPC name with one argument layout, and every server method that sends it so.</summary>
internal sealed record ClientRpcRow(string Name, uint Hash, string[] Args, string[] Targets, string[] Callers) : IRow
{
    public string Text() => $"{Name}  {Hash}  ({string.Join(", ", Args)})\n    {string.Join(" ", Targets)}: {string.Join(" ", Callers)}";
}

/// <summary>
/// The server→client RPC surface: every <c>BaseEntity.ClientRPC(RpcTarget, …)</c> call site. The name
/// is the literal handed to the <c>RpcTarget</c> factory (<c>?</c> when it is not a literal in that
/// method); the layout is the <c>NetWrite</c> calls of the overload called, in order.
/// </summary>
internal static class ClientRpcs
{
    private const string Entity = "BaseEntity";
    private const string Target = "RpcTarget";
    private const string Unknown = "?";

    public static List<IRow> All(LoadedBuild b)
    {
        var layouts = new Dictionary<MethodDefinition, string[]>();
        var sites = new List<(string Name, string[] Args, string Target, string Caller)>();
        foreach (var method in b.Methods.Where(m => m.HasBody))
        foreach (var ins in method.Body.Instructions)
        {
            if (ins.OpCode.Code is not (Code.Call or Code.Callvirt) || ins.Operand is not MethodReference r) continue;
            if (!r.Name.StartsWith("ClientRPC", StringComparison.Ordinal) || r.Parameters.Count == 0) continue;
            if (Xref.Name(r.Parameters[0].ParameterType) != Target || Xref.Name(method.DeclaringType) == Entity && method.Name.StartsWith("ClientRPC", StringComparison.Ordinal)) continue;
            if (LoadedBuild.TryResolve(r) is not { } def || Xref.Name(def.DeclaringType) != Entity) continue;
            if (!layouts.TryGetValue(def, out var layout)) layouts[def] = layout = Layout(def);
            var args = r is GenericInstanceMethod g ? layout.Select(a => a.Replace("T1", WriteOf(g.GenericArguments[0]))).ToArray() : layout;
            var (name, target) = NameOf(ins);
            var owner = b.OwnerOf(method);
            sites.Add((name, args, target, Xref.Name(owner.DeclaringType) + "." + owner.Name));
        }

        return sites.GroupBy(s => (s.Name, Args: string.Join(",", s.Args)))
            .Select(g => (IRow)new ClientRpcRow(g.Key.Name, Rpcs.ManifestHash(g.Key.Name == Unknown ? "" : g.Key.Name), g.First().Args,
                g.Select(s => s.Target).Distinct().OrderBy(t => t, StringComparer.Ordinal).ToArray(),
                g.Select(s => s.Caller).Distinct().OrderBy(c => c, StringComparer.Ordinal).ToArray()))
            .OrderBy(r => ((ClientRpcRow)r).Name, StringComparer.OrdinalIgnoreCase).ThenBy(r => ((ClientRpcRow)r).Args.Length)
            .ToList();
    }

    public static string Summary(List<ClientRpcRow> rows) =>
        $"; {rows.Where(r => r.Name != Unknown).Select(r => r.Name.ToLowerInvariant()).Distinct().Count()} names, {rows.Sum(r => r.Callers.Length)} caller methods, {rows.Count(r => r.Name == Unknown)} layouts sent under a name built at run time";

    /// <summary>The nearest <c>RpcTarget</c> factory call before the send: the target is its first argument, so nothing else builds one in between.</summary>
    private static (string Name, string Target) NameOf(Instruction send)
    {
        for (var p = send.Previous; p != null; p = p.Previous)
        {
            if (p.OpCode.Code != Code.Call || p.Operand is not MethodReference f || Xref.Name(f.DeclaringType) != Target) continue;
            var index = f.Parameters.ToList().FindIndex(a => a.ParameterType.MetadataType == MetadataType.String);
            if (index < 0) continue;
            var pusher = StackArgs.Pusher(p, index) ?? FirstString(p);
            return (pusher is { OpCode.Code: Code.Ldstr, Operand: string s } ? s : Unknown, f.Name);
        }
        return (Unknown, Unknown);
    }

    /// <summary>When a later argument branches (`a ? b : c`), the stack walk stops: the name is still the first literal pushed.</summary>
    private static Instruction? FirstString(Instruction factory)
    {
        for (var p = factory.Previous; p != null; p = p.Previous)
        {
            if (p.OpCode.Code == Code.Ldstr) return p;
            if (p.OpCode.Code is Code.Call or Code.Callvirt && p.Operand is MethodReference m && Xref.Name(m.DeclaringType) == Target) return null;
        }
        return null;
    }

    private static string[] Layout(MethodDefinition overload)
    {
        var writes = new List<string>();
        var list = overload.Name == "ClientRPCList";
        foreach (var ins in overload.Body.Instructions)
        {
            if (ins.OpCode.Code is not (Code.Call or Code.Callvirt) || ins.Operand is not MethodReference r) continue;
            var onWrite = Xref.Name(r.DeclaringType) == "Network.NetWrite" || r.Parameters.Count > 0 && Xref.Name(r.Parameters[0].ParameterType) == "Network.NetWrite";
            if (!onWrite || r.Name is "Send" or "ClientRPCSend") continue;
            var name = r.Name switch
            {
                "Proto" when r is GenericInstanceMethod g => ProtoOf(g.GenericArguments[0]),
                "ClientRPCWrite" => "T1",
                "Write" => "Raw",
                _ => r.Name,
            };
            writes.Add(list && name == "T1" ? "List:T1" : name);
        }
        if (list) writes.Remove("Int32");
        return writes.ToArray();
    }

    /// <summary><c>NetworkWriteEx.WriteObject&lt;T&gt;</c>'s type switch.</summary>
    private static string WriteOf(TypeReference t) => t.Name switch
    {
        "Single" => "Float",
        "Byte" => "UInt8",
        "SByte" => "Int8",
        "Boolean" => "Bool",
        "NetworkableId" or "BaseEntity" or "EntityRef" => "EntityID",
        "ItemContainerId" => "ItemContainerID",
        "ItemId" => "ItemID",
        "BasePlayer" => "Player",
        "Byte[]" => "Bytes",
        "Int16" or "UInt16" or "Int32" or "UInt32" or "Int64" or "UInt64" or "String" or "Vector3" or "Vector4" or "Ray" or "Color" or "Color32" => t.Name,
        _ => ProtoOf(t),
    };

    private static string ProtoOf(TypeReference t) => "Proto:" + (t.DeclaringType is { } outer ? outer.Name + "." : "") + t.Name;
}
