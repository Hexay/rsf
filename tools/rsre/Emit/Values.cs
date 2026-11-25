using ICSharpCode.Decompiler.IL;
using ICSharpCode.Decompiler.TypeSystem;

namespace Rsre.Emit;

/// <summary>Boxing, arrays, defaults and value-type construction (DESIGN.md § Values).</summary>
internal sealed partial class Translator
{
    private RExpr Default(IType t)
    {
        var rt = RustTy.Of(t);
        if (rt is Rt.Unsupported) throw new Unsupported("default(" + t.FullName + ")");
        if (rt == Rt.Ref && IsValueType(t)) return new RExpr($"cx.default_of({Names.Str(t.ReflectionName)})", Rt.Ref);
        return new RExpr(RustTy.Default(rt), rt);
    }

    /// <summary><c>box T(v)</c>: a value-type box is a new object; a reference "box" is the reference itself.</summary>
    private RExpr BoxValue(Box bx)
    {
        var v = Expr(bx.Argument);
        if (!IsValueType(bx.Type)) return new RExpr(Coerce.To(v, Rt.Ref), Rt.Ref);
        var rt = RustTy.Of(bx.Type);
        if (rt is Rt.Unsupported) throw new Unsupported("box of " + bx.Type.FullName);
        if (RustTy.IsOpt(rt))
        {
            // a null Nullable boxes to null, any other to its T
            var inner = ((ParameterizedType)bx.Type).TypeArguments[0];
            var x = Temp();
            return new RExpr($"(match {Coerce.To(v, rt)} {{ Some({x}) => {CxCall("box_", [Names.Str(inner.ReflectionName), x])}, None => C::null() }})", Rt.Ref);
        }
        // the box stores the value: an f32 rounds
        return new RExpr(CxCall("box_", [Names.Str(bx.Type.ReflectionName), Coerce.To(v, rt)]), Rt.Ref);
    }

    /// <summary><c>unbox.any T(o)</c>: a reference type is a cast; a Nullable unboxes null to <c>None</c>.</summary>
    private RExpr UnboxValue(IType t, RExpr o)
    {
        var obj = Coerce.To(o, Rt.Ref);
        if (!IsValueType(t)) return new RExpr(CxCall("castclass", [obj, Names.Str(t.ReflectionName)]), Rt.Ref);
        var rt = RustTy.Of(t);
        if (rt is Rt.Unsupported) throw new Unsupported("unbox of " + t.FullName);
        if (RustTy.IsOpt(rt))
        {
            var inner = ((ParameterizedType)t).TypeArguments[0];
            var x = Temp();
            return new RExpr($"{{ let {x} = {obj}; if {x} == C::null() {{ None }} else {{ Some(cx.unbox::<{RustTy.Name(RustTy.Inner(rt))}>({Names.Str(inner.ReflectionName)}, {x})) }} }}", rt);
        }
        var (pre, name) = Bind(obj);
        var call = $"cx.unbox::<{RustTy.Name(rt)}>({Names.Str(t.ReflectionName)}, {name})";
        return new RExpr(pre.Length == 0 ? call : $"{{ {pre} {call} }}", rt);
    }

    private RExpr NewArray(NewArr na)
    {
        if (na.Indices.Count != 1) throw new Unsupported("multi-dimensional array");
        var len = Coerce.Stack(Expr(na.Indices[0]));
        if (len.Ty != Rt.I32) throw new Unsupported("array length of " + len.Ty);
        return new RExpr(CxCall("new_arr", [Names.Str(na.Type.ReflectionName), len.Code]), Rt.Ref);
    }

    /// <summary>The value <c>new T(args)</c> makes for a value type (Unity value, Nullable or struct handle).</summary>
    private RExpr NewValue(CallInstruction call, int first)
    {
        var m = call.Method;
        var args = call.Arguments.Skip(first).ToList();
        if (UnityMap.IsMathType(m.DeclaringType)) return UnityNew(m, args);
        var ps = new List<string>();
        var vs = new List<string>();
        foreach (var (p, a) in m.Parameters.Zip(args))
        {
            if (p.Type is ByReferenceType) throw new Unsupported("by-ref constructor argument");
            var pt = RustTy.Of(p.Type);
            if (pt is Rt.Unsupported) throw new Unsupported("argument of type " + p.Type.FullName);
            ps.Add($"{Names.Ident(p.Name).Replace("r#", "")}_: {RustTy.TraitName(pt)}");
            vs.Add(Coerce.To(Expr(a), pt));
        }
        return new RExpr(CxCall(Dispatch(m, false, ps, "Self::R", ctor: true), vs), Rt.Ref);
    }

    /// <summary><c>call T..ctor(addr, args)</c> on a value type: the place takes the new value.</summary>
    private RExpr InPlaceCtor(CallInstruction call)
    {
        var p = Place(call.Arguments[0]);
        var v = NewValue(call, 1);
        return new RExpr(p.Wrap(p.Set(Coerce.To(v, p.Ty))), Rt.Unit);
    }
}
