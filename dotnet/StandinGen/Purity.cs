using Mono.Cecil;
using Mono.Cecil.Cil;

namespace StandinGen;

/// Members of UnityEngine.Object types that may run vanilla anyway: their IL calls only the BCL, plain data
/// types, hand-written impls or other pure members (PrefabName, HasFlag, MaxHealth…). Anything reaching an
/// ECS-backed member stays throwing. Recursion is resolved conservatively (impure while being computed).
sealed class Purity(TypeSelection sel, ImplIndex impl)
{
    readonly Dictionary<MethodDefinition, bool> memo = new();
    readonly HashSet<TypeDefinition> closures = new();

    public bool IsPure(MethodDefinition m)
    {
        if (memo.TryGetValue(m, out var r)) return r;
        memo[m] = false;
        return memo[m] = Compute(m);
    }

    bool Compute(MethodDefinition m)
    {
        if (!m.HasBody || m.IsAbstract) return false;
        if (m.IsConstructor && !m.DeclaringType.Name.Contains('<') && (m.IsStatic || !m.DeclaringType.IsValueType)
            && m.DeclaringType.BaseType?.FullName != "System.Attribute") return false;
        foreach (var ins in m.Body.Instructions)
            if (ins.OpCode.Code is Code.Call or Code.Callvirt or Code.Newobj or Code.Ldftn or Code.Ldvirtftn
                && ins.Operand is MethodReference callee && !CalleeOk(callee, ins.OpCode.Code == Code.Newobj))
                return false;
        return true;
    }

    bool CalleeOk(MethodReference r, bool ctor)
    {
        var decl = sel.Resolve(r.DeclaringType);
        if (decl == null) return false;
        if (sel.Ext.Has(decl.FullName)) return true;
        bool generated = r.Name.StartsWith('<') || decl.Name.Contains('<');
        if (!generated && !sel.IsUnityObject(decl)) return true;
        if (ctor && !generated) return false;
        // A closure or state machine: everything it may run later must be pure too.
        if (ctor)
        {
            // An iterator's GetEnumerator news its own type: assume pure while that type is being checked.
            if (!closures.Add(decl)) return true;
            try { return decl.Methods.Where(x => x.HasBody).All(IsPure); }
            finally { closures.Remove(decl); }
        }
        if (!generated && impl.HasAny(decl.FullName, AccessorName(r.Name))) return true;
        MethodDefinition? md;
        try { md = r.Resolve(); } catch (AssemblyResolutionException) { return false; }
        return md != null && IsPure(md);
    }

    static string AccessorName(string n) => n.StartsWith("get_") || n.StartsWith("set_") ? n[4..] : n;
}
