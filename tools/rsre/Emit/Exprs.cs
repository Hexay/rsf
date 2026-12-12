using ICSharpCode.Decompiler.IL;
using ICSharpCode.Decompiler.TypeSystem;

namespace Rsre.Emit;

/// <summary>Value instructions (DESIGN.md § Floats, § Integers); nullable forms in Nullable.cs, objects in Values.cs.</summary>
internal sealed partial class Translator
{
    private string Bool(ILInstruction inst) => Coerce.To(Expr(inst), Rt.Bool);

    private RExpr Expr(ILInstruction inst)
    {
        switch (inst)
        {
            case LdLoc ld when ld.Variable.Type is ByReferenceType:
                throw new Unsupported("by-ref value");
            case LdLoc ld:
                return Read(ld.Variable);
            case StLoc st:
                return new RExpr($"{{ {Assign(st)}; {Read(st.Variable).Code} }}", Var(st.Variable).Ty);
            case LdcI4 c:
                return new RExpr(Coerce.Literal(c.Value, Rt.I32), Rt.I32, c.Value);
            case LdcI8 c:
                return new RExpr(Coerce.Literal(c.Value, Rt.I64), Rt.I64, c.Value);
            case LdcF4 c:
                return new RExpr(Coerce.F32(c.Value), Rt.F32);
            case LdcF8 c:
                return new RExpr(Coerce.F64(c.Value), Rt.F64);
            case LdStr s:
                return new RExpr($"cx.str({Names.Str(s.Value)})", Rt.Ref);
            case LdNull:
                return new RExpr("C::null()", Rt.Ref);
            case DefaultValue d:
                return Default(d.Type);
            case LdObj lo:
            {
                var p = Place(lo.Target);
                return new RExpr(p.Wrap(p.Get), p.Ty);
            }
            case StObj so:
            {
                var p = Place(so.Target);
                var v = Coerce.To(Expr(so.Value), p.Ty);
                if (so.Parent is Block b && b.FinalInstruction != so) return new RExpr(p.Wrap(p.Set(v)), Rt.Unit);
                // an inline assignment (`a = (b.f = x)`): its value is what the field now holds
                var t = Temp();
                return new RExpr(p.Wrap($"{{ let {t} = {v}; {p.Set(t)}; {t} }}"), p.Ty);
            }
            case NumericCompoundAssign nca:
                return Compound(nca);
            case UserDefinedCompoundAssign uca:
                return UserCompound(uca);
            case CallInstruction call:
                return Call(call);
            case Comp c:
                return Compare(c);
            case BinaryNumericInstruction b when b.IsLifted && !b.CheckForOverflow:
                return LiftedBinary(b);
            case BinaryNumericInstruction b:
                return Binary(b.Operator, b.Sign, b.ResultType, b.CheckForOverflow, Expr(b.Left), Expr(b.Right));
            case BitNot bn when !bn.IsLifted:
            {
                var rt = RustTy.Stack(bn.ResultType);
                if (!RustTy.IsInt(rt)) throw new Unsupported("~ on " + bn.ResultType);
                return new RExpr($"(!{Coerce.To(Coerce.Stack(Expr(bn.Argument)), rt)})", rt);
            }
            case Conv cv:
                return cv.IsLifted ? LiftedConvert(cv) : Convert(cv);
            case IfInstruction ifi:
                return IfExpr(ifi);
            case SwitchInstruction sw when sw.ResultType != StackType.Void:
                return SwitchExpr(sw);
            case IsInst ii:
                return new RExpr(CxCall("isinst", [Coerce.To(Expr(ii.Argument), Rt.Ref), Names.Str(ii.Type.ReflectionName)]), Rt.Ref);
            case CastClass cc:
                return new RExpr(CxCall("castclass", [Coerce.To(Expr(cc.Argument), Rt.Ref), Names.Str(cc.Type.ReflectionName)]), Rt.Ref);
            case LdLen len:
            {
                var a = Coerce.To(Expr(len.Array), Rt.Ref);
                var call = CxCall("len", [a]);
                return len.ResultType == StackType.I4 ? new RExpr(call, Rt.I32) : new RExpr($"({call} as i64)", Rt.I64);
            }
            case NullCoalescingInstruction nc:
                return Coalesce(nc);
            case NullableRewrap rw:
                return Rewrap(rw);
            case NullableUnwrap nu:
                return Unwrap(nu);
            case Box bx:
                return BoxValue(bx);
            case UnboxAny ua:
                return UnboxValue(ua.Type, Expr(ua.Argument));
            case NewArr na:
                return NewArray(na);
            case MatchInstruction mi:
                return Match(mi);
            case Block b when b.Kind != BlockKind.ControlFlow:
                return BlockExpr(b);
            case LdVirtDelegate vd when !vd.Method.Name.StartsWith('<'):
                return new RExpr(CxCall("delegate", [Coerce.To(Expr(vd.Argument), Rt.Ref), Names.Str(vd.Method.DeclaringType.ReflectionName + "." + vd.Method.Name)]), Rt.Ref);
            case ILFunction lf:
                return Lambda(lf);
            case LdFtn:
                throw new Unsupported("delegate or lambda");
        }
        throw new Unsupported(inst.OpCode.ToString());
    }

