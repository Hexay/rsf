using Mono.Cecil;

namespace StandinGen;

/// Methods, operators and constructors (including the hidden Chain constructor).
sealed class MemberEmit(Signatures sig, ImplIndex impl)
{
    const string Chain = "global::Rsf.Standin.Chain";

    public void Methods(TypeUnit u)
    {
        foreach (var m in u.Def.Methods)
        {
            if (m.IsGetter || m.IsSetter || m.IsAddOn || m.IsRemoveOn || m.IsFire || m.Name.StartsWith('<')) continue;
            if (m.IsConstructor) { if (!m.IsStatic) Ctor(u, m); continue; }
            Method(u, m);
        }
        if (u.Kind == "class") ChainCtor(u);
    }

    static string Body(string label, bool body) => body ? $" {{ throw __rsf.Of(\"{label}\"); }}" : ";";

    void Method(TypeUnit u, MethodDefinition m)
    {
        bool isOp = m.IsSpecialName && m.IsStatic && m.Name.StartsWith("op_");
        bool isConv = isOp && m.Name is "op_Implicit" or "op_Explicit";
        string kind = isConv ? "conversion" : isOp && Meta.Operators.ContainsKey(m.Name) ? "operator" : "method";
        bool isExplicit = Meta.IsExplicit(m);
        if (m.Name == "Finalize" && m.Parameters.Count == 0 && m.IsVirtual) { u.Drop(kind, m.Name, "", "finalizer: not mirrored"); return; }
        if (m.CallingConvention == MethodCallingConvention.VarArg) { u.Drop(kind, m.Name, "", "varargs: __arglist"); return; }
        if (!isExplicit && !Meta.IsIdent(m.Name)) { u.Drop(kind, m.Name, "", "bad name: " + m.Name); return; }

        var norm = new List<string>();
        // Everything is public in the stand-in: a non-public extension would clash with public ones
        // (Facepunch.Pool.Contains vs UnityEngine.StringEx.Contains), so it stays a plain static.
        bool ext = m.IsPublic && Meta.HasAttr(m, "ExtensionAttribute") && u.Parent == null && u.Def.IsAbstract && u.Def.IsSealed && !u.Def.HasGenericParameters;
        var ps = sig.Params(m.Parameters, ext, norm);
        var ret = ps == null ? null : sig.Return(m.ReturnType);
        var sigText = $"{ret}({string.Join(", ", norm)})";
        if (ps == null || ret == null) { u.Drop(kind, m.Name, sigText, sig.Missing ?? "unrenderable"); return; }
        var implName = isExplicit ? "~" + Meta.Ident(m.Overrides[0].Name) : m.Name;
        if (impl.HasMethod(u.Key, implName, norm)) { u.Add(kind, m.Name, sigText, "", "impl"); return; }

        string name = Meta.Ident(m.Name);
        if (isExplicit)
        {
            if (sig.ExplicitName(m, Meta.Ident(m.Overrides[0].Name)) is not { } en) { u.Drop(kind, m.Name, sigText, sig.Missing!); return; }
            name = en;
        }
        bool isOverride = m.IsVirtual && !m.IsNewSlot;
        var lost = new List<string>();
        var gps = Signatures.GenericParams(m.GenericParameters, false);
        var cons = isExplicit || isOverride ? "" : sig.Constraints(m.GenericParameters, lost);
        if (lost.Count > 0) { u.Drop(kind, m.Name, sigText, "constraint " + lost[0]); return; }
        bool body = true;
        var mods = isExplicit ? "" : sig.Modifiers(m, u, out body);
        var b = Body($"{u.Label}.{m.Name}", body);
        var text = kind switch
        {
            "conversion" => $"{mods} {(m.Name == "op_Implicit" ? "implicit" : "explicit")} operator {ret}({ps}){b}",
            "operator" => $"{mods} {ret} operator {Meta.Operators[m.Name]}({ps}){b}",
            _ => $"{mods} {ret} {name}{gps}({ps}){cons}{b}",
        };
        u.Add(kind, m.Name, sigText, text.TrimStart());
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
        u.Add("ctor", ".ctor", sigText, $"public {u.Name}({ps}){init}{Body(u.Label + "..ctor", true)}");
    }

    void ChainCtor(TypeUnit u)
    {
        if (u.Def.IsAbstract && u.Def.IsSealed) return;
        if (impl.HasMethod(u.Key, ".ctor", ["Chain"])) { u.Add("ctor", ".ctor", $"({Chain})", "", "impl"); return; }
        u.Add("chain", ".ctor", $"({Chain})", $"public {u.Name}({Chain} _)\u0001 {{ }}");
    }
}
