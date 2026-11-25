using ICSharpCode.Decompiler.IL;
using ICSharpCode.Decompiler.TypeSystem;

namespace Rsre.Emit;

/// <summary>An lvalue: <see cref="Prelude"/> binds its receiver once, then <see cref="Get"/> / <see cref="Set"/> read and write it.</summary>
internal sealed record Place(string Prelude, string Get, Func<string, string> Set, Rt Ty)
{
    public string Wrap(string body) => Prelude.Length == 0 ? body : $"{{ {Prelude} {body} }}";
}

/// <summary>Places, calls and the dispatch/accessor members they record (DESIGN.md § Bindings).</summary>
internal sealed partial class Translator
{
    private int _temps;

    private string Temp() => "t" + _temps++;

    /// <summary>
    /// <c>cx.name(args)</c>; arguments that touch <c>cx</c> (or assign) are bound to temps first, in C#
    /// order, since a nested <c>&amp;mut cx</c> can't live inside the call's own borrow.
    /// </summary>
    private string CxCall(string name, IReadOnlyList<string> args)
    {
        if (!args.Any(a => a.Contains("cx.") || a.Contains(" = "))) return $"cx.{name}({string.Join(", ", args)})";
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
        return $"{{ {string.Join(" ", lets)} cx.{name}({string.Join(", ", names)}) }}";
    }

    private static bool IsSimple(string code) => code.All(c => char.IsLetterOrDigit(c) || c is '_' or '.' or ':') && !code.Contains("cx.");

    /// <summary>Binds <paramref name="code"/> to a temp unless it is already a plain name.</summary>
    private (string Prelude, string Name) Bind(string code)
    {
        if (IsSimple(code)) return ("", code);
        var t = Temp();
        return ($"let {t} = {code};", t);
    }

    private static string Trait(IType t) => "T_" + Names.Type(t);

    private static bool IsValueType(IType t) => t.IsReferenceType == false && t.Kind != TypeKind.TypeParameter;

    private Place Place(ILInstruction addr)
    {
        switch (addr)
        {
            case LdLoca lo:
            {
                var (name, ty) = Var(lo.Variable);
                if (ty is Rt.Unsupported) throw new Unsupported("local of type " + lo.Variable.Type.FullName);
                return new Place("", name, v => $"{name} = {v}", ty);
            }
            case LdLoc ld when ld.Variable.Type is ByReferenceType:
            {
                var (name, ty) = Var(ld.Variable);
                return new Place("", $"*{name}", v => $"*{name} = {v}", ty);
            }
            case LdsFlda sf:
            {
                var ty = FieldTy(sf.Field);
                var get = Use(sf.Field, "", RustTy.TraitName(ty), "static field");
                var set = Use(sf.Field, "v: " + RustTy.TraitName(ty), "()", "static field set", "set_");
                return new Place("", $"cx.{get}()", v => CxCall(set, [v]), ty);
            }
            case LdFlda f:
                return FieldPlace(f);
            case LdElema el:
            {
                if (el.Indices.Count != 1) throw new Unsupported("multi-dimensional array");
                var arrTy = TypeOf(el.Array) as ArrayType ?? throw new Unsupported("array of unknown type");
                var ety = RustTy.Of(arrTy.ElementType);
                if (ety is Rt.Unsupported) throw new Unsupported("array of " + arrTy.ElementType.FullName);
                var trait = Trait(arrTy);
                var t = RustTy.TraitName(ety);
                var get = _traits.Use(new TraitItem(trait, Names.Type(arrTy) + "__get", "a: Self::R, i: i32", t, arrTy.ReflectionName + "[i]", "element"));
                var set = _traits.Use(new TraitItem(trait, Names.Type(arrTy) + "__set", $"a: Self::R, i: i32, v: {t}", "()", arrTy.ReflectionName + "[i] =", "element set"));
                var (pa, a) = Bind(Coerce.To(Expr(el.Array), Rt.Ref));
                var (pi, i) = Bind(Coerce.To(Coerce.Stack(Expr(el.Indices[0])), Rt.I32));
                return new Place(pa + pi, $"cx.{get}({a}, {i})", v => CxCall(set, [a, i, v]), ety);
            }
            case AddressOf ao:
            {
                var v = Expr(ao.Value);
                var t = Temp();
                return new Place($"let mut {t} = {v.Code};", t, x => $"{t} = {x}", v.Ty);
            }
        }
        throw new Unsupported("address " + addr.OpCode);
    }

    private Place FieldPlace(LdFlda f)
    {
        var owner = f.Field.DeclaringType;
        var ty = FieldTy(f.Field);
        if (RustTy.Of(owner) is Rt.Vec3 or Rt.Quat)
        {
            var inner = Place(f.Target);
            var c = Names.Ident(f.Field.Name);
            return new Place(inner.Prelude, $"{inner.Get}.{c}", v => $"{{ let mut s = {inner.Get}; s.{c} = {v}; {inner.Set("s")} }}", ty);
        }
        var (pre, o) = Bind(IsValueType(owner) ? StructHandle(f.Target) : Coerce.To(Expr(f.Target), Rt.Ref));
        var get = Use(f.Field, "this: Self::R", RustTy.TraitName(ty), "field");
        var set = Use(f.Field, "this: Self::R, v: " + RustTy.TraitName(ty), "()", "field set", "set_");
        return new Place(pre, $"cx.{get}({o})", v => CxCall(set, [o, v]), ty);
    }

