using System.Text.RegularExpressions;
using Mono.Cecil;

namespace StandinGen;

/// Methods, operators and constructors (including the hidden Chain constructor). Plain data types
/// (TypeSelection.RunsVanilla) get vanilla's decompiled bodies, with the throwing body as compile fallback.
sealed class MemberEmit(Signatures sig, ImplIndex impl, TypeSelection sel, Bodies bodies, Purity purity)
{
    const string Chain = "global::Rsf.Standin.Chain";

    public void Methods(TypeUnit u)
    {
        foreach (var m in u.Def.Methods)
        {
            if (m.IsGetter || m.IsSetter || m.IsAddOn || m.IsRemoveOn || m.IsFire || m.Name.StartsWith('<')) continue;
            if (m.IsConstructor) { if (m.IsStatic) StaticCtor(u, m); else Ctor(u, m); continue; }
            Method(u, m);
        }
        if (u.Kind == "class") ChainCtor(u);
    }

    static string Body(string label, bool body) => body ? $" {{ throw __rsf.Of(\"{label}\"); }}" : ";";

    string? Vanilla(TypeUnit u, MethodDefinition m) =>
        sel.RunsVanilla(u.Def) || (u.Included && !m.IsConstructor || TypeSelection.IsEngineManaged(u.Def)) && purity.IsPure(m) ? bodies.Body(m) : null;

    /// Adds the member with its vanilla body when there is one, else the throwing text.
    void AddBodied(TypeUnit u, string kind, MethodDefinition m, string sigText, string head, string thrown, string? vanilla)
    {
        if (vanilla == null) { u.Add(kind, m.Name, sigText, head + thrown); return; }
        u.Add(kind, m.Name, sigText, head + " " + vanilla, "body").Fallback = head + thrown;
    }

    void Method(TypeUnit u, MethodDefinition m)
    {
        bool isOp = m.IsSpecialName && m.IsStatic && m.Name.StartsWith("op_");
        bool isConv = isOp && m.Name is "op_Implicit" or "op_Explicit";
        string kind = isConv ? "conversion" : isOp && Meta.Operators.ContainsKey(m.Name) ? "operator" : "method";
        bool isExplicit = Meta.IsExplicit(m);
        if (m.Name == "Finalize" && m.Parameters.Count == 0 && m.IsVirtual) { u.Drop(kind, m.Name, "", "finalizer: not mirrored"); return; }
        if (m.CallingConvention == MethodCallingConvention.VarArg) { u.Drop(kind, m.Name, "", "varargs: __arglist"); return; }
        bool burst = m.Name.EndsWith(BurstSuffix);
        if (!isExplicit && !burst && !Meta.IsIdent(m.Name)) { u.Drop(kind, m.Name, "", "bad name: " + m.Name); return; }

        var norm = new List<string>();
        // Everything is public in the stand-in: a non-public extension would clash with public ones
        // (Facepunch.Pool.Contains vs UnityEngine.StringEx.Contains), so it stays a plain static.
        bool ext = m.IsPublic && Meta.HasAttr(m, "ExtensionAttribute") && u.Parent == null && u.Def.IsAbstract && u.Def.IsSealed && !u.Def.HasGenericParameters;
        var ps = sig.Params(m.Parameters, ext, norm);
        var ret = ps == null ? null : sig.Return(m.ReturnType);
        var sigText = $"{ret}({string.Join(", ", norm)})";
        if (ps == null || ret == null) { u.Drop(kind, m.Name, sigText, sig.Missing ?? "unrenderable"); return; }
        var implName = isExplicit ? "~" + Meta.Ident(m.Overrides[0].Name) : m.Name;
        if (impl.HasMethod(u.Key, implName, norm))
        {
            impl.Displaces(u.Key, implName, norm, m);
            u.Add(kind, m.Name, sigText, "", "impl");
            return;
        }

        string name = burst ? BurstName(m.Name) : Meta.Ident(m.Name);
        if (isExplicit)
        {
            if (sig.ExplicitName(m, Meta.Ident(m.Overrides[0].Name)) is not { } en) { u.Drop(kind, m.Name, sigText, sig.Missing!); return; }
            name = en;
        }
        bool isOverride = m.IsVirtual && !m.IsNewSlot;
        // A throwing override would hide its base's hand-written impl from virtual calls; a final impl
        // (ImplIndex.IsFinal) replaces every override, vanilla bodies included.
        if (isOverride && !isExplicit && BaseHasImpl(u.Def, m.Name, norm, Vanilla(u, m) != null)) { u.Drop(kind, m.Name, sigText, "base impl"); return; }
        var lost = new List<string>();
        var gps = Signatures.GenericParams(m.GenericParameters, false);
        var cons = isExplicit || isOverride ? "" : sig.Constraints(m.GenericParameters, lost);
        if (lost.Count > 0) { u.Drop(kind, m.Name, sigText, "constraint " + lost[0]); return; }
        bool body = true;
        var mods = isExplicit ? "" : sig.Modifiers(m, u, out body);
        var head = kind switch
        {
            "conversion" => $"{mods} {(m.Name == "op_Implicit" ? "implicit" : "explicit")} operator {ret}({ps})",
            "operator" => $"{mods} {ret} operator {Meta.Operators[m.Name]}({ps})",
            _ => $"{mods} {ret} {name}{gps}({ps}){cons}",
        };
        AddBodied(u, kind, m, sigText, head.TrimStart(), Body($"{u.Label}.{m.Name}", body), body ? Unburst(m, Vanilla(u, m)) : null);
    }

