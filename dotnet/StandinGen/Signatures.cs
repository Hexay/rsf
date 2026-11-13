using Mono.Cecil;

namespace StandinGen;

/// Parameter lists, return types, generic parameters/constraints and member modifiers.
sealed class Signatures(TypeNames tn, TypeSelection sel)
{
    public string? Missing => tn.Missing;

    public string? Return(TypeReference rt)
    {
        var t = Meta.Peel(rt, out var ro);
        if (t is not ByReferenceType br) return tn.Render(t);
        return tn.Render(br.ElementType) is { } e ? (ro ? "ref readonly " : "ref ") + e : null;
    }

    /// Parameter list text; norm receives each parameter's ImplIndex-normalized type.
    public string? Params(IList<ParameterDefinition> ps, bool extension, List<string> norm)
    {
        var texts = new string[ps.Count];
        var defaults = new string?[ps.Count];
        var isParams = new bool[ps.Count];
        var names = new HashSet<string>();
        for (int i = 0; i < ps.Count; i++)
        {
            var p = ps[i];
            var t = Meta.Peel(p.ParameterType, out var inMod);
            string mod = "";
            if (t is ByReferenceType br)
            {
                mod = inMod || Meta.HasAttr(p, "IsReadOnlyAttribute") ? "in " : p.IsOut && !p.IsIn ? "out " : "ref ";
                t = br.ElementType;
            }
            if (tn.Render(t) is not { } ty) return null;
            norm.Add(ImplIndex.NormParam(mod, ty));
            isParams[i] = i == ps.Count - 1 && t is ArrayType && Meta.HasAttr(p, "ParamArrayAttribute");
            var pre = isParams[i] ? "params " : i == 0 && extension ? "this " : "";
            var name = p.Name;
            if (!Meta.IsIdent(name) || !names.Add(name)) { name = "p" + i; names.Add(name); }
            texts[i] = pre + mod + ty + " " + Meta.Ident(name);
            if (mod == "" && !isParams[i] && p.HasConstant) defaults[i] = Literals.Of(p.Constant, t, tn, sel);
        }
        for (int i = ps.Count - 1; i >= 0; i--)
        {
            if (isParams[i]) continue;
            if (defaults[i] == null) break;
            texts[i] += " = " + defaults[i];
        }
        return string.Join(", ", texts);
    }

    public static string GenericParams(IEnumerable<GenericParameter> gps, bool variance)
    {
        var list = gps.Select(gp =>
            (variance && gp.IsCovariant ? "out " : variance && gp.IsContravariant ? "in " : "") + Meta.Ident(gp.Name)).ToList();
        return list.Count == 0 ? "" : "<" + string.Join(", ", list) + ">";
    }

    /// `where` clauses (leading space), or "" when there are none; constraints that fail to render go to lost.
    public string Constraints(IEnumerable<GenericParameter> gps, List<string> lost)
    {
        var clauses = new List<string>();
        foreach (var gp in gps)
        {
            bool isStruct = gp.HasNotNullableValueTypeConstraint;
            string? classType = null;
            var others = new List<string>();
            foreach (var c in gp.Constraints)
            {
                var ct = Meta.Peel(c.ConstraintType, out _);
                if (ct.FullName is "System.Object" || ct.FullName == "System.ValueType" && isStruct) continue;
                if (tn.Render(ct) is not { } r) { lost.Add($"{gp.Name}: {tn.Missing}"); continue; }
                if (ct is not GenericParameter && sel.Resolve(ct) is { IsInterface: false }) classType = r;
                else others.Add(r);
            }
            var parts = new List<string>();
            if (isStruct) parts.Add(Meta.HasAttr(gp, "IsUnmanagedAttribute") ? "unmanaged" : "struct");
            else if (classType != null) parts.Add(classType);
            else if (gp.HasReferenceTypeConstraint) parts.Add("class");
            parts.AddRange(others);
            if (gp.HasDefaultConstructorConstraint && !isStruct) parts.Add("new()");
            if (parts.Count > 0) clauses.Add($"where {Meta.Ident(gp.Name)} : {string.Join(", ", parts)}");
        }
        return clauses.Count == 0 ? "" : " " + string.Join(" ", clauses);
    }

    /// Everything is public (Oxide publicizes the game) except protected virtuals of `Unity*` types and overrides
    /// of external or `Unity*` protected members, which must keep their access.
    string Access(MethodDefinition m) =>
        m.IsVirtual && TypeSelection.KeepsProtected(m)
        || !m.IsPublic && m.IsVirtual && !m.IsNewSlot && sel.OverridesExternal(m) ? "protected" : "public";

    public string Modifiers(MethodDefinition m, TypeUnit u, out bool body)
    {
        body = true;
        if (u.Kind == "interface")
        {
            if (m.IsStatic) { body = !m.IsAbstract; return m.IsAbstract ? "public static abstract" : "public static"; }
            body = !m.IsAbstract;
            return "public";
        }
        var s = Access(m);
        if (m.IsStatic) return s + " static";
        if (m.IsAbstract) { body = false; return s + (m.IsNewSlot ? " abstract" : " abstract override"); }
        if (!m.IsVirtual) return s;
        if (m.IsNewSlot) return m.IsFinal ? s : s + " virtual";
        return s + (m.IsFinal ? " sealed override" : " override");
    }

    /// Name of an explicit interface implementation: `global::I<T>.Member`.
    public string? ExplicitName(MethodDefinition accessor, string member)
    {
        var it = tn.Render(accessor.Overrides[0].DeclaringType);
        return it == null ? null : it + "." + member;
    }
}
