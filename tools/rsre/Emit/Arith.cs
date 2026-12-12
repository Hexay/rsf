using ICSharpCode.Decompiler.IL;
using ICSharpCode.Decompiler.TypeSystem;

namespace Rsre.Emit;

/// <summary>Arithmetic, compound assignment and conversions (DESIGN.md § Floats, § Integers).</summary>
internal sealed partial class Translator
{
    private static string Inverse(string op) => op switch { "<" => ">=", "<=" => ">", ">" => "<=", ">=" => "<", _ => op };

    private static RExpr Binary(BinaryNumericOperator op, Sign sign, StackType result, bool checkedOrLifted, RExpr left, RExpr right)
    {
        if (checkedOrLifted) throw new Unsupported("checked or lifted arithmetic");
        if (left.Ty == Rt.Bool && right.Ty == Rt.Bool && op is BinaryNumericOperator.BitAnd or BinaryNumericOperator.BitOr or BinaryNumericOperator.BitXor)
            return new RExpr($"({left.Code} {BitOp(op)} {right.Code})", Rt.Bool);
        var rt = RustTy.Stack(result);
        if (rt is Rt.Unsupported or Rt.Ref or Rt.Unit) throw new Unsupported("arithmetic on " + result);
        var l = Coerce.To(Coerce.Stack(left), rt);
        if (op is BinaryNumericOperator.ShiftLeft or BinaryNumericOperator.ShiftRight)
        {
            var n = $"({Coerce.To(Coerce.Stack(right), Rt.I32)} as u32)";
            if (op == BinaryNumericOperator.ShiftLeft) return new RExpr($"{l}.wrapping_shl({n})", rt);
            var u = rt == Rt.I32 ? "u32" : "u64";
            return sign == Sign.Unsigned
                ? new RExpr($"(({l} as {u}).wrapping_shr({n}) as {RustTy.Name(rt)})", rt)
                : new RExpr($"{l}.wrapping_shr({n})", rt);
        }
        var r = Coerce.To(Coerce.Stack(right), rt);
        if (RustTy.IsFloat(rt))
            return new RExpr($"({l} {ArithOp(op)} {r})", rt);
        switch (op)
        {
            case BinaryNumericOperator.Add: return new RExpr($"{l}.wrapping_add({r})", rt);
            case BinaryNumericOperator.Sub: return new RExpr($"{l}.wrapping_sub({r})", rt);
            case BinaryNumericOperator.Mul: return new RExpr($"{l}.wrapping_mul({r})", rt);
            case BinaryNumericOperator.Div or BinaryNumericOperator.Rem when sign == Sign.Unsigned:
            {
                var u = rt == Rt.I32 ? "u32" : "u64";
                return new RExpr($"(({l} as {u}) {ArithOp(op)} ({r} as {u})) as {RustTy.Name(rt)}", rt);
            }
            // a throwing division (by zero, MIN / -1) panics, as vanilla throws
            case BinaryNumericOperator.Div or BinaryNumericOperator.Rem: return new RExpr($"({l} {ArithOp(op)} {r})", rt);
            default: return new RExpr($"({l} {BitOp(op)} {r})", rt);
        }
    }

    private static string ArithOp(BinaryNumericOperator op) => op switch
    {
        BinaryNumericOperator.Add => "+",
        BinaryNumericOperator.Sub => "-",
        BinaryNumericOperator.Mul => "*",
        BinaryNumericOperator.Div => "/",
        BinaryNumericOperator.Rem => "%",
        _ => throw new Unsupported("float " + op),
    };

    private static string BitOp(BinaryNumericOperator op) => op switch
    {
        BinaryNumericOperator.BitAnd => "&",
        BinaryNumericOperator.BitOr => "|",
        BinaryNumericOperator.BitXor => "^",
        _ => throw new Unsupported("operator " + op),
    };

    private RExpr Compound(NumericCompoundAssign nca)
    {
        var p = nca.TargetKind switch
        {
            CompoundTargetKind.Address => Place(nca.Target),
            CompoundTargetKind.Property => PropertyPlace(nca.Target),
            _ => throw new Unsupported("compound assignment to a " + nca.TargetKind),
        };
        var (cur, next) = (Temp(), Temp());
        var v = Binary(nca.Operator, nca.Sign, nca.ResultType, nca.CheckForOverflow || nca.IsLifted, new RExpr(cur, p.Ty), Expr(nca.Value));
        return CompoundStore(p, cur, next, Coerce.To(v, p.Ty), nca.EvalMode);
    }

