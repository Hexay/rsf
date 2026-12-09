using System.Reflection.Metadata.Ecma335;
using ICSharpCode.Decompiler;
using ICSharpCode.Decompiler.CSharp;
using ICSharpCode.Decompiler.CSharp.OutputVisitor;
using ICSharpCode.Decompiler.DebugInfo;

namespace Rsre.StepTrace;

/// <summary>A method's decompiled text and its sequence points: IL offset → C# line (1-based, of that text).</summary>
internal sealed class StepLines
{
    private readonly List<SequencePoint> _points;
    public string[] Text { get; }

    private StepLines(string text, List<SequencePoint> points)
    {
        Text = text.Split('\n');
        _points = points;
    }

    /// <summary>Decompiles method <paramref name="token"/> of <paramref name="dll"/> the way a PDB writer does, so the points carry lines.</summary>
    public static StepLines Of(CSharpDecompiler decompiler, int token)
    {
        var tree = decompiler.Decompile(MetadataTokens.EntityHandle(token));
        var w = new StringWriter();
        var tokens = TokenWriter.WrapInWriterThatSetsLocationsInAST(new TextWriterTokenWriter(w));
        tree.AcceptVisitor(new CSharpOutputVisitor(tokens, Settings.CSharpFormattingOptions));
        var points = decompiler.CreateSequencePoints(tree)
            .Where(kv => kv.Key.Method is { } im && MetadataTokens.GetToken(im.MetadataToken) == token)
            .SelectMany(kv => kv.Value)
            .Where(p => !p.IsHidden)
            .OrderBy(p => p.Offset)
            .ToList();
        return new StepLines(w.ToString(), points);
    }

    private static readonly DecompilerSettings Settings = new() { ThrowOnAssemblyResolveErrors = false };

    public static CSharpDecompiler DecompilerFor(string dll) => new(dll, Settings);

    /// <summary>The line of the store at IL offset <paramref name="offset"/>; 0 when none.</summary>
    public int LineAt(int offset)
    {
        // ILSpy credits a statement's final setter call to the next point: map by the value's last instruction
        var at = Math.Max(0, offset - 1);
        var p = _points.LastOrDefault(p => p.Offset <= at);
        return p?.StartLine ?? 0;
    }

    public string LineText(int line) => line >= 1 && line <= Text.Length ? Text[line - 1].Trim() : "";
}
