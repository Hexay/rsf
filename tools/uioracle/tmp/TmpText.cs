using System.Globalization;
using System.Text;

namespace UiOracle;

/// <summary>Seeded text strings: words, whitespace runs, Unicode samples and (from level 4) rich-text tags.</summary>
internal static class TmpText
{
    const string Letters = "etaoinshrdlucmfwypvbgkqjxzETAOINSHRDLUCMFWYPVBGKQJXZ";
    const string Kerned = "AVAWAToTeYoLTLYPAfifl";
    static readonly string[] Samples =
    [
        "é", "ü", "ñ", "Æ", "ß", "ø", "Привет", "мир", "日本語", "中文字", "한국어", "글자", "ＡＢ", "é", "ä́", "…", "—", "–", "“q”", "‘s’", "«g»", "→", "☃", "\U0001F600",
        "1,234.56", "3:45", "a-b", "x‐y", "x‑y", "re­sume", "a​b", "a b", "a⁠b", "(par)", "[br]", "end.", "wait...", "it's", "don’t", "50%", "#1", "$9", "a/b", "@me",
    ];
    static readonly string[] Blanks = [" ", " ", " ", " ", "  ", "   ", "\t", " \t ", "\n", "\n", "\n\n", " \n", "\n ", "\r\n", " ", "​", "\\n", "\\t", "\v", "　"];
    static readonly string[] Colors = ["red", "blue", "green", "yellow", "white", "black", "orange", "purple", "#f00", "#0f08", "#80ff00", "#11223344", "#ABCDEF", "lightblue", "grey", "#12"];
    static readonly string[] Units = ["", "", "px", "em", "%", "e", "p", " ", " x"];
    static readonly string[] Paired = ["b", "i", "u", "s", "sub", "sup", "nobr", "uppercase", "allcaps", "lowercase", "smallcaps", "mark", "strikethrough", "underline", "B", "I"];
    static readonly string[] Valued = ["size", "cspace", "mspace", "indent", "line-indent", "margin", "margin-left", "margin-right", "line-height", "voffset", "width", "scale"];
    static readonly string[] Broken = ["<", "<b", "<>", "</>", "<unknown>", "<size>", "<size=abc>", "<color=>", "< b>", "<b >", "</b>", "<i></i>", "<size=1e3>", "<color=#gg0000>", "<align=middle>", "<br/>", "<a>", "<12>"];

    public static string Word(Rng r, int max = 9)
    {
        var w = new char[r.Int(1, max)];
        for (int i = 0; i < w.Length; i++) w[i] = Letters[Math.Min(r.Int(0, Letters.Length - 1), r.Int(0, Letters.Length - 1))];
        return new string(w);
    }

    public static string Plain(Rng r, int words) => string.Join(" ", Enumerable.Range(0, words).Select(_ => Word(r)));

    /// One word-like piece; `level` 1 = ASCII letters only.
    static string Piece(Rng r, int level)
    {
        if (level < 2) return Word(r);
        return r.Int(0, 11) switch
        {
            0 => Samples[r.Int(0, Samples.Length - 1)],
            1 => Samples[r.Int(0, Samples.Length - 1)] + Word(r, 4),
            2 => Word(r, 30),
            3 => r.Int(0, 99999).ToString(CultureInfo.InvariantCulture),
            4 => Word(r, 5) + r.Pick(".", ",", "!", "?", ";", ":", "-", ")"),
            5 => Kerned.Substring(r.Int(0, Kerned.Length - 3), r.Int(2, 3)),
            _ => Word(r),
        };
    }

    static string Blank(Rng r, int level) => level < 2 ? " " : Blanks[r.Int(0, Blanks.Length - 1)];

    public static string Run(Rng r, int level, int words)
    {
        var s = new StringBuilder();
        if (level >= 2 && r.Chance(0.05)) s.Append(Blank(r, level));
        for (int i = 0; i < words; i++)
        {
            if (i > 0) s.Append(Blank(r, level));
            s.Append(Piece(r, level));
        }
        if (level >= 2 && r.Chance(0.08)) s.Append(Blank(r, level));
        return s.ToString();
    }

    static string Number(Rng r) =>
        r.Pick("0", "1", "2", "10", "20", "50", "100", "150", "200", "0.5", "1.5", "-5", "-20", "+10", "-0.25", "75", "12.5", "300", ".5", "5.", r.Int(-40, 160).ToString(CultureInfo.InvariantCulture));

    static string Value(Rng r) => Number(r) + r.Pick(Units);

    /// A tag opening and (maybe) its closing; a missing close is a case too.
    static (string, string) Tag(Rng r)
    {
        switch (r.Int(0, 18))
        {
            // Pairs whose second tag reads what the first one set.
            case 16: return ($"<size={Number(r)}><size={r.Pick("+", "-")}{r.Int(1, 30)}>", "</size></size>");
            case 17: return ($"<width={Value(r)}><margin={r.Int(1, 40)}%>", r.Chance(0.5) ? "</margin></width>" : "");
            case 18:
                string padding = $"padding={Number(r)},{Number(r)},{Number(r)},{Number(r)}";
                return (r.Pick($"<size={r.Int(8, 60)}><mark=#ffff0080 {padding}>", $"<mark {padding}>", $"<mark color=#00ff0040 {padding}>", $"<mark={r.Pick(Colors)} {padding}>"), "</mark>");
            case 0: case 1: case 2: case 3:
                string p = r.Pick(Paired);
                return (p == "mark" && r.Chance(0.6) ? $"<mark={r.Pick(Colors)}>" : $"<{p}>", $"</{p}>");
            case 4: case 5: case 6:
                string v = r.Pick(Valued);
                return ($"<{v}={Value(r)}>", $"</{v}>");
            case 7: return ($"<color={r.Pick(Colors)}>", "</color>");
            case 8: return (r.Chance(0.5) ? $"<{r.Pick(Colors)}>" : $"<alpha={r.Pick("#80", "#FF", "#00", "#3", "#c0")}>", r.Chance(0.5) ? "</color>" : "");
            case 9: return ($"<align={r.Pick("left", "center", "right", "justified", "flush", "\"center\"", "Right")}>", "</align>");
            case 10: return ($"<link={r.Pick("\"id1\"", "id2", "\"a b\"", "")}>", "</link>");
            case 11: return ($"<{r.Pick("pos", "space")}={Value(r)}>", "");
            case 12: return ($"<font-weight={r.Pick("400", "700", "100", "900", "550")}>", "</font-weight>");
            case 13: return (r.Pick("<br>", "<nbsp>", "<zwsp>", "<shy>", "<zwj>", "<cr>", "<page>", "<BR>"), "");
            case 14: return ("<noparse>", r.Chance(0.8) ? "</noparse>" : "");
            default: return (r.Pick(Broken), "");
        }
    }

    /// Text with tags wrapped around word runs, nested up to `depth`.
    public static string Rich(Rng r, int level, int words, int depth = 0)
    {
        var s = new StringBuilder();
        int left = words;
        while (left > 0)
        {
            int n = r.Int(1, Math.Min(left, 4));
            left -= n;
            if (s.Length > 0) s.Append(Blank(r, level));
            if (r.Chance(0.55))
            {
                var (open, close) = Tag(r);
                s.Append(open);
                s.Append(depth < 2 && r.Chance(0.3) ? Rich(r, level, n, depth + 1) : Run(r, level, n));
                if (r.Chance(0.9)) s.Append(close);
            }
            else s.Append(Run(r, level, n));
        }
        return s.ToString();
    }
}
