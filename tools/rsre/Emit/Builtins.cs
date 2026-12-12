using ICSharpCode.Decompiler.TypeSystem;

namespace Rsre.Emit;

/// <summary>BCL integer helpers whose Rust spelling is exact by construction (no float, no Unity code).</summary>
internal static class Builtins
{
    public static Func<List<RExpr>, RExpr>? Find(IMethod m)
    {
        if (m.DeclaringType.FullName != "System.Math" || m.Parameters.Count == 0) return null;
        var rt = RustTy.Of(m.Parameters[0].Type);
        if (rt is not (Rt.I32 or Rt.I64) || m.Parameters.Any(p => RustTy.Of(p.Type) != rt)) return null;
        return m.Name switch
        {
            "Max" when m.Parameters.Count == 2 => a => new RExpr($"std::cmp::max({Coerce.To(a[0], rt)}, {Coerce.To(a[1], rt)})", rt),
            "Min" when m.Parameters.Count == 2 => a => new RExpr($"std::cmp::min({Coerce.To(a[0], rt)}, {Coerce.To(a[1], rt)})", rt),
            // Math.Abs(int.MinValue) throws OverflowException
            "Abs" when m.Parameters.Count == 1 => a => new RExpr($"{Coerce.To(a[0], rt)}.checked_abs().expect(\"vanilla throws: System.OverflowException\")", rt),
            _ => null,
        };
    }
}
