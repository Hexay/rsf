using System.Text;
using Microsoft.CodeAnalysis;

namespace StandinGen;

/// Source span of an item; Parent indexes the enclosing type's span (spans nest, sorted by Start).
readonly record struct Span(int Start, int End, Item Item, int Parent);

/// One generated .cs file: a run of top-level types of one namespace, re-rendered after drops.
sealed class SourceFile
{
    const int ChunkBytes = 1_500_000;

    public required string Name;
    public required string Namespace;
    public readonly List<TypeUnit> Units = [];
    public Span[] Spans = [];
    public string Text = "";
    public SyntaxTree? Tree;

    public static List<SourceFile> Split(IEnumerable<TypeUnit> top)
    {
        var files = new List<SourceFile>();
        foreach (var g in top.GroupBy(u => u.Def.Namespace).OrderBy(g => g.Key, StringComparer.Ordinal))
        {
            SourceFile? cur = null;
            long size = 0;
            foreach (var u in g)
            {
                if (cur == null || size > ChunkBytes)
                {
                    var stem = g.Key.Length == 0 ? "_global" : g.Key;
                    cur = new SourceFile { Name = $"{stem}.{files.Count(f => f.Namespace == g.Key)}.cs", Namespace = g.Key };
                    files.Add(cur);
                    size = 0;
                }
                cur.Units.Add(u);
                size += Estimate(u);
            }
        }
        return files;
    }

    static long Estimate(TypeUnit u) => 200 + u.Members.Sum(m => (long)m.Text.Length + 1) + u.Nested.Sum(Estimate);

    public void Render()
    {
        var sb = new StringBuilder();
        var spans = new List<Span>();
        if (Namespace.Length > 0) sb.Append("namespace ").Append(string.Join('.', Namespace.Split('.').Select(Meta.Ident))).Append(" {\n");
        foreach (var u in Units) if (!u.Dropped) RenderUnit(u, sb, spans, -1);
        if (Namespace.Length > 0) sb.Append("}\n");
        Text = sb.ToString();
        Spans = [.. spans];
    }

    static void RenderUnit(TypeUnit u, StringBuilder sb, List<Span> spans, int parent)
    {
        int idx = spans.Count, start = sb.Length;
        spans.Add(default);
        if (u.Kind == "delegate") sb.Append(u.DelegateText).Append('\n');
        else
        {
            sb.Append(u.Header());
            bool first = true;
            foreach (var b in u.Bases)
            {
                if (b.Dropped != null) continue;
                sb.Append(first ? " : " : ", ");
                first = false;
                int s = sb.Length;
                sb.Append(b.Text);
                spans.Add(new Span(s, sb.Length, b, idx));
            }
            sb.Append(u.Constraints).Append(" {\n");
            foreach (var m in u.Members)
            {
                if (m.Dropped != null || m.Status == "impl") continue;
                int s = sb.Length;
                sb.Append(m.MemberKind is "ctor" or "chain"
                    ? m.Text.Replace("\u0001", u.BaseCall(true)).Replace("\u0002", u.BaseCall(false))
                    : m.Text);
                spans.Add(new Span(s, sb.Length, m, idx));
                sb.Append('\n');
            }
            foreach (var n in u.Nested) if (n.Self.Dropped == null) RenderUnit(n, sb, spans, idx);
            sb.Append("}\n");
        }
        spans[idx] = new Span(start, sb.Length, u.Self, parent);
    }

    /// The innermost item whose span contains pos.
    public Item? Find(int pos)
    {
        int lo = 0, hi = Spans.Length - 1, c = -1;
        while (lo <= hi)
        {
            int mid = (lo + hi) / 2;
            if (Spans[mid].Start <= pos) { c = mid; lo = mid + 1; } else hi = mid - 1;
        }
        for (; c >= 0; c = Spans[c].Parent)
            if (pos <= Spans[c].End) return Spans[c].Item;
        return null;
    }
}
