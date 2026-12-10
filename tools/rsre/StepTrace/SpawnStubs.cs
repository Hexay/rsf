using Mono.Cecil;
using Mono.Cecil.Cil;

namespace Rsre.StepTrace;

/// <summary>
/// The spawn idiom (<c>CreateEntity</c>, then <c>Spawn</c> / <c>SendNetworkUpdate</c> on the result) has no engine
/// in mono-oracle. In a traced method each such call becomes a static InternalCall <c>RsfSpawn::&lt;Type&gt;_&lt;Method&gt;</c>
/// taking the receiver (null for a static) then the original args; mono-oracle answers CreateEntity with a
/// stand-in entity of the prefab's type and skips Spawn / SendNetworkUpdate on a stand-in (vport_spawn.rs).
/// </summary>
internal sealed class SpawnStubs
{
    /// <summary>(declaring type, method name) of the calls replaced.</summary>
    private static readonly (string Type, string Name)[] Stubbed =
    [
        ("GameManager", "CreateEntity"),
        ("BaseNetworkable", "Spawn"),
        ("BaseNetworkable", "SendNetworkUpdate"),
        ("BaseNetworkable", "SendNetworkUpdateImmediate"),
    ];

    private readonly Dictionary<(ModuleDefinition, string), MethodReference> _made = new();
    public int Replaced { get; private set; }

    public void Rewrite(MethodDefinition m)
    {
        foreach (var ins in m.Body.Instructions)
        {
            if (ins.OpCode.Code is not (Code.Call or Code.Callvirt) || ins.Operand is not MethodReference r) continue;
            if (!Stubbed.Contains((r.DeclaringType.Name, r.Name))) continue;
            ins.OpCode = OpCodes.Call;
            ins.Operand = StubFor(m.Module, r);
            Replaced++;
        }
    }

    private MethodReference StubFor(ModuleDefinition module, MethodReference r)
    {
        var name = $"{r.DeclaringType.Name}_{r.Name}";
        if (_made.TryGetValue((module, name), out var have)) return have;
        var type = module.Types.FirstOrDefault(t => t.Name == "RsfSpawn" && t.Namespace == "");
        if (type is null)
        {
            type = new TypeDefinition("", "RsfSpawn", TypeAttributes.Public | TypeAttributes.Abstract | TypeAttributes.Sealed | TypeAttributes.BeforeFieldInit, module.TypeSystem.Object);
            module.Types.Add(type);
        }
        var md = new MethodDefinition(name, MethodAttributes.Public | MethodAttributes.Static | MethodAttributes.HideBySig, module.ImportReference(r.ReturnType))
        {
            ImplAttributes = MethodImplAttributes.InternalCall,
        };
        if (r.HasThis) md.Parameters.Add(new ParameterDefinition("self", ParameterAttributes.None, module.TypeSystem.Object));
        foreach (var p in r.Parameters) md.Parameters.Add(new ParameterDefinition(p.Name, ParameterAttributes.None, module.ImportReference(p.ParameterType)));
        type.Methods.Add(md);
        _made[(module, name)] = md;
        return md;
    }
}