    /// <summary><c>x op= v</c> with a user-defined operator (<c>Vector3 +=</c>, <c>Quaternion *=</c>).</summary>
    private RExpr UserCompound(UserDefinedCompoundAssign uca)
    {
        var p = uca.TargetKind switch
        {
            CompoundTargetKind.Address => Place(uca.Target),
            CompoundTargetKind.Property => PropertyPlace(uca.Target),
            _ => throw new Unsupported("compound assignment to a " + uca.TargetKind),
        };
        var (cur, next) = (Temp(), Temp());
        var v = OperatorCall(uca.Method, [new RExpr(cur, p.Ty), Expr(uca.Value)]);
        return CompoundStore(p, cur, next, Coerce.To(v, p.Ty), uca.EvalMode);
    }

    private static RExpr CompoundStore(Place p, string cur, string next, string store, CompoundEvalMode mode)
    {
        var keep = mode == CompoundEvalMode.EvaluatesToNewValue ? next : cur;
        return new RExpr(p.Wrap($"{{ let {cur} = {p.Get}; let {next} = {store}; {p.Set(next)}; {keep} }}"), p.Ty);
    }

    private static RExpr Convert(Conv cv, RExpr src)
    {
        if (cv.CheckForOverflow) throw new Unsupported("checked conversion");
        if (src.Ty == Rt.F32 && cv.TargetType == PrimitiveType.R4) return src;
        var s = Coerce.Stack(src);
        var target = cv.TargetType switch
        {
            PrimitiveType.I1 => Rt.I8, PrimitiveType.U1 => Rt.U8, PrimitiveType.I2 => Rt.I16, PrimitiveType.U2 => Rt.U16,
            PrimitiveType.I4 => Rt.I32, PrimitiveType.U4 => Rt.U32, PrimitiveType.I8 => Rt.I64, PrimitiveType.U8 => Rt.U64,
            PrimitiveType.I => Rt.I64, PrimitiveType.R4 => Rt.F32, PrimitiveType.R8 => Rt.F64,
            _ => throw new Unsupported("conversion to " + cv.TargetType),
        };
        if (RustTy.IsFloat(s.Ty))
        {
            if (target == Rt.F32) return s.Ty == Rt.F32 ? s : new RExpr($"({s.Code} as f32)", Rt.F32);
            if (target == Rt.F64) return new RExpr(Coerce.To(s, Rt.F64), Rt.F64);
            var d = Coerce.To(s, Rt.F64);
            return target switch
            {
                Rt.I32 => new RExpr($"rsf_emit::rt::f_i32({d})", Rt.I32),
                Rt.I64 => new RExpr($"rsf_emit::rt::f_i64({d})", Rt.I64),
                Rt.I8 or Rt.U8 or Rt.I16 or Rt.U16 => new RExpr($"(rsf_emit::rt::f_i32({d}) as {RustTy.Name(target)})", target),
                _ => throw new Unsupported("float → " + cv.TargetType),
            };
        }
        if (!RustTy.IsInt(s.Ty)) throw new Unsupported($"conversion from {s.Ty}");
        var unsignedIn = cv.InputSign == Sign.Unsigned;
        if (target is Rt.F32 or Rt.F64)
        {
            var from = unsignedIn ? $"({s.Code} as {(RustTy.Is64(s.Ty) ? "u64" : "u32")})" : s.Code;
            return new RExpr($"({from} as {RustTy.Name(target)})", target);
        }
        if (RustTy.Is64(target) && !RustTy.Is64(s.Ty) && unsignedIn)
            return new RExpr($"(({s.Code} as u32) as {RustTy.Name(target)})", target);
        return s.Ty == target ? s : new RExpr($"({s.Code} as {RustTy.Name(target)})", target);
    }

    private RExpr Convert(Conv cv) => Convert(cv, Expr(cv.Argument));
}
