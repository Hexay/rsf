using ICSharpCode.Decompiler.IL;
using ICSharpCode.Decompiler.TypeSystem;

namespace Rsre.Emit;

/// <summary>Calls and the dispatch members they record (DESIGN.md § Values and bindings); Unity math in Unity.cs.</summary>
internal sealed partial class Translator
{
    /// <summary>
    /// <c>cx.name(args)</c>; arguments that touch <c>cx</c> (or assign) are bound to temps first, in C#
    /// order, since a nested <c>&amp;mut cx</c> can't live inside the call's own borrow.
    /// </summary>
    private string CxCall(string name, IReadOnlyList<string> args) => Hoisted(args, xs => $"cx.{name}({string.Join(", ", xs)})");

    /// <summary><c>emit_f(cx, args)</c>: a direct call of another emitted body, arguments hoisted as <see cref="CxCall"/>'s.</summary>
    private string FnCall(string fn, IReadOnlyList<string> args) => Hoisted(args, xs => $"{fn}({string.Join(", ", xs.Prepend("cx"))})");

    private string Hoisted(IReadOnlyList<string> args, Func<IEnumerable<string>, string> call)
    {
        if (!args.Any(a => a.Contains("cx.") || a.Contains("(cx") || a.Contains(" = "))) return call(args);
        var lets = new List<string>();
        var names = new List<string>();
        var writes = args.Any(a => a.Contains(" = ") || a.Contains("&mut"));
        foreach (var a in args)
        {
            if (IsSimple(a) && !writes) { names.Add(a); continue; }
            var t = Temp();
            lets.Add($"let {t} = {a};");
            names.Add(t);
        }
        return $"{{ {string.Join(" ", lets)} {call(names)} }}";
    }

    private static bool IsSimple(string code) => code.All(c => char.IsLetterOrDigit(c) || c is '_' or '.' or ':') && !code.Contains("cx.");

    private RExpr Call(CallInstruction call)
    {
        var m = call.Method;
        if (call.ConstrainedTo is { } ct) return Constrained(call, ct);
        if (call is NewObj && m.DeclaringType.Kind == TypeKind.Delegate) return Delegate(call);
        if (IsNullable(m.DeclaringType)) return NullableCall(call);
        if (m.IsConstructor && call is not NewObj && IsValueType(m.DeclaringType)) return InPlaceCtor(call);
        if (UnityMap.IsMathType(m.DeclaringType)) return UnityCall(call);
        if (call is NewObj && IsValueType(m.DeclaringType)) return NewValue(call, 0);
        RExpr? recv = null;
        if (!m.IsStatic && call is not NewObj)
            recv = IsValueType(m.DeclaringType) ? Load(call.Arguments[0]) : new RExpr(Coerce.To(Expr(call.Arguments[0]), Rt.Ref), Rt.Ref);
        return Invoke(m, call is Call, call is NewObj, recv, call.Arguments.Skip(m.IsStatic || call is NewObj ? 0 : 1).ToList());
    }

