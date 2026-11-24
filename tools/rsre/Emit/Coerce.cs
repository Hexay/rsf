using System.Globalization;

namespace Rsre.Emit;

/// <summary>An emitted Rust expression and how it holds its value; <see cref="Lit"/> = an integer constant.</summary>
internal readonly record struct RExpr(string Code, Rt Ty, long? Lit = null)
{
    public static RExpr Todo(string what) => new($"todo!({Names.Str("emit: " + what)})", Rt.Never);
}

/// <summary>A construct the emitter has no exact translation for; becomes <c>todo!("emit: …")</c> where it occurs.</summary>
internal sealed class Unsupported(string construct) : Exception(construct)
{
    public string Construct { get; } = construct;
}

/// <summary>Implicit IL conversions between <see cref="Rt"/>s (stores, arguments, stack widening).</summary>
internal static class Coerce
{
    public static string To(RExpr e, Rt target)
    {
        var from = e.Ty;
        if (from == Rt.Never || from == target) return e.Code;
        if (from == Rt.Unsupported || target == Rt.Unsupported) throw new Unsupported($"value of unsupported type ({from}→{target})");
        if (target == Rt.Bool)
        {
            if (e.Lit is 0) return "false";
            if (e.Lit is 1) return "true";
            if (RustTy.IsInt(from)) return $"({e.Code} != 0)";
            if (from == Rt.Ref) return $"({e.Code} != C::null())";
        }
        if (from == Rt.Bool && RustTy.IsInt(target)) return $"({e.Code} as {RustTy.Name(target)})";
        if (RustTy.IsInt(from) && RustTy.IsInt(target))
            return e.Lit is { } lit && Fits(lit, target) ? Literal(lit, target) : $"({e.Code} as {RustTy.Name(target)})";
        switch (from, target)
        {
            case (Rt.F32, Rt.Wide or Rt.F64): return $"({e.Code} as f64)";
            case (Rt.Wide, Rt.F32): return $"({e.Code} as f32)";
            case (Rt.Wide, Rt.F64) or (Rt.F64, Rt.Wide): return e.Code;
        }
        throw new Unsupported($"implicit {from}→{target}");
    }

    public static RExpr As(RExpr e, Rt target) => new(To(e, target), target, e.Lit);

    /// <summary>The value as the evaluation stack holds it (ints at least 32 bits, f32 wide).</summary>
    public static RExpr Stack(RExpr e) => e.Ty switch
    {
        Rt.Bool or Rt.I8 or Rt.U8 or Rt.I16 or Rt.U16 or Rt.U32 => As(e, Rt.I32),
        Rt.U64 => As(e, Rt.I64),
        Rt.F32 => As(e, Rt.Wide),
        _ => e,
    };

    public static string Literal(long v, Rt t) => t switch
    {
        Rt.I32 when v == int.MinValue => "i32::MIN",
        Rt.I64 when v == long.MinValue => "i64::MIN",
        _ when v < 0 => $"({v}{RustTy.Name(t)})",
        _ => $"{v}{RustTy.Name(t)}",
    };

    private static bool Fits(long v, Rt t) => t switch
    {
        Rt.I8 => v is >= sbyte.MinValue and <= sbyte.MaxValue,
        Rt.U8 => v is >= 0 and <= byte.MaxValue,
        Rt.I16 => v is >= short.MinValue and <= short.MaxValue,
        Rt.U16 => v is >= 0 and <= ushort.MaxValue,
        Rt.I32 => v is >= int.MinValue and <= int.MaxValue,
        Rt.U32 => v is >= 0 and <= uint.MaxValue,
        Rt.I64 => true,
        Rt.U64 => v >= 0,
        _ => false,
    };

    public static string F32(float f) =>
        float.IsFinite(f) && f.ToString("R", CultureInfo.InvariantCulture) is var s && !s.Contains('E')
            ? (s.Contains('.') ? s : s + ".0") + "f32"
            : $"f32::from_bits(0x{BitConverter.SingleToUInt32Bits(f):x8})";

    public static string F64(double d) =>
        double.IsFinite(d) && d.ToString("R", CultureInfo.InvariantCulture) is var s && !s.Contains('E')
            ? (s.Contains('.') ? s : s + ".0") + "f64"
            : $"f64::from_bits(0x{BitConverter.DoubleToUInt64Bits(d):x16})";
}
