using Mono.Cecil;
using Mono.Cecil.Cil;

namespace ProtoSchema;

/// <summary>Small IL predicates shared by the Serialize and Deserialize scanners.</summary>
internal static class Il
{
    public static int? LdcI4(Instruction i) => i.OpCode.Code switch
    {
        Code.Ldc_I4_M1 => -1,
        Code.Ldc_I4_0 => 0,
        Code.Ldc_I4_1 => 1,
        Code.Ldc_I4_2 => 2,
        Code.Ldc_I4_3 => 3,
        Code.Ldc_I4_4 => 4,
        Code.Ldc_I4_5 => 5,
        Code.Ldc_I4_6 => 6,
        Code.Ldc_I4_7 => 7,
        Code.Ldc_I4_8 => 8,
        Code.Ldc_I4_S => (sbyte)i.Operand,
        Code.Ldc_I4 => (int)i.Operand,
        _ => null,
    };

    /// <summary>Index of the argument an ldarg/ldarga loads, counting `this` as 0 for instance methods.</summary>
    public static int? ArgIndex(Instruction i, MethodDefinition m)
    {
        var offset = m.HasThis ? 1 : 0;
        return i.OpCode.Code switch
        {
            Code.Ldarg_0 => 0,
            Code.Ldarg_1 => 1,
            Code.Ldarg_2 => 2,
            Code.Ldarg_3 => 3,
            Code.Ldarg_S or Code.Ldarg or Code.Ldarga_S or Code.Ldarga => ((ParameterDefinition)i.Operand).Index + offset,
            _ => null,
        };
    }

    public static MethodReference? Callee(Instruction i) =>
        i.OpCode.Code is Code.Call or Code.Callvirt or Code.Newobj ? i.Operand as MethodReference : null;

    public static bool Calls(Instruction i, string declaringType, string name) =>
        Callee(i) is { } m && m.Name == name && m.DeclaringType.FullName == declaringType;

    public static bool IsConditionalBranch(Instruction i) => i.OpCode.FlowControl == FlowControl.Cond_Branch;

    /// <summary>
    /// The member an instruction touches on <paramref name="owner"/>: a field via ldfld/ldflda/stfld, or a
    /// property via its get_/set_ accessor (external value types such as Facepunch.Nexus.Uuid).
    /// </summary>
    public static Member? OwnField(Instruction i, string owner)
    {
        if (i.OpCode.Code is Code.Ldfld or Code.Ldflda or Code.Stfld && i.Operand is FieldReference f && f.DeclaringType.FullName == owner)
            return new Member(f.Name, f.FieldType, i.OpCode.Code == Code.Stfld);
        if (Callee(i) is { } m && m.DeclaringType.FullName == owner && m.Name.Length > 4 && m.Name[3] == '_')
        {
            if (m.Name.StartsWith("get_", StringComparison.Ordinal)) return new Member(m.Name[4..], m.ReturnType, false);
            if (m.Name.StartsWith("set_", StringComparison.Ordinal)) return new Member(m.Name[4..], m.Parameters[0].ParameterType, true);
        }
        return null;
    }

    public const string BufferStream = "BufferStream";
    public const string Parser = "SilentOrbit.ProtocolBuffers.ProtocolParser";
    public const string Key = "SilentOrbit.ProtocolBuffers.Key";
}

internal sealed record Member(string Name, TypeReference FieldType, bool IsStore);

/// <summary>An IL shape the extractor does not recognise. Fail the build rather than guess (report 09 §3).</summary>
internal sealed class ShapeException(string message) : InvalidOperationException(message);
