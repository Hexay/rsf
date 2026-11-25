using ICSharpCode.Decompiler.IL;
using ICSharpCode.Decompiler.TypeSystem;

namespace Rsre.Emit;

/// <summary>
/// <c>Nullable&lt;T&gt;</c> as <c>Option&lt;T&gt;</c> and the <c>?.</c> chain (DESIGN.md § Nullable). A
/// <c>nullable.rewrap</c> is a labeled block; each <c>nullable.unwrap</c> inside breaks out of it with
/// the null of the block's type, which is known only once the block is translated: the break
/// carries a hole, filled afterwards.
/// </summary>
internal sealed partial class Translator
{
    private sealed record RewrapScope(NullableRewrap Inst, string Label, string Hole);

    private readonly List<RewrapScope> _rewraps = new();

    private RExpr Rewrap(NullableRewrap rw)
    {
        var id = _s.Labels++;
        var scope = new RewrapScope(rw, $"'n{id}", $"\u0001null{id}\u0001");
        _rewraps.Add(scope);
        RExpr inner;
        try
        {
            inner = Expr(rw.Argument);
        }
        finally
        {
            _rewraps.Remove(scope);
        }
        string value, nul;
        Rt ty;
        if (inner.Ty is Rt.Unit or Rt.Never && rw.Argument.ResultType == StackType.Void)
            (value, nul, ty) = (inner.Code + ";", "()", Rt.Unit);
        else if (inner.Ty == Rt.Ref || RustTy.IsOpt(inner.Ty))
            (value, nul, ty) = (inner.Code, inner.Ty == Rt.Ref ? "C::null()" : "None", inner.Ty);
        else
        {
            // a non-null value is wrapped into Nullable<T> (a struct store: f32 rounds)
            var t = Coerce.Stack(inner).Ty == Rt.Wide ? Rt.F32 : inner.Ty;
            if (!RustTy.IsValue(t)) throw new Unsupported("?. yielding " + inner.Ty);
            (value, nul, ty) = ($"Some({Coerce.To(inner, t)})", "None", Rt.Opt | t);
        }
        var code = $"({scope.Label}: {{ {value} }})".Replace(scope.Hole, nul);
        return new RExpr(code, ty);
    }

    /// <summary>The innermost open <c>nullable.rewrap</c> (the unwrap's jump target).</summary>
    private RewrapScope Target(NullableUnwrap nu) =>
        _rewraps.LastOrDefault(s => nu.IsDescendantOf(s.Inst)) ?? throw new Unsupported("nullable.unwrap outside its rewrap");

    private RExpr Unwrap(NullableUnwrap nu)
    {
        if (nu.RefOutput) throw new Unsupported("nullable.unwrap to an address");
        var s = Target(nu);
        var arg = nu.RefInput ? Load(nu.Argument) : Expr(nu.Argument);
        var t = Temp();
        if (arg.Ty == Rt.Ref)
            return new RExpr($"{{ let {t} = {arg.Code}; if {t} == C::null() {{ break {s.Label} {s.Hole}; }} {t} }}", Rt.Ref);
        if (!RustTy.IsOpt(arg.Ty)) throw new Unsupported("nullable.unwrap of " + arg.Ty);
        return new RExpr($"(match {arg.Code} {{ Some({t}) => {t}, None => break {s.Label} {s.Hole} }})", RustTy.Inner(arg.Ty));
    }

    /// <summary>A lifted operand as an <c>Option</c> (a plain value is <c>Some</c>) and its inner value type.</summary>
    private static (string Code, Rt Inner) Lifted(RExpr e) =>
        RustTy.IsOpt(e.Ty) ? (e.Code, RustTy.Inner(e.Ty)) : ($"Some({e.Code})", e.Ty);

    /// <summary>C# lifted compare: both null → <c>==</c> holds; one null → only <c>!=</c> holds.</summary>
    private RExpr LiftedCompare(Comp c)
    {
        var (l, lt) = Lifted(Expr(c.Left));
        var (r, rt) = Lifted(Expr(c.Right));
        var (x, y) = (Temp(), Temp());
        var core = CompareValues(c, new RExpr(x, lt), new RExpr(y, rt)).Code;
        var (bothNull, oneNull) = c.Kind switch
        {
            ComparisonKind.Equality => ("true", "false"),
            ComparisonKind.Inequality => ("false", "true"),
            _ => ("false", "false"),
        };
        return new RExpr($"(match ({l}, {r}) {{ (Some({x}), Some({y})) => {core}, (None, None) => {bothNull}, _ => {oneNull} }})", Rt.Bool);
    }