    /// <summary>
    /// <c>x is T v</c> / <c>x is {} v</c>, then any property subpatterns (bool tests on <c>v</c>, in
    /// order, short-circuit): assigns <c>v</c>, yields whether it all matched.
    /// </summary>
    private RExpr Match(MatchInstruction mi)
    {
        if (mi.IsDeconstructCall || mi.IsDeconstructTuple) throw new Unsupported("pattern match beyond `is T v`");
        var vt = Var(mi.Variable).Ty;
        if (vt is Rt.Unsupported) throw new Unsupported("local of type " + mi.Variable.Type.FullName);
        var operand = Coerce.To(Expr(mi.TestedOperand), Rt.Ref);
        var subs = mi.SubPatterns.Select(Bool).ToList();
        var rest = string.Concat(subs.Select(s => $" && {s}"));
        if (vt != Rt.Ref)
        {
            // `o is int v`: a type test on the box, then its value
            if (!mi.CheckType || mi.Variable.Type.IsReferenceType != false) throw new Unsupported("pattern match beyond `is T v`");
            var o = Temp();
            var ty = Names.Str(mi.Variable.Type.ReflectionName);
            var unbox = $"cx.unbox::<{RustTy.Name(vt)}>({ty}, {o})";
            return new RExpr($"{{ let {o} = {operand}; if {CxCall("isinst", [o, ty])} != C::null() {{ {Write(mi.Variable, unbox)}; true{rest} }} else {{ false }} }}", Rt.Bool);
        }
        var test = mi.CheckType ? CxCall("isinst", [operand, Names.Str(mi.Variable.Type.ReflectionName)]) : operand;
        var v = Read(mi.Variable).Code;
        var matched = mi.CheckType || mi.CheckNotNull ? $"{v} != C::null()" : "true";
        return new RExpr($"{{ {Write(mi.Variable, test)}; {matched}{rest} }}", Rt.Bool);
    }

    /// <summary>An initializer / inline-assignment block: its statements, then its final value.</summary>
    private RExpr BlockExpr(Block b)
    {
        var parts = new List<string>();
        foreach (var inst in b.Instructions)
            parts.Add(inst is StLoc st ? Assign(st) + ";" : Expr(inst) is var e && e.Ty is Rt.Unit or Rt.Never ? e.Code + ";" : $"let _ = {e.Code};");
        var fin = Expr(b.FinalInstruction);
        return new RExpr($"{{ {string.Join(" ", parts)} {fin.Code} }}", fin.Ty);
    }