    /// <summary>
    /// A dispatch call of <paramref name="m"/> with its receiver already evaluated. A by-ref argument
    /// that isn't a local is copied in and out around the call when <see cref="Unaliased"/> allows it.
    /// </summary>
    private RExpr Invoke(IMethod m, bool callOpcode, bool ctor, RExpr? recv, IReadOnlyList<ILInstruction> argInsts)
    {
        var ret = ctor ? Rt.Ref : RustTy.Of(m.ReturnType is ByReferenceType br ? br.ElementType : m.ReturnType);
        if (ret is Rt.Unsupported) throw new Unsupported("return type " + m.ReturnType.FullName);
        var ps = new List<string>();
        var args = new List<string>();
        if (recv is { } r)
        {
            var rt = IsValueType(m.DeclaringType) ? RustTy.Of(m.DeclaringType) : Rt.Ref;
            if (!RustTy.IsValue(rt) && rt != Rt.Ref) throw new Unsupported("receiver of type " + m.DeclaringType.FullName);
            ps.Add("this: " + RustTy.TraitName(rt));
            args.Add(Coerce.To(r, rt));
        }
        var copies = new List<Copy>();
        foreach (var (p, arg) in m.Parameters.Zip(argInsts))
        {
            var pn = Names.Ident(p.Name).Replace("r#", "") + "_";
            if (p.Type is ByReferenceType pbr)
            {
                var et = RustTy.Of(pbr.ElementType);
                if (et is Rt.Unsupported) throw new Unsupported("by-ref argument of type " + pbr.ElementType.FullName);
                ps.Add($"{pn}: &mut {RustTy.TraitName(et)}");
                var (code, copy) = RefArg(arg, Unaliased(m, arg, !callOpcode), args.Count);
                args.Add(code);
                if (copy is not null) copies.Add(copy);
                continue;
            }
            var pt = RustTy.Of(p.Type);
            if (pt is Rt.Unsupported) throw new Unsupported("argument of type " + p.Type.FullName);
            ps.Add($"{pn}: {RustTy.TraitName(pt)}");
            args.Add(Coerce.To(Expr(arg), pt));
        }
        var name = Dispatch(m, callOpcode, ps, ret == Rt.Unit ? "()" : RustTy.TraitName(ret), ctor);
        return copies.Count == 0 ? new RExpr(CxCall(name, args), ret) : WithCopies(xs => $"cx.{name}({string.Join(", ", xs)})", args, copies, ret);
    }

    /// <summary>
    /// Whether a by-ref argument's place may be copied in and out around a call of <paramref name="m"/>: the
    /// callee lies outside the main assembly, so it can't name the place's fields (callbacks into the main
    /// assembly from there are trusted, as before FieldAlias), or FieldAlias.cs proves it can't reach them.
    /// </summary>
    private bool Unaliased(IMethod m, ILInstruction arg, bool virtualCall)
    {
        if (m.ParentModule?.AssemblyName != _comp.MainModule.AssemblyName) return true;
        if (_s.Alias is not { } alias) return false;
        var fields = new List<IField>();
        for (var a = arg; ; a = ((LdFlda)a).Target)
        {
            if (a is LdsFlda sf) { fields.Add(sf.Field); break; }
            if (a is not LdFlda f) break;
            fields.Add(f.Field);
        }
        return fields.Count > 0 && fields.All(f => alias.Untouched(m, f, virtualCall));
    }

    /// <summary>A by-ref argument copied in and out: <see cref="Prelude"/> binds the place's receiver at the argument's turn.</summary>
    private sealed record Copy(int Index, string Prelude, string Load, string Store);

    /// <summary>
    /// A call whose by-ref arguments were copied (DESIGN.md § Values): the arguments evaluate in order, each
    /// copy loads after all of them (when the callee would first read the place) and stores back after the call.
    /// </summary>
    private RExpr WithCopies(Func<IReadOnlyList<string>, string> call, IReadOnlyList<string> args, List<Copy> copies, Rt ret)
    {
        var writes = args.Any(a => a.Contains(" = "));
        var lets = new List<string>();
        var names = new List<string>();
        for (var i = 0; i < args.Count; i++)
        {
            if (copies.Find(c => c.Index == i) is { } c)
            {
                if (c.Prelude.Length > 0) lets.Add(c.Prelude);
                names.Add(args[i]);
            }
            else if ((IsSimple(args[i]) && !writes) || args[i].StartsWith("&mut ", StringComparison.Ordinal)) names.Add(args[i]);
            else
            {
                var t = Temp();
                lets.Add($"let {t} = {args[i]};");
                names.Add(t);
            }
        }
        lets.AddRange(copies.Select(c => c.Load));
        var r = Temp();
        return new RExpr($"{{ {string.Join(" ", lets)} let {r} = {call(names)}; {string.Concat(copies.Select(c => c.Store))} {r} }}", ret);
    }

