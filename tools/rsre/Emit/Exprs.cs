using ICSharpCode.Decompiler.IL;
using ICSharpCode.Decompiler.TypeSystem;

namespace Rsre.Emit;

/// <summary>Value instructions (DESIGN.md § Floats, § Integers).</summary>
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
                return Var(ld.Variable).Ty is Rt.Unsupported ? throw new Unsupported("local of type " + ld.Variable.Type.FullName)
                    : new RExpr(Var(ld.Variable).Name, Var(ld.Variable).Ty);
            case StLoc st:
                return new RExpr($"{{ {Assign(st)}; {Var(st.Variable).Name} }}", Var(st.Variable).Ty);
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
                return new RExpr(p.Wrap(p.Set(Coerce.To(Expr(so.Value), p.Ty))), Rt.Unit);
            }
            case NumericCompoundAssign nca:
                return Compound(nca);
            case CallInstruction call:
                return Call(call);
            case Comp c:
                return Compare(c);
            case BinaryNumericInstruction b:
                return Binary(b.Operator, b.Sign, b.ResultType, b.CheckForOverflow || b.IsLifted, Expr(b.Left), Expr(b.Right));
            case Conv cv:
                return Convert(cv);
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
            case NullCoalescingInstruction nc when nc.Kind == NullCoalescingKind.Ref:
                return new RExpr($"{{ let t = {Coerce.To(Expr(nc.ValueInst), Rt.Ref)}; if t != C::null() {{ t }} else {{ {Coerce.To(Expr(nc.FallbackInst), Rt.Ref)} }} }}", Rt.Ref);
            case MatchInstruction mi:
                return Match(mi);
            case Block b when b.Kind != BlockKind.ControlFlow:
                return BlockExpr(b);
            case LdVirtDelegate vd when !vd.Method.Name.StartsWith('<'):
                return new RExpr(CxCall("delegate", [Coerce.To(Expr(vd.Argument), Rt.Ref), Names.Str(vd.Method.DeclaringType.ReflectionName + "." + vd.Method.Name)]), Rt.Ref);
            case LdFtn:
            case ILFunction:
                throw new Unsupported("delegate or lambda");
        }
        throw new Unsupported(inst.OpCode.ToString());
    }

    /// <summary><c>x is T v</c> / <c>x is {} v</c>: assigns <c>v</c>, yields whether it matched.</summary>
    private RExpr Match(MatchInstruction mi)
    {
        if (mi.SubPatterns.Count > 0 || mi.IsDeconstructCall || mi.IsDeconstructTuple || mi.HasDesignator && Var(mi.Variable).Ty != Rt.Ref)
            throw new Unsupported("pattern match beyond `is T v`");
        var operand = Coerce.To(Expr(mi.TestedOperand), Rt.Ref);
        var test = mi.CheckType ? CxCall("isinst", [operand, Names.Str(mi.Variable.Type.ReflectionName)]) : operand;
        var v = Var(mi.Variable).Name;
        var matched = mi.CheckType || mi.CheckNotNull ? $"{v} != C::null()" : "true";
        return new RExpr($"{{ {v} = {test}; {matched} }}", Rt.Bool);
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

    private (string Name, Rt Ty) Var(ILVariable v) =>
        _vars.TryGetValue(v, out var x) ? x : throw new Unsupported("variable " + v.Name);

    private string Assign(StLoc st)
    {
        var (name, ty) = Var(st.Variable);
        if (ty is Rt.Unsupported or Rt.Unit) throw new Unsupported("local of type " + st.Variable.Type.FullName);
        return $"{name} = {Coerce.To(Expr(st.Value), ty)}";
    }

    private RExpr Default(IType t)
    {
        var rt = RustTy.Of(t);
        if (rt is Rt.Unsupported) throw new Unsupported("default(" + t.FullName + ")");
        if (rt == Rt.Ref && t.Kind == TypeKind.Struct) throw new Unsupported("default(" + t.FullName + ") of a handle struct");
        return new RExpr(RustTy.Default(rt), rt);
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
        if (c.LiftingKind != ComparisonLiftingKind.None) throw new Unsupported("lifted (nullable) comparison");
        var op = c.Kind switch
        {
            ComparisonKind.Equality => "==",
            ComparisonKind.Inequality => "!=",
            ComparisonKind.LessThan => "<",
            ComparisonKind.LessThanOrEqual => "<=",
            ComparisonKind.GreaterThan => ">",
            ComparisonKind.GreaterThanOrEqual => ">=",
            _ => throw new Unsupported("comparison " + c.Kind),
        };
        var l = Expr(c.Left);
        var r = Expr(c.Right);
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
