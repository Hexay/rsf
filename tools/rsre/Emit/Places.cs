using ICSharpCode.Decompiler.IL;
using ICSharpCode.Decompiler.TypeSystem;

namespace Rsre.Emit;

/// <summary>An lvalue: <see cref="Prelude"/> binds its receiver once, then <see cref="Get"/> / <see cref="Set"/> read and write it.</summary>
internal sealed record Place(string Prelude, string Get, Func<string, string> Set, Rt Ty)
{
    public string Wrap(string body) => Prelude.Length == 0 ? body : $"{{ {Prelude} {body} }}";
}

/// <summary>Addresses as places (DESIGN.md § Values): locals, fields, elements, statics.</summary>
internal sealed partial class Translator
{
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
                var ty = Read(lo.Variable).Ty;
                return new Place("", Read(lo.Variable).Code, v => Write(lo.Variable, v), ty);
            }
            case LdLoc ld when ld.Variable.Type is ByReferenceType:
            {
                if (_s.Cells.Contains(ld.Variable)) throw new Unsupported("captured by-ref local");
                var (name, ty) = Var(ld.Variable);
                if (ty is Rt.Unsupported or Rt.Unit) throw new Unsupported("by-ref local of type " + ld.Variable.Type.FullName);
                return new Place("", $"(*{name})", v => $"*{name} = {v}", ty);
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
                // the array's own type; an initializer's local is typed `object`, then the IL's element
                // type (which is `object` itself for `ldelem.ref`)
                var arrTy = TypeOf(el.Array) as ArrayType ?? new ArrayType(_comp, el.Type);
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
            case CallInstruction c when c.Method.ReturnType is ByReferenceType:
            {
                // a ref-returning call (Span indexer): read through it; a write would need the reference
                var v = Call(c);
                return new Place("", v.Code, _ => throw new Unsupported("store through a ref-returning call"), v.Ty);
            }
            case Unbox ub:
            {
                var v = UnboxValue(ub.Type, Expr(ub.Argument));
                return new Place("", v.Code, _ => throw new Unsupported("store into a box"), v.Ty);
            }
        }
        throw new Unsupported("address " + addr.OpCode);
    }

    /// <summary>The value at an address.</summary>
    private RExpr Load(ILInstruction addr)
    {
        var p = Place(addr);
        return new RExpr(p.Wrap(p.Get), p.Ty);
    }

    private string Value(ILInstruction addr) => Load(addr).Code;

    private Place FieldPlace(LdFlda f)
    {
        var owner = f.Field.DeclaringType;
        var ty = FieldTy(f.Field);
        var ownerRt = RustTy.Of(owner);
        if (RustTy.Unity(ownerRt) is { } u)
        {
            var inner = Place(f.Target);
            var path = u.Fields.TryGetValue(f.Field.Name, out var c) ? (c.StartsWith('[') ? c : "." + c) : throw new Unsupported($"field {owner.Name}.{f.Field.Name}");
            return new Place(inner.Prelude, $"{inner.Get}{path}", v => $"{{ let mut s = {inner.Get}; s{path} = {v}; {inner.Set("s")} }}", ty);
        }
        var get = Use(f.Field, "this: Self::R", RustTy.TraitName(ty), "field");
        if (IsValueType(owner))
        {
            // a struct handle is a value: its setter returns the updated struct, stored back where it came from
            var inner = Place(f.Target);
            var set = Use(f.Field, "this: Self::R, v: " + RustTy.TraitName(ty), "Self::R", "field set (struct: returns the new value)", "set_");
            return new Place(inner.Prelude, CxCall(get, [inner.Get]), v => $"{{ let s = {CxCall(set, [inner.Get, v])}; {inner.Set("s")} }}", ty);
        }
        var (pre, o) = Bind(Coerce.To(Expr(f.Target), Rt.Ref));
        var cset = Use(f.Field, "this: Self::R, v: " + RustTy.TraitName(ty), "()", "field set", "set_");
        return new Place(pre, $"cx.{get}({o})", v => CxCall(cset, [o, v]), ty);
    }

    /// <summary><c>obj.P op= v</c>: the getter call names the property; its setter writes back.</summary>
    private Place PropertyPlace(ILInstruction target)
    {
        if (target is not CallInstruction { Method: { AccessorOwner: IProperty { Setter: { } setter } } getter } get || get.Arguments.Count > 1)
            throw new Unsupported("compound assignment to an indexer or read-only property");
        var ty = RustTy.Of(getter.ReturnType);
        if (ty is Rt.Unsupported) throw new Unsupported("property of type " + getter.ReturnType.FullName);
        if (!getter.IsStatic && UnityMap.IsMathType(getter.DeclaringType)) return UnityPropertyPlace(get.Arguments[0], getter, setter, ty);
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
        IfInstruction ii when TypeOf(ii.TrueInst) is { } t && t.Equals(TypeOf(ii.FalseInst)) => t,
        _ => null,
    };

    private static Rt FieldTy(IField f)
    {
        var ty = RustTy.Of(f.Type);
        if (ty is Rt.Unsupported) throw new Unsupported("field of type " + f.Type.FullName);
        return ty;
    }

    private string Use(IField f, string ps, string ret, string kind, string prefix = "", string suffix = "") =>
        _traits.Use(new TraitItem(Trait(f.DeclaringType), prefix + Names.Field(f) + suffix, ps, ret, f.DeclaringType.ReflectionName + "." + f.Name, kind));
}