    private RExpr IfExpr(IfInstruction ifi)
    {
        // `if (a) b else 0` / `if (a) 1 else b` are && / || only when b is a bool: `c ? x : 0` has the same shape
        if (ifi.MatchLogicAnd(out var l, out var r) && IsBool(r)) return new RExpr($"({Bool(l)} && {Bool(r)})", Rt.Bool);
        if (ifi.MatchLogicOr(out l, out r) && IsBool(r)) return new RExpr($"({Bool(l)} || {Bool(r)})", Rt.Bool);
        var t = Expr(ifi.TrueInst);
        var f = Expr(ifi.FalseInst);
        var ty = t.Ty == Rt.Never ? f.Ty : t.Ty;
        if ((t.Ty == Rt.Bool || t.Lit is 0 or 1) && (f.Ty == Rt.Bool || f.Lit is 0 or 1) && ifi.ResultType == StackType.I4) ty = Rt.Bool;
        else if (ty is not Rt.Never) { t = Coerce.Stack(t); f = Coerce.Stack(f); ty = t.Ty == Rt.Never ? f.Ty : t.Ty; }
        return new RExpr($"(if {Bool(ifi.Condition)} {{ {Coerce.To(t, ty)} }} else {{ {Coerce.To(f, ty)} }})", ty);
    }

    /// <summary>Whether a value is a C# bool (IL only knows I4); probed by translating it, which records no state.</summary>
    private bool IsBool(ILInstruction inst)
    {
        if (inst is Comp || inst.MatchLogicNot(out _)) return true;
        // IfExpr's answer for a logic shape; probing a deep `a || b || …` chain by translation is exponential
        if (inst is IfInstruction ifi && (ifi.MatchLogicAnd(out _, out var r) || ifi.MatchLogicOr(out _, out r))) return IsBool(r);
        try
        {
            var e = Expr(inst);
            return e.Ty == Rt.Bool || e.Lit is 0 or 1;
        }
        catch (Unsupported)
        {
            return false;
        }
    }

    private RExpr Compare(Comp c)
    {
        if (c.LiftingKind == ComparisonLiftingKind.CSharp) return LiftedCompare(c);
        if (c.LiftingKind != ComparisonLiftingKind.None) throw new Unsupported("lifted (nullable) comparison");
        return CompareValues(c, Expr(c.Left), Expr(c.Right));
    }

    private static string CompareOp(Comp c) => c.Kind switch
    {
        ComparisonKind.Equality => "==",
        ComparisonKind.Inequality => "!=",
        ComparisonKind.LessThan => "<",
        ComparisonKind.LessThanOrEqual => "<=",
        ComparisonKind.GreaterThan => ">",
        ComparisonKind.GreaterThanOrEqual => ">=",
        _ => throw new Unsupported("comparison " + c.Kind),
    };

    private static RExpr CompareValues(Comp c, RExpr l, RExpr r)
    {
        var op = CompareOp(c);
        if (c.InputType == StackType.O)
            return new RExpr($"({Coerce.To(l, Rt.Ref)} {op} {Coerce.To(r, Rt.Ref)})", Rt.Bool);
        if (l.Ty == Rt.Bool && r.Lit is 0 && op is "==" or "!=")
            return new RExpr(op == "==" ? $"!{l.Code}" : l.Code, Rt.Bool);
        if (l.Ty == Rt.Bool && r.Ty == Rt.Bool && op is "==" or "!=")
            return new RExpr($"({l.Code} {op} {r.Code})", Rt.Bool);
        if (c.InputType is StackType.F4 or StackType.F8)
        {
            var (a, b) = (Coerce.To(Coerce.Stack(l), Rt.F64), Coerce.To(Coerce.Stack(r), Rt.F64));
            // unordered (cgt.un / clt.un): true on NaN
            if (c.Sign == Sign.Unsigned && op is not ("==" or "!="))
                return new RExpr($"!({a} {Inverse(op)} {b})", Rt.Bool);
            return new RExpr($"({a} {op} {b})", Rt.Bool);
        }
        var rt = c.InputType switch { StackType.I4 => Rt.I32, StackType.I8 or StackType.I => Rt.I64, _ => throw new Unsupported("comparison on " + c.InputType) };
        var (x, y) = (Coerce.To(Coerce.Stack(l), rt), Coerce.To(Coerce.Stack(r), rt));
        if (c.Sign == Sign.Unsigned && op is not ("==" or "!="))
        {
            var u = rt == Rt.I32 ? "u32" : "u64";
            return new RExpr($"(({x} as {u}) {op} ({y} as {u}))", Rt.Bool);
        }
        return new RExpr($"({x} {op} {y})", Rt.Bool);
    }
}