    /// <summary>The binding handle of a struct at <paramref name="addr"/> (a game/BCL struct; DESIGN.md § Values).</summary>
    private string StructHandle(ILInstruction addr)
    {
        switch (addr)
        {
            case LdLoca or AddressOf or LdLoc { Variable.Type: ByReferenceType }:
                return Value(addr);
            case LdFlda f when !IsValueType(f.Field.DeclaringType):
            {
                var name = Use(f.Field, "this: Self::R", "Self::R", "field address", suffix: "__ref");
                return CxCall(name, [Coerce.To(Expr(f.Target), Rt.Ref)]);
            }
            case LdsFlda sf:
                return $"cx.{Use(sf.Field, "", "Self::R", "static field address", suffix: "__ref")}()";
        }
        throw new Unsupported("struct address " + addr.OpCode);
    }

    /// <summary>The C# type of a reference-valued instruction, where the ILAst records it.</summary>
    private static IType? TypeOf(ILInstruction inst) => inst switch
    {
        LdLoc ld => ld.Variable.Type,
        LdObj lo when lo.Target is LdFlda f => f.Field.Type,
        LdObj lo when lo.Target is LdsFlda sf => sf.Field.Type,
        LdObj lo => lo.Type,
        CallInstruction c => c is NewObj ? c.Method.DeclaringType : c.Method.ReturnType,
        NewArr na => new ArrayType(na.Type.GetDefinition()!.Compilation, na.Type, na.Indices.Count),
        CastClass cc => cc.Type,
        IsInst ii => ii.Type,
        StLoc st => st.Variable.Type,
        _ => null,
    };

    private string Value(ILInstruction addr)
    {
        var p = Place(addr);
        return p.Wrap(p.Get);
    }

    private static Rt FieldTy(IField f)
    {
        var ty = RustTy.Of(f.Type);
        if (ty is Rt.Unsupported) throw new Unsupported("field of type " + f.Type.FullName);
        return ty;
    }

    private string Use(IField f, string ps, string ret, string kind, string prefix = "", string suffix = "") =>
        _traits.Use(new TraitItem(Trait(f.DeclaringType), prefix + Names.Field(f) + suffix, ps, ret, f.DeclaringType.ReflectionName + "." + f.Name, kind));

    private RExpr Call(CallInstruction call)
    {
        var m = call.Method;
        if (call.ConstrainedTo is not null) throw new Unsupported("constrained call");
        if (call is NewObj && m.DeclaringType.Kind == TypeKind.Delegate) return Delegate(call);
        if (UnityMap.IsMathType(m.DeclaringType)) return UnityCall(call);
        if (!m.IsStatic && RustTy.IsInt(RustTy.Of(m.DeclaringType)) || !m.IsStatic && RustTy.Of(m.DeclaringType) is Rt.Bool or Rt.F32 or Rt.F64)
            throw new Unsupported($"method on a primitive ({m.DeclaringType.Name}.{m.Name})");
        var ret = call is NewObj ? Rt.Ref : RustTy.Of(m.ReturnType);
        if (ret is Rt.Unsupported) throw new Unsupported("return type " + m.ReturnType.FullName);
        var ps = new List<string>();
        var args = new List<string>();
        var i = 0;
        if (!m.IsStatic && call is not NewObj)
        {
            ps.Add("this: Self::R");
            args.Add(IsValueType(m.DeclaringType) ? StructHandle(call.Arguments[0]) : Coerce.To(Expr(call.Arguments[0]), Rt.Ref));
            i = 1;
        }
        foreach (var p in m.Parameters)
        {
            var arg = call.Arguments[i++];
            var pn = Names.Ident(p.Name).Replace("r#", "") + "_";
            if (p.Type is ByReferenceType br)
            {
                var et = RustTy.Of(br.ElementType);
                if (et is Rt.Unsupported) throw new Unsupported("by-ref argument of type " + br.ElementType.FullName);
                ps.Add($"{pn}: &mut {RustTy.TraitName(et)}");
                args.Add(RefArg(arg));
                continue;
            }
            var pt = RustTy.Of(p.Type);
            if (pt is Rt.Unsupported) throw new Unsupported("argument of type " + p.Type.FullName);
            ps.Add($"{pn}: {RustTy.TraitName(pt)}");
            args.Add(Coerce.To(Expr(arg), pt));
        }
        var name = Dispatch(m, call is Call, ps, ret == Rt.Unit ? "()" : RustTy.TraitName(ret), call is NewObj);
        return new RExpr(CxCall(name, args), ret);
    }

