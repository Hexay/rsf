using Mono.Cecil;
using Mono.Cecil.Cil;

namespace Rsre.Packet;

/// <summary>
/// One field a packet's methods read, classified for vector-probe generation (`replay probes-gen
/// --vectors`): <c>Entity</c> = declared on a BaseNetworkable subclass; <c>Edge</c> = holds an entity
/// (entity, EntityRef, NetworkableId, an interface only entities implement, or a collection of those); <c>Simple</c> = the tap encodes it;
/// <c>Saved</c> = some <c>Save(SaveInfo)</c> reads it (its body and callees to depth 2), so an entity's
/// disk save carries it. <c>Item</c> = the element type of an array or one-argument generic.
/// <c>Bases</c> = a held class's base types (<c>GameObjectRef</c> → <c>ResourceRef`1</c>), so a read of a
/// base's field (<c>ResourceRef`1::guid</c>) is known to go through this field.
/// </summary>
internal sealed record PacketField(string Key, string Name, string Type, string? Item, bool Static, bool Entity, bool Edge, bool Simple, bool Saved, string[] Bases);

internal sealed class FieldFacts
{
    private const int SaveDepth = 2;

    private readonly LoadedBuild _b;
    private HashSet<string>? _saved;

    public FieldFacts(LoadedBuild b) => _b = b;

    public PacketField Describe(string key, FieldDefinition f)
    {
        var t = f.FieldType;
        var item = t is ArrayType at ? at.ElementType : t is GenericInstanceType g && g.GenericArguments.Count == 1 ? g.GenericArguments[0] : null;
        var iface = EntityInterface(t) || (item is not null && EntityInterface(item));
        var edge = EntityLike(t) || (item is not null && EntityLike(item)) || iface;
        var simple = Scalar(t) || (item is not null && Scalar(item)) || iface;
        return new PacketField(key, f.Name, Xref.Name(t), item is null ? null : Xref.Name(item), f.IsStatic,
            Derives(f.DeclaringType, "BaseNetworkable"), edge, simple, !f.IsStatic && Saved().Contains(key),
            edge || simple ? [] : Bases(item ?? t));
    }

    private static string[] Bases(TypeReference t)
    {
        var out_ = new List<string>();
        for (var b = Resolve(t)?.BaseType; b is not null && b.FullName != "System.Object" && out_.Count < 8; b = Resolve(b)?.BaseType)
            out_.Add(IlHasher.Normalize((b is GenericInstanceType g ? g.ElementType : b).FullName));
        return [.. out_];
    }

    private static bool Derives(TypeReference? t, string name)
    {
        for (var i = 0; t is not null && i < 32; i++)
        {
            if (t.FullName == name) return true;
            t = Resolve(t)?.BaseType;
        }
        return false;
    }

    private static TypeDefinition? Resolve(TypeReference t)
    {
        try { return t.Resolve(); }
        catch (AssemblyResolutionException) { return null; }
    }

    private static bool EntityLike(TypeReference t) =>
        t.Name.StartsWith("EntityRef", StringComparison.Ordinal) || t.FullName == "NetworkableId" || Derives(t, "BaseNetworkable");

    private Dictionary<string, bool>? _ifaces;

    /// An interface every game-assembly implementor of which is a BaseNetworkable (`SamSite.ISamSiteTarget`).
    private bool EntityInterface(TypeReference t)
    {
        if (Resolve(t) is not { IsInterface: true } d) return false;
        _ifaces ??= new Dictionary<string, bool>(StringComparer.Ordinal);
        if (_ifaces.TryGetValue(d.FullName, out var known)) return known;
        var impls = _b.Types.Where(x => !x.IsInterface && x.Module.Assembly.Name.Name == Closure.GameAssembly && x.Interfaces.Any(i => i.InterfaceType.FullName == d.FullName)).ToList();
        return _ifaces[d.FullName] = impls.Count > 0 && impls.All(x => Derives(x, "BaseNetworkable"));
    }

    /// What ProbeValue encodes: primitives, enums, strings, Unity vectors, entities, one-field structs.
    private static bool Scalar(TypeReference t)
    {
        if (t.IsPrimitive || t.FullName is "System.String" or "UnityEngine.Vector3" or "UnityEngine.Vector2" or "UnityEngine.Quaternion") return true;
        if (EntityLike(t)) return true;
        var d = Resolve(t);
        if (d is null) return false;
        if (d.IsEnum) return true;
        var inst = d.IsValueType ? d.Fields.Where(x => !x.IsStatic).ToList() : null;
        return inst is { Count: 1 } && inst[0].FieldType.IsPrimitive;
    }

    private HashSet<string> Saved()
    {
        if (_saved is not null) return _saved;
        _saved = new HashSet<string>(StringComparer.Ordinal);
        var seen = new Dictionary<MethodDefinition, int>();
        var saves = _b.Methods.Where(m => m.Module.Assembly.Name.Name == Closure.GameAssembly && m.Name == "Save"
            && m.Parameters.Count == 1 && m.Parameters[0].ParameterType.Name == "SaveInfo");
        foreach (var m in saves) Walk(m, 0, seen);
        return _saved;
    }

    private void Walk(MethodDefinition m, int depth, Dictionary<MethodDefinition, int> seen)
    {
        if (seen.TryGetValue(m, out var at) && at <= depth) return;
        seen[m] = depth;
        foreach (var body in _b.WithFolds(m).Where(x => x.HasBody))
        foreach (var ins in body.Body.Instructions)
        {
            if (ins.Operand is FieldReference fr && ins.OpCode.Code is Code.Ldfld or Code.Ldflda && LoadedBuild.TryResolve(fr) is { } fd)
                _saved!.Add(IlHasher.Normalize(fd.DeclaringType.FullName) + "::" + fd.Name);
            else if (depth < SaveDepth && ins.Operand is MethodReference mr && ins.OpCode.Code is Code.Call or Code.Callvirt
                     && LoadedBuild.TryResolve(mr) is { } md && md.Module.Assembly.Name.Name == Closure.GameAssembly)
            {
                Walk(md, depth + 1, seen);
                if (ins.OpCode.Code == Code.Callvirt && md.IsVirtual)
                    foreach (var o in Overrides(md)) Walk(o, depth + 1, seen);
            }
        }
    }

    private ILookup<(string, int), MethodDefinition>? _overrides;

    /// `Health()` in a Save is BaseEntity's callvirt; the field read is in BaseCombatEntity's override.
    private IEnumerable<MethodDefinition> Overrides(MethodDefinition m)
    {
        _overrides ??= _b.Methods.Where(x => x.IsVirtual && !x.IsNewSlot && x.HasBody && x.Module.Assembly.Name.Name == Closure.GameAssembly)
            .ToLookup(x => (x.Name, x.Parameters.Count));
        return _overrides[(m.Name, m.Parameters.Count)].Where(o => o != m && Derives(o.DeclaringType, m.DeclaringType.FullName));
    }
}
