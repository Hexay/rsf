using System.Text.Json.Nodes;

namespace UiOracle;

/// <summary>
/// Seeded text scenarios. `--level` widens the feature set slice by slice (docs/client/UI-PORT.md § TextMeshPro):
/// 1 plain words, 2 whitespace / Unicode / spacing / wrapping, 3 alignment and font style, 4 rich-text tags,
/// 5 overflow modes and visibility limits, 6 auto-size, 7 preferred-value queries and uv mapping.
/// </summary>
internal static class TmpGen
{
    const uint Kern = 0x6b65726e, Mark = 0x6d61726b, Mkmk = 0x6d6b6d6b;

    /// A tracked file's cap: a character costs ~700 bytes of records.
    static int MaxWords = 40;

    public static int Run(Args args)
    {
        ulong seed = ulong.Parse(args.Value("--seed") ?? "1");
        int count = int.Parse(args.Value("--count") ?? "100");
        int level = int.Parse(args.Value("--level") ?? "9");
        string[] fonts = (args.Value("--font") ?? "synth-1").Split(',');
        MaxWords = int.Parse(args.Value("--max-words") ?? "40");
        using var o = args.Value("--out") is { } path ? new StreamWriter(path) { NewLine = "\n" } : new StreamWriter(Console.OpenStandardOutput()) { NewLine = "\n" };
        for (int i = 0; i < count; i++)
        {
            var r = new Rng(seed * 1_000_003UL + (ulong)i);
            // A scenario's own level, so every slice keeps its share of a mixed file.
            int own = level <= 1 ? 1 : r.Int(1, level);
            var scenario = Scenario(r, $"gen-{(args.Flag("--rust") ? "rust" : "")}text:{seed}:{i}", fonts, own);
            o.WriteLine((args.Flag("--rust") ? RustTextKind.Scenario(r, scenario) : scenario).ToJsonString());
        }
        return 0;
    }

    static float Size(Rng r) => r.Pick(36f, 24f, 14f, 18f, 12f, 48f, 72f, 9.5f, (float)Math.Round(4 + r.Unit() * 90, 1));

    static JsonNode F(float v) => Floats.Encode(v);

    static float Spacing(Rng r) => r.Pick(0f, 0f, 1f, 5f, -2f, 10f, 25f, -10f, 50f, (float)Math.Round(r.Unit() * 60 - 20, 2));

    static JsonObject Scenario(Rng r, string src, string[] fonts, int level)
    {
        int words = Math.Min(MaxWords, level < 2 ? r.Int(1, 4) : r.Pick(1, 2, 3, 5, 8, 12, 20, r.Int(0, 40)));
        var f = new JsonObject { ["m_fontSize"] = F(Size(r)) };
        var features = new JsonArray();
        if (r.Chance(0.8)) features.Add(Kern);
        if (r.Chance(0.6)) features.Add(Mark);
        if (r.Chance(0.6)) features.Add(Mkmk);
        f["m_ActiveFontFeatures"] = features;
        if (level >= 2) Layout(r, f);
        if (level >= 3) Style(r, f);
        if (level >= 4 && r.Chance(0.1)) f["m_isRichText"] = false;
        if (level >= 5) Overflow(r, f);
        if (level >= 6 && r.Chance(0.5)) AutoSize(r, f);
        if (level >= 7) Mapping(r, f);
        var pre = new JsonObject
        {
            ["font"] = r.Pick(fonts),
            ["text"] = level >= 4 ? TmpText.Rich(r, level, words) : TmpText.Run(r, level, words),
            ["rect"] = Floats.Pair(r.Pick(200f, 400f, 100f, 640f, 60f, (float)r.Int(1, 900)), r.Pick(50f, 100f, 200f, 30f, (float)r.Int(1, 400))),
            ["f"] = f,
        };
        if (level >= 2 && r.Chance(0.3))
        {
            pre["settings"] = new JsonObject
            {
                ["leading"] = new JsonArray("([{«“‘〈《「『【（［｛$".Select(c => (JsonNode)(int)c).ToArray()),
                ["following"] = new JsonArray(")]}»”’〉》」』】）］｝!%,.:;?、。！，：；？…".Select(c => (JsonNode)(int)c).ToArray()),
                ["m_UseModernHangulLineBreakingRules"] = r.Chance(0.5),
            };
        }
        else if (level >= 2 && r.Chance(0.2)) pre["settings"] = new JsonObject { ["m_missingGlyphCharacter"] = r.Pick(63, 9633, 95, 0x2603) };
        if (level >= 2 && r.Chance(0.2)) pre["pivot"] = Floats.Pair(r.Pick(0f, 0.5f, 1f, 0.3f), r.Pick(0f, 0.5f, 1f, 0.7f));
        if (level >= 7)
        {
            var queries = new JsonArray();
            for (int q = r.Int(0, 3); q > 0; q--) queries.Add(Floats.Pair(r.Pick(0f, 50f, 120f, 300f, 1000f, (float)r.Int(1, 700)), r.Pick(0f, 20f, 80f, 400f, (float)r.Int(1, 300))));
            pre["pref"] = queries;
        }
        return new JsonObject { ["fn"] = "TMP_Text.GenerateTextMesh", ["src"] = src, ["pre"] = pre };
    }