    /// <summary><c>obj.P op= v</c>: the getter call names the property; its setter writes back.</summary>
    private Place PropertyPlace(ILInstruction target)
    {
        if (target is not CallInstruction { Method: { AccessorOwner: IProperty { Setter: { } setter } } getter } get || get.Arguments.Count > 1)
            throw new Unsupported("compound assignment to an indexer or read-only property");
        var ty = RustTy.Of(getter.ReturnType);
        if (ty is Rt.Unsupported) throw new Unsupported("property of type " + getter.ReturnType.FullName);
        var pre = "";
        var recv = new List<string>();
        if (!getter.IsStatic)
        {
            (pre, var o) = Bind(Coerce.To(Expr(get.Arguments[0]), Rt.Ref));
            recv.Add(o);
        }
        var gname = Dispatch(getter, get is Call, recv.Count > 0 ? ["this: Self::R"] : [], RustTy.TraitName(ty));
        var sname = Dispatch(setter, get is Call, recv.Count > 0 ? ["this: Self::R", "value_: " + RustTy.TraitName(ty)] : ["value_: " + RustTy.TraitName(ty)], "()");
        return new Place(pre, CxCall(gname, recv), v => CxCall(sname, [.. recv, v]), ty);
    }

    /// <summary>Records <paramref name="m"/>'s dispatch member and returns its name (<c>__nv</c> = a non-virtual call of a virtual).</summary>
    private string Dispatch(IMethod m, bool callOpcode, IEnumerable<string> ps, string ret, bool ctor = false)
    {
        var virt = (m.IsVirtual || m.IsOverride || m.IsAbstract) && !m.IsSealed;
        var nonVirtual = virt && callOpcode && !m.IsStatic;
        var kind = ctor ? "new" : nonVirtual ? "base call (non-virtual)" : virt ? "virtual call" : "call";
        var name = Names.Method(m) + (nonVirtual ? "__nv" : "");
        var vanilla = $"{m.DeclaringType.ReflectionName}.{m.Name}({string.Join(", ", m.Parameters.Select(p => p.Type.Name))})";
        return _traits.Use(new TraitItem(Trait(m.DeclaringType), name, string.Join(", ", ps), ret, vanilla, kind));
    }

    private string RefArg(ILInstruction arg) => arg switch
    {
        LdLoca lo => "&mut " + Var(lo.Variable).Name,
        LdLoc { Variable.Type: ByReferenceType } ld => "&mut *" + Var(ld.Variable).Name,
        _ => throw new Unsupported("by-ref argument " + arg.OpCode),
    };

    /// <summary>A delegate over a method: a binding handle naming the target (InvokeHandler keys by method name).</summary>
    private RExpr Delegate(CallInstruction call)
    {
        if (call.Arguments.Count != 2 || call.Arguments[1] is not (LdFtn or LdVirtFtn)) throw new Unsupported("delegate or lambda");
        var target = call.Arguments[1] is LdFtn f ? f.Method : ((LdVirtFtn)call.Arguments[1]).Method;
        if (target.Name.StartsWith('<')) throw new Unsupported("delegate or lambda");
        var recv = Coerce.To(Expr(call.Arguments[0]), Rt.Ref);
        return new RExpr(CxCall("delegate", [recv, Names.Str(target.DeclaringType.ReflectionName + "." + target.Name)]), Rt.Ref);
    }

    private RExpr UnityCall(CallInstruction call)
    {
        var m = call.Method;
        var desc = $"{m.DeclaringType.Name}.{m.Name}({string.Join(",", m.Parameters.Select(p => p.Type.Name))})";
        if (call is NewObj && m.DeclaringType.FullName == "UnityEngine.Vector3" && m.Parameters.Count == 3)
            return new RExpr($"rsf_physics::v3({string.Join(", ", call.Arguments.Select(a => Coerce.To(Expr(a), Rt.F32)))})", Rt.Vec3);
        if (Builtins.Find(m) is { } b) return b(call.Arguments.Select(Expr).ToList());
        var f = _unity.Find(m) ?? throw new Unsupported("unported Unity built-in " + desc);
        var expected = m.Parameters.Count + (m.IsStatic ? 0 : 1);
        if (call is NewObj || f.Arity != expected) throw new Unsupported($"rsf-unity signature differs: {f.Path} for {desc}");
        var args = new List<string>();
        var i = 0;
        if (!m.IsStatic)
        {
            var self = call.Arguments[0];
            args.Add(f.ByRef[0] ? RefArg(self) : Value(self));
            i = 1;
        }
        foreach (var p in m.Parameters)
        {
            var arg = call.Arguments[i];
            if (p.Type is ByReferenceType || f.ByRef[i]) args.Add(RefArg(arg));
            else
            {
                var pt = RustTy.Of(p.Type);
                if (pt is Rt.Unsupported) throw new Unsupported("Unity argument of type " + p.Type.FullName);
                args.Add(Coerce.To(Expr(arg), pt));
            }
            i++;
        }
        var ret = RustTy.Of(m.ReturnType);
        if (ret is Rt.Unsupported) throw new Unsupported("Unity return type " + m.ReturnType.FullName);
        return new RExpr($"{f.Path}({string.Join(", ", args)})", ret);
    }
}
