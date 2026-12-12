using Mono.Cecil;
using Mono.Cecil.Cil;

namespace Rsre;

/// <summary>A field a <c>Save(SaveInfo)</c> body copies into the message as is: <c>info.msg.sub.f = this.field</c>.
/// <see cref="Proto"/> is the message path below <c>info.msg</c> (<c>sub.f</c>); a value through a local, a call or a
/// conversion is left out.</summary>
internal sealed record SaveMapRow(string Type, string Field, string Proto) : IRow
{
    public string Text() => $"{Type}\t{Field}\t{Proto}";
}

internal static class SaveMap
{
    /// <summary><c>xref save-map</c>: one row per (Save's type, field, proto path), in type then field order.</summary>
    public static List<IRow> All(LoadedBuild b)
    {
        var rows = new SortedSet<(string, string, string)>();
        foreach (var t in b.Types.Where(t => !t.IsInterface))
        foreach (var m in t.Methods.Where(m => m.Name == "Save" && m.HasBody && m.Parameters.Count == 1 && m.Parameters[0].ParameterType.Name == "SaveInfo"))
        foreach (var (field, proto) in Copies(m))
            rows.Add((t.FullName.Replace('/', '+'), field, proto));
        return rows.Select(r => (IRow)new SaveMapRow(r.Item1, r.Item2, r.Item3)).ToList();
    }

    /// <summary><c>ldarg.1; ldfld msg; ldfld …; ldarg.0; ldfld field; stfld ProtoBuf.T::f</c>.</summary>
    private static IEnumerable<(string, string)> Copies(MethodDefinition m)
    {
        var ins = m.Body.Instructions;
        for (var i = 4; i < ins.Count; i++)
        {
            if (ins[i].OpCode.Code != Code.Stfld || ins[i].Operand is not FieldReference dst || dst.DeclaringType.Namespace != "ProtoBuf") continue;
            if (ins[i - 1].OpCode.Code != Code.Ldfld || ins[i - 1].Operand is not FieldReference src || ins[i - 2].OpCode.Code != Code.Ldarg_0) continue;
            if (src.DeclaringType.Namespace == "ProtoBuf") continue;
            var path = new List<string> { dst.Name };
            var j = i - 3;
            for (; j >= 0 && ins[j].OpCode.Code == Code.Ldfld && ins[j].Operand is FieldReference hop; j--) path.Insert(0, hop.Name);
            // the chain starts at `info.msg`: its first hop is SaveInfo::msg
            if (j < 0 || ins[j].OpCode.Code != Code.Ldarg_1 || path.Count < 2 || path[0] != "msg") continue;
            yield return ($"{src.DeclaringType.FullName.Replace('/', '+')}::{src.Name}", string.Join('.', path.Skip(1)));
        }
    }
}
