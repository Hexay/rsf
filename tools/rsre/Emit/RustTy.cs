using ICSharpCode.Decompiler.IL;
using ICSharpCode.Decompiler.TypeSystem;

namespace Rsre.Emit;

/// <summary>
/// How a value is held in emitted Rust. <see cref="Wide"/> is an f32 expression Mono still holds in
/// double (DESIGN.md § Floats): it rounds only where it lands in an f32 slot.
/// </summary>
internal enum Rt { Unit, Bool, I8, U8, I16, U16, I32, U32, I64, U64, F32, F64, Wide, Ref, Vec3, Quat, Never, Unsupported }

internal static class RustTy
{
    /// <summary>Unity value types emitted as rsf-physics values (rsf-unity's math types).</summary>
    public static Rt Of(IType? t)
    {
        if (t is null) return Rt.Unsupported;
        if (t.Kind == TypeKind.Void) return Rt.Unit;
        if (t.Kind == TypeKind.Enum) return Of(t.GetDefinition()?.EnumUnderlyingType);
        switch (t.GetDefinition()?.KnownTypeCode ?? KnownTypeCode.None)
        {
            case KnownTypeCode.Boolean: return Rt.Bool;
            case KnownTypeCode.SByte: return Rt.I8;
            case KnownTypeCode.Byte: return Rt.U8;
            case KnownTypeCode.Int16: return Rt.I16;
            case KnownTypeCode.UInt16: case KnownTypeCode.Char: return Rt.U16;
            case KnownTypeCode.Int32: return Rt.I32;
            case KnownTypeCode.UInt32: return Rt.U32;
            case KnownTypeCode.Int64: return Rt.I64;
            case KnownTypeCode.UInt64: return Rt.U64;
            case KnownTypeCode.Single: return Rt.F32;
            case KnownTypeCode.Double: return Rt.F64;
        }
        switch (t.FullName)
        {
            case "UnityEngine.Vector3": return Rt.Vec3;
            case "UnityEngine.Quaternion": return Rt.Quat;
        }
        if (t.Kind is TypeKind.Class or TypeKind.Interface or TypeKind.Array or TypeKind.Delegate || t.IsReferenceType == true)
            return Rt.Ref;
        if (t.Kind == TypeKind.TypeParameter) return Rt.Ref;
        // other structs are binding handles (DESIGN.md § Values); Unity's are math and Nullable is a value the emitter would have to model
        if (t.Kind == TypeKind.Tuple) return Rt.Ref;
        if (t.Kind == TypeKind.Struct && !t.Namespace.StartsWith("UnityEngine", StringComparison.Ordinal) && t.FullName != "System.Nullable")
            return Rt.Ref;
        return Rt.Unsupported;
    }

    public static string Name(Rt t) => t switch
    {
        Rt.Unit => "()",
        Rt.Bool => "bool",
        Rt.I8 => "i8",
        Rt.U8 => "u8",
        Rt.I16 => "i16",
        Rt.U16 => "u16",
        Rt.I32 => "i32",
        Rt.U32 => "u32",
        Rt.I64 => "i64",
        Rt.U64 => "u64",
        Rt.F32 => "f32",
        Rt.F64 or Rt.Wide => "f64",
        Rt.Ref => "C::R",
        Rt.Vec3 => "Vec3",
        Rt.Quat => "Quat",
        _ => throw new InvalidOperationException("no Rust type for " + t),
    };

    /// <summary>The type as a trait signature spells it (inside the trait, `Self::R`).</summary>
    public static string TraitName(Rt t) => t == Rt.Ref ? "Self::R" : Name(t);

    public static string Default(Rt t) => t switch
    {
        Rt.Bool => "false",
        Rt.F32 => "0.0f32",
        Rt.F64 or Rt.Wide => "0.0f64",
        Rt.Ref => "C::null()",
        Rt.Vec3 => "Vec3::ZERO",
        Rt.Quat => "Quat::IDENTITY",
        Rt.Unit => "()",
        _ => "0" + Name(t),
    };

    /// <summary>The Rust type an evaluation-stack value of this kind computes in.</summary>
    public static Rt Stack(StackType s) => s switch
    {
        StackType.I4 => Rt.I32,
        StackType.I8 or StackType.I => Rt.I64,
        StackType.F4 => Rt.Wide,
        StackType.F8 => Rt.F64,
        StackType.O => Rt.Ref,
        StackType.Void => Rt.Unit,
        _ => Rt.Unsupported,
    };

    public static bool IsInt(Rt t) => t is Rt.I8 or Rt.U8 or Rt.I16 or Rt.U16 or Rt.I32 or Rt.U32 or Rt.I64 or Rt.U64;
    public static bool IsFloat(Rt t) => t is Rt.F32 or Rt.F64 or Rt.Wide;
    public static bool IsUnsigned(Rt t) => t is Rt.U8 or Rt.U16 or Rt.U32 or Rt.U64;
    public static bool Is64(Rt t) => t is Rt.I64 or Rt.U64;
}
