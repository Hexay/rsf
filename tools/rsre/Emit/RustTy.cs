using ICSharpCode.Decompiler.IL;
using ICSharpCode.Decompiler.TypeSystem;

namespace Rsre.Emit;

/// <summary>
/// How a value is held in emitted Rust. <see cref="Wide"/> is an f32 expression Mono still holds in
/// double (DESIGN.md § Floats): it rounds only where it lands in an f32 slot. <see cref="Opt"/> is a
/// flag: <c>Opt | T</c> = <c>Nullable&lt;T&gt;</c> as <c>Option&lt;T&gt;</c>.
/// </summary>
internal enum Rt
{
    Unit, Bool, I8, U8, I16, U16, I32, U32, I64, U64, F32, F64, Wide, Ref, Vec3, Quat, Vec2, Ray, Bounds, Mat4, Vec4, Color, Never, Unsupported,
    Opt = 0x100,
}

/// <summary>A Unity struct emitted as an rsf-unity/rsf-physics value: its Rust type, default and field spellings.</summary>
internal sealed record UnityValue(Rt Rt, string Rust, string Default, IReadOnlyDictionary<string, string> Fields);

internal static class RustTy
{
    private static Dictionary<string, string> F(params string[] kv) =>
        Enumerable.Range(0, kv.Length / 2).ToDictionary(i => kv[2 * i], i => kv[2 * i + 1]);

    /// <summary>Unity value types the emitter computes with (DESIGN.md § Values); field → Rust member path.</summary>
    public static readonly IReadOnlyDictionary<string, UnityValue> UnityValues = new Dictionary<string, UnityValue>
    {
        ["UnityEngine.Vector3"] = new(Rt.Vec3, "Vec3", "Vec3::ZERO", F("x", "x", "y", "y", "z", "z")),
        // default(Quaternion) is all zeros, not identity
        ["UnityEngine.Quaternion"] = new(Rt.Quat, "Quat", "rsf_physics::quat(0.0, 0.0, 0.0, 0.0)", F("x", "x", "y", "y", "z", "z", "w", "w")),
        ["UnityEngine.Vector2"] = new(Rt.Vec2, "Vec2", "Vec2::ZERO", F("x", "x", "y", "y")),
        ["UnityEngine.Ray"] = new(Rt.Ray, "Ray", "Ray::ZERO", F("m_Origin", "origin", "m_Direction", "direction")),
        ["UnityEngine.Bounds"] = new(Rt.Bounds, "Bounds", "Bounds::ZERO", F("m_Center", "center", "m_Extents", "extents")),
        ["UnityEngine.Matrix4x4"] = new(Rt.Mat4, "Matrix4x4", "[[0.0f32; 4]; 4]",
            F([.. Enumerable.Range(0, 16).SelectMany(i => new[] { $"m{i / 4}{i % 4}", $"[{i / 4}][{i % 4}]" })])),
        ["UnityEngine.Vector4"] = new(Rt.Vec4, "Vec4", "Vec4::ZERO", F("x", "x", "y", "y", "z", "z", "w", "w")),
        ["UnityEngine.Color"] = new(Rt.Color, "Color", "Color::CLEAR", F("r", "r", "g", "g", "b", "b", "a", "a")),
    };

    public static UnityValue? Unity(Rt t) => UnityValues.Values.FirstOrDefault(u => u.Rt == t);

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
            case KnownTypeCode.NullableOfT:
            {
                var inner = t.TypeArguments.Count == 1 ? Of(t.TypeArguments[0]) : Rt.Unsupported;
                return inner is Rt.Unsupported or Rt.Unit || IsOpt(inner) ? Rt.Unsupported : Rt.Opt | inner;
            }
        }
        if (UnityValues.TryGetValue(t.FullName, out var u)) return u.Rt;
        if (t.Kind is TypeKind.Class or TypeKind.Interface or TypeKind.Array or TypeKind.Delegate || t.IsReferenceType == true)
            return Rt.Ref;
        if (t.Kind is TypeKind.TypeParameter or TypeKind.Tuple) return Rt.Ref;
        // other structs are binding handles (DESIGN.md § Values); Unity math structs not modelled above stay unsupported
        if (t.Kind == TypeKind.Struct && !UnityMap.IsMathType(t)) return Rt.Ref;
        return Rt.Unsupported;
    }

    public static bool IsOpt(Rt t) => (t & Rt.Opt) != 0;

    /// <summary>The <c>T</c> of an <c>Opt | T</c>.</summary>
    public static Rt Inner(Rt t) => t & ~Rt.Opt;

    public static string Name(Rt t)
    {
        if (IsOpt(t)) return $"Option<{Name(Inner(t))}>";
        if (Unity(t) is { } u) return u.Rust;
        return t switch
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
            _ => throw new InvalidOperationException("no Rust type for " + t),
        };
    }

    /// <summary>The type as a trait signature spells it (inside the trait, `Self::R`).</summary>
    public static string TraitName(Rt t) => IsOpt(t) ? $"Option<{TraitName(Inner(t))}>" : t == Rt.Ref ? "Self::R" : Name(t);

    public static string Default(Rt t)
    {
        if (IsOpt(t)) return "None";
        if (Unity(t) is { } u) return u.Default;
        return t switch
        {
            Rt.Bool => "false",
            Rt.F32 => "0.0f32",
            Rt.F64 or Rt.Wide => "0.0f64",
            Rt.Ref => "C::null()",
            Rt.Unit => "()",
            _ => "0" + Name(t),
        };
    }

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

    /// <summary>A Rust value type the emitter computes with directly (not a binding handle).</summary>
    public static bool IsValue(Rt t) => t is not (Rt.Ref or Rt.Unit or Rt.Never or Rt.Unsupported);
}
