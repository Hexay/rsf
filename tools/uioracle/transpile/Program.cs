// A mechanical C# -> Rust first draft of one decompiled method (syntax only, no semantic model):
// usage: uitranspile <file.cs> <Method>...   Measured against the hand port in research/client/exp-ui-transpile.md.
using System.Text;
using System.Text.RegularExpressions;
using Microsoft.CodeAnalysis;
using Microsoft.CodeAnalysis.CSharp;
using Microsoft.CodeAnalysis.CSharp.Syntax;

var root = CSharpSyntaxTree.ParseText(File.ReadAllText(args[0])).GetRoot();
foreach (var name in args.Skip(1))
{
    foreach (var m in root.DescendantNodes().OfType<MethodDeclarationSyntax>().Where(m => m.Identifier.Text == name))
        Console.WriteLine(new Draft().Function(m.Identifier.Text, m.ParameterList, m.ReturnType, m.Body!));
    foreach (var f in root.DescendantNodes().OfType<LocalFunctionStatementSyntax>().Where(f => f.Identifier.Text == name))
        Console.WriteLine(new Draft().Function(f.Identifier.Text, f.ParameterList, f.ReturnType, f.Body!));
}

internal sealed partial class Draft
{
    readonly StringBuilder _o = new();
    int _depth;

    [GeneratedRegex("(?<=[a-z0-9])(?=[A-Z])")]
    private static partial Regex Hump();

    static string Snake(string id) => Hump().Replace(id, "_").ToLowerInvariant();

    static string Type(TypeSyntax t) => t.ToString() switch
    {
        "float" => "f32", "int" => "i32", "bool" => "bool", "void" => "()", "Vector2" => "Vec2",
        var other => other,
    };

    void Line(string s) => _o.Append(' ', _depth * 4).AppendLine(s);

    public string Function(string name, ParameterListSyntax ps, TypeSyntax ret, BlockSyntax body)
    {
        var parameters = string.Join(", ", ps.Parameters.Select(p => $"{Snake(p.Identifier.Text)}: {(p.Modifiers.Any(SyntaxKind.RefKeyword) ? "&mut " : "")}{Type(p.Type!)}"));
        Line($"fn {Snake(name)}({parameters}){(Type(ret) == "()" ? "" : " -> " + Type(ret))} {{");
        Body(body);
        Line("}");
        return _o.ToString();
    }

    void Body(StatementSyntax s)
    {
        _depth++;
        if (s is BlockSyntax b) foreach (var x in b.Statements) Statement(x);
        else Statement(s);
        _depth--;
    }

