using System.Reflection.Metadata.Ecma335;
using ICSharpCode.Decompiler.TypeSystem;
using Mono.Cecil;
using Mono.Cecil.Cil;

namespace Rsre.Emit;

/// <summary>
/// Whether a game method can reach a field other than through the by-ref argument it is passed as, so a
/// copy in and out around the call is exact (DESIGN.md § Values). Walks the IL call graph: game callees,
/// static constructors, the game overrides a virtual or interface call can dispatch to (receiver type and
/// subtypes), and the <see cref="Callbacks"/> overrides of the types a BCL call is handed. A delegate
/// invoke, a BCL method taking a delegate, an unresolved call or more than <see cref="Budget"/> methods
/// count as reaching it. <c>RSRE_ALIAS_DEBUG</c> prints each verdict.
/// </summary>
/// <remarks>
/// Tried and dropped: a reverse closure from the methods naming the field. Any delegate target in it pulls
/// in every invoker, and then nearly the whole program (136k methods), so it proved less than this walk.
/// </remarks>
internal sealed class FieldAlias(string managedDir)
{
    private const int Budget = 20000;
    private static readonly string[] Callbacks = ["Equals", "GetHashCode", "CompareTo", "Compare", "ToString", "Dispose"];

    private readonly Dictionary<string, ModuleDefinition?> _modules = new();
    private readonly DefaultAssemblyResolver _resolver = Resolver(managedDir);
    private readonly Dictionary<(MethodDefinition, string), bool> _memo = new();
    private readonly Dictionary<(TypeDefinition, TypeDefinition), bool> _derives = new();
    private Dictionary<string, List<MethodDefinition>>? _byName;

    private static DefaultAssemblyResolver Resolver(string dir)
    {
        var r = new DefaultAssemblyResolver();
        r.AddSearchDirectory(dir);
        return r;
    }

    /// <summary>Whether <paramref name="callee"/> (and all it may call) never names <paramref name="field"/>.</summary>
    public bool Untouched(IMethod callee, IField field, bool virtualCall)
    {
        if (Def(callee.MemberDefinition) is not MethodDefinition m || Def(field.MemberDefinition) is not FieldDefinition f) return false;
        if (_memo.TryGetValue((m, f.FullName + virtualCall), out var known)) return known;
        var work = new Stack<MethodDefinition>();
        var seen = new HashSet<MethodDefinition>();
        var why = "";
        Push(m, virtualCall);
        var ok = Walk();
        if (Environment.GetEnvironmentVariable("RSRE_ALIAS_DEBUG") is not null) Console.Error.WriteLine($"alias {m.FullName} {f.Name}: {ok} {why} seen={seen.Count}");
        return _memo[(m, f.FullName + virtualCall)] = ok;

        bool Walk()
        {
            while (work.Count > 0)
            {
                if (seen.Count > Budget) return Fail("budget");
                var md = work.Pop();
                if (!md.HasBody)
                {
                    if (md.IsAbstract || md.IsRuntime || md.IsInternalCall || md.IsPInvokeImpl) continue;
                    return Fail("no body " + md.FullName);
                }
                foreach (var ins in md.Body.Instructions)
                {
                    if (ins.Operand is FieldReference fr)
                    {
                        if (fr.Name == f.Name && (fr.Resolve() is not { } fd || fd.FullName == f.FullName)) return Fail("named in " + md.FullName);
                        if (fr.DeclaringType.Resolve() is { } ft) Cctor(ft);
                        continue;
                    }
                    if (ins.Operand is not MethodReference mr) continue;
                    if (mr.Resolve() is not { } d) return Fail("unresolved " + mr.FullName);
                    Cctor(d.DeclaringType);
                    var isVirt = ins.OpCode.Code is Code.Callvirt or Code.Ldvirtftn;
                    if (IsGame(d.Module))
                    {
                        Push(d, isVirt);
                        continue;
                    }
                    if (IsDelegate(d.DeclaringType) || d.Parameters.Any(p => p.ParameterType.Resolve() is { } pt && IsDelegate(pt)))
                        return Fail("delegate " + d.FullName + " in " + md.FullName);
                    if (isVirt && (d.IsVirtual || d.IsAbstract)) PushOverrides(d.Name, d.DeclaringType);
                    if (!HandedTypes(mr, out var types)) return Fail("unresolved type handed to " + d.FullName + " in " + md.FullName);
                    foreach (var t in types)
                    foreach (var n in Callbacks)
                        PushOverrides(n, t);
                }
            }
            return true;
        }

        bool Fail(string reason)
        {
            why = reason;
            return false;
        }

        void Push(MethodDefinition d, bool isVirtual)
        {
            if (seen.Add(d)) work.Push(d);
            if (isVirtual && (d.IsVirtual || d.IsAbstract) && !d.IsFinal) PushOverrides(d.Name, d.DeclaringType);
        }

        void PushOverrides(string name, TypeDefinition receiver)
        {
            foreach (var o in ByName().GetValueOrDefault(name) ?? [])
                if (!seen.Contains(o) && Derives(o.DeclaringType, receiver) && seen.Add(o)) work.Push(o);
        }

        void Cctor(TypeDefinition t)
        {
            if (IsGame(t.Module) && t.Methods.FirstOrDefault(x => x.IsConstructor && x.IsStatic) is { } c && seen.Add(c)) work.Push(c);
        }
    }