    /// <summary>
    /// A by-ref argument: a local's <c>&amp;mut</c>, or a copy of any other place when <paramref name="copy"/>
    /// (or when it is a temporary's address, which nothing else can name).
    /// </summary>
    private (string Code, Copy? Copy) RefArg(ILInstruction arg, bool copy, int index)
    {
        switch (arg)
        {
            case LdLoca lo when !_s.Cells.Contains(lo.Variable):
                return ("&mut " + Var(lo.Variable).Name, null);
            case LdLoc { Variable.Type: ByReferenceType } ld when !_s.Cells.Contains(ld.Variable):
                if (Var(ld.Variable).Ty is Rt.Unsupported or Rt.Unit) throw new Unsupported("by-ref local of type " + ld.Variable.Type.FullName);
                return ("&mut *" + Var(ld.Variable).Name, null);
        }
        if (!copy && arg is not AddressOf) throw new Unsupported("by-ref argument " + arg.OpCode);
        var p = Place(arg);
        var t = Temp();
        return ($"&mut {t}", new Copy(index, p.Prelude, $"let mut {t} = {p.Get};", $"{p.Set(t)};"));
    }

    /// <summary>
    /// <c>constrained[T].callvirt M(addr, …)</c>. A reference or generic <c>T</c> calls through the
    /// reference; a value type's own override takes it by value; otherwise the value is boxed first,
    /// as the IL specifies (an enum's <c>ToString</c>, <c>GetHashCode</c> on a struct).
    /// </summary>
    private RExpr Constrained(CallInstruction call, IType ct)
    {
        var m = call.Method;
        var rest = call.Arguments.Skip(1).ToList();
        if (!IsValueType(ct)) return Invoke(m, false, false, new RExpr(Coerce.To(Load(call.Arguments[0]), Rt.Ref), Rt.Ref), rest);
        var own = ct.GetMethods(x => x.Name == m.Name && !x.IsStatic && x.Parameters.Count == m.Parameters.Count
            && x.Parameters.Zip(m.Parameters).All(z => z.First.Type.Equals(z.Second.Type)), GetMemberOptions.IgnoreInheritedMembers).FirstOrDefault();
        if (own is not null)
        {
            if (UnityMap.IsMathType(ct)) throw new Unsupported($"unported Unity built-in {ct.Name}.{m.Name}");
            return Invoke(own, true, false, Load(call.Arguments[0]), rest);
        }
        var v = Load(call.Arguments[0]);
        var rt = RustTy.Of(ct);
        if (!RustTy.IsValue(rt) && rt != Rt.Ref || RustTy.IsOpt(rt)) throw new Unsupported("constrained call on " + ct.FullName);
        var boxed = CxCall("box_", [Names.Str(ct.ReflectionName), Coerce.To(v, rt)]);
        return Invoke(m, false, false, new RExpr(boxed, Rt.Ref), rest);
    }

    /// <summary>Records <paramref name="m"/>'s dispatch member and returns its name (<c>__nv</c> = a non-virtual call of a virtual).</summary>
    private string Dispatch(IMethod m, bool callOpcode, IEnumerable<string> ps, string ret, bool ctor = false)
    {
        // a struct's override is final: `call` on it is the ordinary call, not a base call
        var virt = (m.IsVirtual || m.IsOverride || m.IsAbstract) && !m.IsSealed && !IsValueType(m.DeclaringType);
        var nonVirtual = virt && callOpcode && !m.IsStatic;
        var kind = ctor ? "new" : nonVirtual ? "base call (non-virtual)" : virt ? "virtual call" : "call";
        var name = Names.Method(m) + (nonVirtual ? "__nv" : "");
        var vanilla = $"{m.DeclaringType.ReflectionName}.{m.Name}({string.Join(", ", m.Parameters.Select(p => p.Type.Name))})";
        // a static target (not virtual dispatch, not an allocation) can default to its emitted body
        var callee = kind is "call" or "base call (non-virtual)" ? Names.Method(m) : null;
        return _traits.Use(new TraitItem(Trait(m.DeclaringType), name, string.Join(", ", ps), ret, vanilla, kind, callee, kind == "call" ? AutoField(m) : null,
            kind == "virtual call" ? Overrides(m) : null));
    }

    private static readonly Dictionary<IMember, IReadOnlyList<(string, string, string)>?> OverrideCache = new();

