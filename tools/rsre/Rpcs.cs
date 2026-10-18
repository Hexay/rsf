using System.Globalization;
using System.Security.Cryptography;
using System.Text;
using Mono.Cecil;
using Mono.Cecil.Cil;

namespace Rsre;

internal sealed record RpcRow(string Type, string Name, uint Hash, string[] Guards, string Method, bool Dispatched) : IRow
{
    public string Text() =>
        $"{Type}.{Name}  {Hash}{(Dispatched ? "" : "  !not-dispatched")}\n    {(Guards.Length == 0 ? "(no guards)" : string.Join(" ", Guards))}";
}

/// <summary>
/// The client→server RPC surface: methods marked <c>[BaseEntity.RPC_Server]</c>, their
/// <c>RPC_Server.Conditional</c> guards, and the wire id <see cref="ManifestHash"/> of the method name.
/// </summary>
internal static class Rpcs
{
    public const string Attribute = "BaseEntity/RPC_Server";
    public const string Conditional = "BaseEntity/RPC_Server/Conditional";

    public static List<IRow> All(LoadedBuild b)
    {
        var guards = Xref.Subclasses(b, Conditional).Cast<TypeRow>().Select(r => r.Type).ToHashSet();
        var rows = new List<IRow>();
        foreach (var t in b.Types)
        {
            var handlers = t.Methods.Where(m => m.CustomAttributes.Any(a => Xref.Name(a.AttributeType) == Attribute)).ToList();
            if (handlers.Count == 0) continue;
            var dispatched = DispatchConstants(t);
            foreach (var m in handlers)
            {
                var hash = ManifestHash(m.Name);
                var g = m.CustomAttributes.Where(a => guards.Contains(Xref.Name(a.AttributeType))).Select(Render).ToArray();
                rows.Add(new RpcRow(Xref.Name(t), m.Name, hash, g, b.KeyOf(m), dispatched.Contains(unchecked((int)hash))));
            }
        }
        return rows.OrderBy(r => ((RpcRow)r).Type, StringComparer.Ordinal).ThenBy(r => ((RpcRow)r).Name, StringComparer.Ordinal).ToList();
    }

    /// <summary>
    /// <c>StringPool.Add</c> → <c>StringEx.ManifestHash</c> (Rust.Global): MD5 of the lowercased UTF-8
    /// string, first four bytes little-endian. <c>OnRpcMessage</c> switches on these constants.
    /// </summary>
    public static uint ManifestHash(string s) =>
        string.IsNullOrEmpty(s) ? 0u : BitConverter.ToUInt32(MD5.HashData(Encoding.UTF8.GetBytes(s.ToLowerInvariant())), 0);

    private static HashSet<int> DispatchConstants(TypeDefinition t) =>
        t.Methods.Where(m => m.Name == "OnRpcMessage" && m.HasBody).SelectMany(m => m.Body.Instructions)
            .Where(i => i.OpCode.Code == Code.Ldc_I4).Select(i => (int)i.Operand).ToHashSet();

    private static string Render(CustomAttribute a)
    {
        var args = a.ConstructorArguments.Select(c => Value(c.Value))
            .Concat(a.Properties.Concat(a.Fields).Select(n => n.Name + "=" + Value(n.Argument.Value)));
        var list = string.Join(", ", args);
        return a.AttributeType.Name + (list.Length == 0 ? "" : "(" + list + ")");
    }

    private static string Value(object? v) => v switch
    {
        null => "null",
        string s => "\"" + s + "\"",
        bool b => b ? "true" : "false",
        CustomAttributeArgument nested => Value(nested.Value),
        _ => Convert.ToString(v, CultureInfo.InvariantCulture) ?? "",
    };
}