    /// <summary>
    /// The types whose objects a BCL/Unity call is handed (generic arguments, reference parameters), so their
    /// game overrides may run inside it: game types and non-sealed BCL references; false when one won't resolve.
    /// </summary>
    private static bool HandedTypes(MethodReference mr, out List<TypeDefinition> types)
    {
        types = new();
        var refs = new List<TypeReference>();
        if (mr.HasThis && mr.DeclaringType is GenericInstanceType git) refs.AddRange(git.GenericArguments);
        if (mr is GenericInstanceMethod gim) refs.AddRange(gim.GenericArguments);
        refs.AddRange(mr.Parameters.Select(p => p.ParameterType is Mono.Cecil.ByReferenceType br ? br.ElementType : p.ParameterType).Where(t => t is not GenericParameter));
        for (var i = 0; i < refs.Count; i++)
        {
            var t = refs[i];
            if (t is Mono.Cecil.ArrayType at)
            {
                refs.Add(at.ElementType);
                continue;
            }
            if (t is GenericInstanceType gi) refs.AddRange(gi.GenericArguments);
            if (t is GenericParameter) continue;
            if (t.Resolve() is not { } td) return false;
            if (IsGame(td.Module) || !td.IsValueType && !td.IsSealed && !IsCollection(td)) types.Add(td);
        }
        return true;
    }

    /// <summary>A BCL collection: its own overrides are BCL code, its elements come in as generic arguments.</summary>
    private static bool IsCollection(TypeDefinition td) => td.Namespace is "System.Collections.Generic" or "System.Collections";

    private bool Derives(TypeDefinition t, TypeDefinition target)
    {
        if (t == target || t.FullName == target.FullName) return true;
        if (_derives.TryGetValue((t, target), out var known)) return known;
        var r = t.Interfaces.Any(i => i.InterfaceType.Resolve() is { } it && Derives(it, target))
            || t.BaseType?.Resolve() is { } b && Derives(b, target);
        return _derives[(t, target)] = r;
    }

    private static bool IsDelegate(TypeDefinition t) => t.BaseType?.FullName == "System.MulticastDelegate";

    private static bool IsGame(ModuleDefinition m) => IsGame(m.Assembly.Name.Name);

    /// <summary>Not the BCL or the engine: code that may name a game field.</summary>
    public static bool IsGame(string? assembly) => assembly is { } n
        && n != "mscorlib" && n != "netstandard" && !n.StartsWith("System", StringComparison.Ordinal) && !n.StartsWith("UnityEngine", StringComparison.Ordinal);

    /// <summary>Virtual game methods by name (an explicit interface implementation under its short name).</summary>
    private Dictionary<string, List<MethodDefinition>> ByName()
    {
        if (_byName is not null) return _byName;
        _byName = new();
        foreach (var file in Directory.GetFiles(managedDir, "*.dll"))
        {
            if (Module(Path.GetFileNameWithoutExtension(file)) is not { } mod || !IsGame(mod)) continue;
            foreach (var t in mod.GetTypes())
            foreach (var md in t.Methods.Where(x => x.IsVirtual))
            {
                var n = md.Name[(md.Name.LastIndexOf('.') + 1)..];
                if (!_byName.TryGetValue(n, out var l)) _byName[n] = l = new();
                l.Add(md);
            }
        }
        return _byName;
    }

    private IMemberDefinition? Def(IEntity e)
    {
        if (e.ParentModule?.AssemblyName is not { } asm || Module(asm) is not { } mod) return null;
        return mod.LookupToken(MetadataTokens.GetToken(e.MetadataToken)) as IMemberDefinition;
    }

    private ModuleDefinition? Module(string assembly)
    {
        if (_modules.TryGetValue(assembly, out var m)) return m;
        try
        {
            // through the resolver, so a resolved reference lands in the same module instance
            m = _resolver.Resolve(AssemblyNameReference.Parse(assembly))?.MainModule;
        }
        catch (Exception ex) when (ex is AssemblyResolutionException or BadImageFormatException)
        {
            m = null;
        }
        return _modules[assembly] = m;
    }
}