    /// <summary>Every class body of virtual <paramref name="m"/> in its module (the declaring type's, unless
    /// abstract, and each override of it), as (class short name, vanilla tag, mangle); null for an interface's.</summary>
    private IReadOnlyList<(string, string, string)>? Overrides(IMethod m)
    {
        if (OverrideCache.TryGetValue(m.MemberDefinition, out var hit)) return hit;
        IReadOnlyList<(string, string, string)>? found = null;
        if (m.DeclaringTypeDefinition is { Kind: not TypeKind.Interface } decl)
        {
            var same = (IMethod x) => x.Name == m.Name && !x.IsStatic && !x.IsAbstract && x.Parameters.Count == m.Parameters.Count
                && x.Parameters.Zip(m.Parameters).All(z => z.First.Type.Equals(z.Second.Type));
            found = _s.Comp.MainModule.TypeDefinitions
                .Where(t => t.Equals(decl) || t.IsDerivedFrom(decl))
                // Methods leaves out property accessors (get_IsNpc)
                .SelectMany(t => t.Methods.Concat(t.Properties.SelectMany(p => new[] { p.Getter, p.Setter }).OfType<IMethod>())
                    .Where(x => same(x) && (t.Equals(decl) || x.IsOverride)))
                .Select(x => (x.DeclaringTypeDefinition!.Name, x.DeclaringType.ReflectionName.Replace('+', '.') + "." + x.Name, Names.Method(x)))
                .OrderBy(o => o.Item2, StringComparer.Ordinal)
                .ToList();
        }
        return OverrideCache[m.MemberDefinition] = found;
    }

    /// <summary>The backing field (<c>T.&lt;P&gt;k__BackingField</c>) of a compiler-generated property accessor; else null.</summary>
    private static string? AutoField(IMethod m)
    {
        if (m.AccessorOwner is not IProperty p || m.AccessorKind is not (System.Reflection.MethodSemanticsAttributes.Getter or System.Reflection.MethodSemanticsAttributes.Setter)) return null;
        if (!m.GetAttributes().Any(a => a.AttributeType.FullName == "System.Runtime.CompilerServices.CompilerGeneratedAttribute")) return null;
        var backing = $"<{p.Name}>k__BackingField";
        return m.DeclaringTypeDefinition?.Fields.Any(f => f.Name == backing && f.IsStatic == m.IsStatic) == true
            ? m.DeclaringType.ReflectionName + "." + backing
            : null;
    }

    /// <summary>A delegate over a method: a binding handle naming the target (InvokeHandler keys by method name).</summary>
    private RExpr Delegate(CallInstruction call)
    {
        if (call.Arguments.Count != 2 || call.Arguments[1] is not (LdFtn or LdVirtFtn)) throw new Unsupported("delegate or lambda");
        var target = call.Arguments[1] is LdFtn f ? f.Method : ((LdVirtFtn)call.Arguments[1]).Method;
        if (target.Name.StartsWith('<')) throw new Unsupported("delegate or lambda");
        var recv = Coerce.To(Expr(call.Arguments[0]), Rt.Ref);
        return new RExpr(CxCall("delegate", [recv, Names.Str(target.DeclaringType.ReflectionName + "." + target.Name)]), Rt.Ref);
    }

    /// <summary>A user-defined operator (<c>v += w</c>, <c>q *= r</c>) on evaluated operands.</summary>
    private RExpr OperatorCall(IMethod m, IReadOnlyList<RExpr> args)
    {
        if (UnityMap.IsMathType(m.DeclaringType)) return UnityStatic(m, args);
        var ret = RustTy.Of(m.ReturnType);
        if (ret is Rt.Unsupported || !m.IsStatic) throw new Unsupported("operator " + m.FullName);
        var ps = new List<string>();
        var vs = new List<string>();
        foreach (var (p, a) in m.Parameters.Zip(args))
        {
            var pt = RustTy.Of(p.Type);
            if (pt is Rt.Unsupported || p.Type is ByReferenceType) throw new Unsupported("operator argument of type " + p.Type.FullName);
            ps.Add($"{Names.Ident(p.Name).Replace("r#", "")}_: {RustTy.TraitName(pt)}");
            vs.Add(Coerce.To(a, pt));
        }
        return new RExpr(CxCall(Dispatch(m, false, ps, ret == Rt.Unit ? "()" : RustTy.TraitName(ret)), vs), ret);
    }
}