    static void Layout(Rng r, JsonObject f)
    {
        f["m_TextWrappingMode"] = r.Pick(1, 1, 1, 0, 2, 3);
        if (r.Chance(0.3)) f["m_characterSpacing"] = F(Spacing(r));
        if (r.Chance(0.3)) f["m_wordSpacing"] = F(Spacing(r));
        if (r.Chance(0.3)) f["m_lineSpacing"] = F(Spacing(r));
        if (r.Chance(0.3)) f["m_paragraphSpacing"] = F(Spacing(r));
        if (r.Chance(0.25))
        {
            f["m_margin"] = new JsonObject
            {
                ["x"] = F(r.Pick(0f, 5f, 20f, -10f, (float)r.Int(0, 80))), ["y"] = F(r.Pick(0f, 5f, 20f, -10f, (float)r.Int(0, 40))),
                ["z"] = F(r.Pick(0f, 5f, 20f, -10f, (float)r.Int(0, 80))), ["w"] = F(r.Pick(0f, 5f, 20f, -10f, (float)r.Int(0, 40))),
            };
        }
        if (r.Chance(0.1)) f["m_parseCtrlCharacters"] = false;
        if (r.Chance(0.15)) f["m_enableExtraPadding"] = true;
        if (r.Chance(0.1)) f["m_characterHorizontalScale"] = F(r.Pick(0.5f, 1.5f, 0.8f, 2f));
    }

    static void Style(Rng r, JsonObject f)
    {
        f["m_HorizontalAlignment"] = r.Pick(1, 1, 2, 4, 8, 16, 32);
        f["m_VerticalAlignment"] = r.Pick(0x100, 0x100, 0x200, 0x400, 0x800, 0x1000, 0x2000);
        if (r.Chance(0.35)) f["m_fontStyle"] = r.Pick(1, 2, 4, 8, 0x10, 0x20, 0x40, 0x80, 0x100, 0x200, 3, 5, 0x44, 0x12, r.Int(0, 0x3ff));
        if (r.Chance(0.15)) f["m_fontWeight"] = r.Pick(400, 700, 100, 900, 500);
        if (r.Chance(0.2)) f["m_wordWrappingRatios"] = F(r.Pick(0f, 1f, 0.4f, 0.75f));
        if (r.Chance(0.3))
        {
            var c = new JsonObject { ["r"] = r.Int(0, 255), ["g"] = r.Int(0, 255), ["b"] = r.Int(0, 255), ["a"] = r.Pick(255, 255, 128, 0, r.Int(0, 255)) };
            f["m_fontColor32"] = c;
            f["m_fontColor"] = new JsonObject { ["r"] = F((int)c["r"]! / 255f), ["g"] = F((int)c["g"]! / 255f), ["b"] = F((int)c["b"]! / 255f), ["a"] = F((int)c["a"]! / 255f) };
        }
        if (r.Chance(0.1)) f["m_overrideHtmlColors"] = true;
    }

    static void Overflow(Rng r, JsonObject f)
    {
        f["m_overflowMode"] = r.Pick(0, 0, 1, 1, 3, 3, 5, 2, 4);
        if (r.Chance(0.2)) f["m_pageToDisplay"] = r.Int(0, 4);
        if (r.Chance(0.15)) f["m_maxVisibleCharacters"] = r.Int(0, 30);
        if (r.Chance(0.1)) f["m_maxVisibleWords"] = r.Int(0, 8);
        if (r.Chance(0.1)) f["m_maxVisibleLines"] = r.Int(0, 4);
        if (r.Chance(0.1)) f["m_firstVisibleCharacter"] = r.Int(0, 10);
        if (r.Chance(0.1)) f["m_useMaxVisibleDescender"] = false;
    }

    static void AutoSize(Rng r, JsonObject f)
    {
        float min = r.Pick(6f, 10f, 18f, 1f, (float)r.Int(1, 40));
        f["m_enableAutoSizing"] = true;
        f["m_fontSizeBase"] = F(Size(r));
        f["m_fontSizeMin"] = F(min);
        f["m_fontSizeMax"] = F(min + r.Pick(0f, 10f, 30f, 60f, 100f, (float)r.Int(0, 80)));
        if (r.Chance(0.4)) f["m_charWidthMaxAdj"] = F(r.Pick(10f, 25f, 50f, 5f));
        if (r.Chance(0.4)) f["m_lineSpacingMax"] = F(r.Pick(-10f, -25f, -50f, -5f));
    }

    static void Mapping(Rng r, JsonObject f)
    {
        if (r.Chance(0.3)) f["m_horizontalMapping"] = r.Int(0, 3);
        if (r.Chance(0.3)) f["m_verticalMapping"] = r.Int(0, 2);
        if (r.Chance(0.15)) f["m_uvLineOffset"] = F(r.Pick(0.25f, 0.5f, 1f));
        if (r.Chance(0.1)) f["m_geometrySortingOrder"] = 1;
    }
}