    /// <summary>Lifted arithmetic: null if either side is; the result wraps (f32 rounds) into <c>Nullable</c>.</summary>
    private RExpr LiftedBinary(BinaryNumericInstruction b)
    {
        var (l, lt) = Lifted(Expr(b.Left));
        var (r, rt) = Lifted(Expr(b.Right));
        var (x, y) = (Temp(), Temp());
        var v = Binary(b.Operator, b.Sign, b.UnderlyingResultType, false, new RExpr(x, lt), new RExpr(y, rt));
        var t = v.Ty == Rt.Wide ? Rt.F32 : v.Ty;
        return new RExpr($"(match ({l}, {r}) {{ (Some({x}), Some({y})) => Some({Coerce.To(v, t)}), _ => None }})", Rt.Opt | t);
    }

    private RExpr LiftedConvert(Conv cv)
    {
        var src = Expr(cv.Argument);
        if (!RustTy.IsOpt(src.Ty)) throw new Unsupported("lifted conversion of " + src.Ty);
        var x = Temp();
        var v = Convert(cv, new RExpr(x, RustTy.Inner(src.Ty)));
        var t = v.Ty == Rt.Wide ? Rt.F32 : v.Ty;
        return new RExpr($"(match {src.Code} {{ Some({x}) => Some({Coerce.To(v, t)}), None => None }})", Rt.Opt | t);
    }

    /// <summary><c>a ?? b</c>: <c>b</c> runs only when <c>a</c> is null.</summary>
    private RExpr Coalesce(NullCoalescingInstruction nc)
    {
        var a = Expr(nc.ValueInst);
        var t = Temp();
        switch (nc.Kind)
        {
            case NullCoalescingKind.Ref:
                return new RExpr($"{{ let {t} = {Coerce.To(a, Rt.Ref)}; if {t} != C::null() {{ {t} }} else {{ {Coerce.To(Expr(nc.FallbackInst), Rt.Ref)} }} }}", Rt.Ref);
            case NullCoalescingKind.Nullable when RustTy.IsOpt(a.Ty):
                return new RExpr($"{{ let {t} = {a.Code}; if {t}.is_some() {{ {t} }} else {{ {Coerce.To(Expr(nc.FallbackInst), a.Ty)} }} }}", a.Ty);
            case NullCoalescingKind.NullableWithValueFallback when RustTy.IsOpt(a.Ty):
            {
                // a value either way, as the stack holds it (no store: an f32 fallback stays wide)
                var some = Coerce.Stack(new RExpr(t, RustTy.Inner(a.Ty)));
                var fb = Coerce.Stack(Expr(nc.FallbackInst));
                var ty = fb.Ty == Rt.Never ? some.Ty : fb.Ty;
                return new RExpr($"(match {a.Code} {{ Some({t}) => {Coerce.To(some, ty)}, None => {Coerce.To(fb, ty)} }})", ty);
            }
        }
        throw new Unsupported("?? on " + a.Ty);
    }

    private static bool IsNullable(IType t) => t.IsKnownType(KnownTypeCode.NullableOfT);

    /// <summary><c>Nullable&lt;T&gt;</c>'s members: <c>HasValue</c>, <c>Value</c>, <c>GetValueOrDefault</c>, the constructor.</summary>
    private RExpr NullableCall(CallInstruction call)
    {
        var m = call.Method;
        var opt = RustTy.Of(m.DeclaringType);
        if (!RustTy.IsOpt(opt)) throw new Unsupported("Nullable of " + m.DeclaringType.FullName);
        var inner = RustTy.Inner(opt);
        if (m.IsConstructor)
        {
            var v = $"Some({Coerce.To(Expr(call.Arguments[call is NewObj ? 0 : 1]), inner)})";
            if (call is NewObj) return new RExpr(v, opt);
            var p = Place(call.Arguments[0]);
            return new RExpr(p.Wrap(p.Set(v)), Rt.Unit);
        }
        var self = Value(call.Arguments[0]);
        switch (m.Name, m.Parameters.Count)
        {
            case ("get_HasValue", 0):
                return new RExpr($"{self}.is_some()", Rt.Bool);
            case ("get_Value", 0):
                return new RExpr($"{self}.expect(\"vanilla throws: System.InvalidOperationException\")", inner);
            case ("GetValueOrDefault", 0):
                return new RExpr($"{self}.unwrap_or({RustTy.Default(inner)})", inner);
            case ("GetValueOrDefault", 1):
            {
                // receiver first, then the argument (C# order)
                var t = Temp();
                return new RExpr($"{{ let {t} = {self}; {t}.unwrap_or({Coerce.To(Expr(call.Arguments[1]), inner)}) }}", inner);
            }
        }
        throw new Unsupported($"Nullable.{m.Name}");
    }
}
