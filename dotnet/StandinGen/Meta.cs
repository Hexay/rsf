using Microsoft.CodeAnalysis.CSharp;
using Mono.Cecil;

namespace StandinGen;

static class Meta
{
    public static readonly Dictionary<string, string> Operators = new()
    {
        ["op_Addition"] = "+", ["op_Subtraction"] = "-", ["op_Multiply"] = "*", ["op_Division"] = "/",
        ["op_Modulus"] = "%", ["op_BitwiseAnd"] = "&", ["op_BitwiseOr"] = "|", ["op_ExclusiveOr"] = "^",
        ["op_LeftShift"] = "<<", ["op_RightShift"] = ">>", ["op_UnsignedRightShift"] = ">>>",
        ["op_Equality"] = "==", ["op_Inequality"] = "!=", ["op_LessThan"] = "<", ["op_GreaterThan"] = ">",
        ["op_LessThanOrEqual"] = "<=", ["op_GreaterThanOrEqual"] = ">=",
        ["op_UnaryNegation"] = "-", ["op_UnaryPlus"] = "+", ["op_LogicalNot"] = "!", ["op_OnesComplement"] = "~",
        ["op_Increment"] = "++", ["op_Decrement"] = "--", ["op_True"] = "true", ["op_False"] = "false",
    };

    public static readonly HashSet<string> UnaryOperators =
        ["op_UnaryNegation", "op_UnaryPlus", "op_LogicalNot", "op_OnesComplement", "op_Increment", "op_Decrement", "op_True", "op_False"];

    public static bool HasAttr(ICustomAttributeProvider p, string name) =>
        p.HasCustomAttributes && p.CustomAttributes.Any(a => a.AttributeType.Name == name);

    /// Strips modreq/modopt wrappers; inMod reports a modreq(InAttribute) (`in` / `ref readonly`).
    public static TypeReference Peel(TypeReference t, out bool inMod)
    {
        inMod = false;
        while (t is IModifierType m)
        {
            if (m.ModifierType.FullName == "System.Runtime.InteropServices.InAttribute") inMod = true;
            t = m.ElementType;
        }
        return t;
    }

    public static string StripArity(string name)
    {
        int i = name.IndexOf('`');
        return i < 0 ? name : name[..i];
    }

    public static bool IsIdent(string s) => SyntaxFacts.IsValidIdentifier(s);

    public static string Ident(string s) => SyntaxFacts.GetKeywordKind(s) == SyntaxKind.None ? s : "@" + s;

    public static string Label(TypeDefinition d) => d.FullName.Replace('/', '.');

    public static bool IsExplicit(MethodDefinition m) => m.HasOverrides && m.IsPrivate;

    public static string KindOf(TypeDefinition d) =>
        d.IsInterface ? "interface" : d.IsEnum ? "enum" : d.IsValueType ? "struct"
        : d.BaseType?.FullName == "System.MulticastDelegate" ? "delegate" : "class";
}