    const string BurstSuffix = "$BurstManaged";
    // In-process ILSpy prints the stub's `$` unescaped (`Distance_0000009A$BurstDirectCall`), ilspycmd as `_0024`.
    static readonly Regex DirectCall = new(@"[\w.:]+(\$|_0024)BurstDirectCall\.Invoke\(");

    /// ilspycmd's spelling of `X$BurstManaged`.
    static string BurstName(string n) => n.Replace("$", "_0024");

    /// A [BurstCompile] entry point calls its managed twin directly: the direct-call stub needs Unity.Burst.
    static string? Unburst(MethodDefinition m, string? body) =>
        body != null && m.DeclaringType.Methods.Any(x => x.Name == m.Name + BurstSuffix)
            ? DirectCall.Replace(body, BurstName(m.Name + BurstSuffix) + "(") : body;

    bool BaseHasImpl(TypeDefinition d, string name, List<string> norm, bool finalOnly)
    {
        for (var b = d.BaseType == null ? null : sel.Resolve(d.BaseType); b != null; b = b.BaseType == null ? null : sel.Resolve(b.BaseType))
            if (finalOnly ? impl.IsFinal(b.FullName, name, norm) : impl.HasMethod(b.FullName, name, norm)) return true;
        return false;
    }

    void Ctor(TypeUnit u, MethodDefinition m)
    {
        if (u.Kind is not ("class" or "struct") || u.Kind == "struct" && m.Parameters.Count == 0) return;
        var norm = new List<string>();
        var ps = sig.Params(m.Parameters, false, norm);
        var sigText = $"({string.Join(", ", norm)})";
        if (ps == null) { u.Drop("ctor", ".ctor", sigText, sig.Missing ?? "unrenderable"); return; }
        if (impl.HasMethod(u.Key, ".ctor", norm)) { u.Add("ctor", ".ctor", sigText, "", "impl"); return; }
        var init = u.Kind == "class" ? "\u0002" : "";
        var thrown = $"public {u.Name}({ps}){init}{Body(u.Label + "..ctor", true)}";
        // A component's trivial default ctor (only field initializers) runs, so plugin subclasses construct
        // (BuildingWorkbench's AddComponent<T : TriggerBase>); the base chain is the hidden Chain ctor.
        if (u.Kind == "class" && u.Included && m.Parameters.Count == 0 && sel.IsUnityObject(u.Def) && bodies.Body(m) == null)
        { u.Add("ctor", ".ctor", sigText, $"public {u.Name}(){init} {{ }}", "body"); return; }
        if (!sel.RunsVanilla(u.Def) && !(TypeSelection.IsEngineManaged(u.Def) && purity.IsPure(m))) { u.Add("ctor", ".ctor", sigText, thrown); return; }
        // ILSpy drops trivial default ctors: an empty body with the implicit base() is what vanilla runs.
        var vanilla = $"public {u.Name}({ps}){bodies.CtorInit(m)} {bodies.Body(m) ?? "{ }"}";
        u.Add("ctor", ".ctor", sigText, vanilla, "body").Fallback = thrown;
    }

    /// Statements left in vanilla's static ctor after its field initializers; failures leave statics default.
    void StaticCtor(TypeUnit u, MethodDefinition m)
    {
        if (u.Kind is not ("class" or "struct") || Vanilla(u, m) is not { } body) return;
        u.Add("cctor", ".cctor", "()", $"static {u.Name}() {{ using (__rsf.Quiet()) try {body} catch (global::System.Exception) {{ }} }}", "body").Fallback = "";
    }

    void ChainCtor(TypeUnit u)
    {
        if (u.Def.IsAbstract && u.Def.IsSealed) return;
        if (impl.HasMethod(u.Key, ".ctor", ["Chain"])) { u.Add("ctor", ".ctor", $"({Chain})", "", "impl"); return; }
        u.Add("chain", ".ctor", $"({Chain})", $"public {u.Name}({Chain} _)\u0001 {{ }}");
    }
}