    void Statement(StatementSyntax s)
    {
        switch (s)
        {
            case LocalDeclarationStatementSyntax d:
                foreach (var v in d.Declaration.Variables)
                {
                    bool isRef = d.Declaration.Type is RefTypeSyntax;
                    var type = d.Declaration.Type.IsVar || isRef ? "" : ": " + Type(d.Declaration.Type);
                    Line(v.Initializer is null ? $"let mut {Snake(v.Identifier.Text)}{type};" : $"let mut {Snake(v.Identifier.Text)}{type} = {Expr(v.Initializer.Value)};{(isRef ? " // TODO: ref local" : "")}");
                }
                break;
            case ExpressionStatementSyntax e:
                Line(e.Expression switch
                {
                    PostfixUnaryExpressionSyntax { RawKind: (int)SyntaxKind.PostIncrementExpression } p => $"{Expr(p.Operand)} += 1;",
                    PostfixUnaryExpressionSyntax { RawKind: (int)SyntaxKind.PostDecrementExpression } p => $"{Expr(p.Operand)} -= 1;",
                    var x => Expr(x) + ";",
                });
                break;
            case IfStatementSyntax i:
                Line($"if {Expr(i.Condition)} {{");
                Body(i.Statement);
                for (var e = i.Else; e is not null; e = (e.Statement as IfStatementSyntax)?.Else)
                {
                    Line(e.Statement is IfStatementSyntax ei ? $"}} else if {Expr(ei.Condition)} {{" : "} else {");
                    Body(e.Statement is IfStatementSyntax ei2 ? ei2.Statement : e.Statement);
                }
                Line("}");
                break;
            case WhileStatementSyntax w:
                Line($"while {Expr(w.Condition)} {{");
                Body(w.Statement);
                Line("}");
                break;
            case ForStatementSyntax f:
                if (f.Declaration is not null) Statement(SyntaxFactory.LocalDeclarationStatement(f.Declaration));
                Line($"while {Expr(f.Condition!)} {{");
                Body(f.Statement);
                _depth++;
                foreach (var inc in f.Incrementors) Statement(SyntaxFactory.ExpressionStatement(inc));
                _depth--;
                Line("}");
                break;
            case ForEachStatementSyntax fe:
                Line($"for {Snake(fe.Identifier.Text)} in {Expr(fe.Expression)} {{");
                Body(fe.Statement);
                Line("}");
                break;
            case ReturnStatementSyntax r:
                Line(r.Expression is null ? "return;" : $"return {Expr(r.Expression)};");
                break;
            case SwitchStatementSyntax sw:
                Line($"match {Expr(sw.Expression)} {{");
                _depth++;
                foreach (var section in sw.Sections)
                {
                    Line(string.Join(" | ", section.Labels.Select(l => l is CaseSwitchLabelSyntax c ? Expr(c.Value).Replace(".", "::") : "_")) + " => {");
                    _depth++;
                    foreach (var x in section.Statements) Statement(x);
                    _depth--;
                    Line("}");
                }
                _depth--;
                Line("}");
                break;
            case ThrowStatementSyntax t:
                Line($"panic!(\"{t.Expression?.ToString().Replace("\"", "'")}\");");
                break;
            case BlockSyntax b:
                foreach (var x in b.Statements) Statement(x);
                break;
            case LocalFunctionStatementSyntax lf:
                Line($"// TODO: local fn {lf.Identifier.Text} (captures the enclosing locals)");
                break;
            default:
                Line($"// TODO: {s.Kind()}: {s.ToString().Split('\n')[0].Trim()}");
                break;
        }
    }

    string Expr(ExpressionSyntax e) => e switch
    {
        LiteralExpressionSyntax l => l.Token.Value switch
        {
            float f => f == MathF.Truncate(f) ? $"{f:0.0}" : f.ToString("R"),
            bool b => b ? "true" : "false",
            _ => l.Token.Text,
        },
        IdentifierNameSyntax id => Snake(id.Identifier.Text),
        ParenthesizedExpressionSyntax p => p.Expression is ConditionalExpressionSyntax ? Expr(p.Expression) : $"({Expr(p.Expression)})",
        MemberAccessExpressionSyntax m => m.ToString() switch
        {
            "float.PositiveInfinity" => "f32::INFINITY",
            "float.Epsilon" => "mathf::EPSILON",
            _ when m.Expression.ToString() is "Mathf" or "FlexElementBase" => (m.Expression.ToString() == "Mathf" ? "mathf::" : "") + Snake(m.Name.Identifier.Text),
            _ when char.IsUpper(m.Expression.ToString()[0]) && m.Expression is IdentifierNameSyntax && m.Expression.ToString().StartsWith("Flex") => $"{m.Expression}::{m.Name}",
            _ => $"{Expr(m.Expression)}.{Snake(m.Name.Identifier.Text)}",
        },
        // The decompile prints IL `neg` as `0f - x`; only the IL says which one it was.
        BinaryExpressionSyntax { Left: LiteralExpressionSyntax { Token.Value: 0f } } b when b.IsKind(SyntaxKind.SubtractExpression) => $"-{Expr(b.Right)} /* neg? uioracle il */",
        BinaryExpressionSyntax b => $"{Expr(b.Left)} {b.OperatorToken.Text} {Expr(b.Right)}",
        PrefixUnaryExpressionSyntax u => u.OperatorToken.Text + Expr(u.Operand),
        ConditionalExpressionSyntax c => $"if {Expr(c.Condition)} {{ {Expr(c.WhenTrue)} }} else {{ {Expr(c.WhenFalse)} }}",
        CastExpressionSyntax c => Type(c.Type) switch
        {
            "f32" => $"{Expr(c.Expression)} as f32",
            "i32" => $"cast::f32_i32({Expr(c.Expression)})",
            var t => $"/* ({t}) */ {Expr(c.Expression)}",
        },
        AssignmentExpressionSyntax a => $"{Expr(a.Left)} {a.OperatorToken.Text} {Expr(a.Right)}",
        InvocationExpressionSyntax i => $"{Expr(i.Expression)}({string.Join(", ", i.ArgumentList.Arguments.Select(Arg))})",
        ObjectCreationExpressionSyntax o => $"{Type(o.Type)}::new({string.Join(", ", o.ArgumentList!.Arguments.Select(Arg))})",
        ElementAccessExpressionSyntax x => $"{Expr(x.Expression)}[{Expr(x.ArgumentList.Arguments[0].Expression)}]",
        RefExpressionSyntax r => "&mut " + Expr(r.Expression),
        BaseExpressionSyntax or ThisExpressionSyntax => "self",
        _ => $"/* TODO {e.Kind()} */ {e}",
    };

    string Arg(ArgumentSyntax a) => a.RefKindKeyword.Text switch
    {
        "out" => "/* out */ " + (a.Expression is DeclarationExpressionSyntax d ? Snake(d.Designation.ToString()) : Expr(a.Expression)),
        "ref" => "&mut " + Expr(a.Expression),
        _ => Expr(a.Expression),
    };
}
