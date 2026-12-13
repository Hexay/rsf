using System.Text.Json.Nodes;

namespace UiOracle;

/// <summary>
/// A made-up font table in the shape of a dumped TMP_FontAsset (field names = the class's serialized
/// names): every number is ours, so the file can be tracked and the vectors replayed without an install.
/// </summary>
internal static class TmpSynth
{
    public static int Run(Args args)
    {
        ulong seed = ulong.Parse(args.Value("--seed") ?? "1");
        string stem = "synth-" + seed;
        var font = Font(new Rng(seed * 7_919UL), stem, args.Value("--fallback"), seed % 2 == 0);
        if (seed > 2)
        {
            // What synth-1 and the client's fonts leave equal or zero: script sizes, the padding terms of the material.
            var face = font["m_FaceInfo"]!;
            (face["m_SuperscriptSize"], face["m_SubscriptSize"]) = (F(0.45), F(0.6));
            var floats = font["m_Material"]!["floats"]!;
            (floats["_FaceDilate"], floats["_OutlineWidth"], floats["_OutlineSoftness"]) = (F(0.2), F(0.1), F(0.05));
        }
        File.WriteAllText(args.Value("--out") ?? throw new ArgumentException("--out <font.json>"), font.ToJsonString() + "\n");
        return 0;
    }

    static JsonNode F(double v) => Floats.Encode((float)v);

    /// Hundredths, like a baked SDF font's metrics.
    static double Q(Rng r, double lo, double hi) => Math.Round((lo + r.Unit() * (hi - lo)) * 100) / 100;

    static IEnumerable<int> Unicodes(bool sparse)
    {
        for (int c = 32; c <= 126; c++)
            if (!sparse || c % 3 != 0 || c == 32 || c == 45 || c == 95) yield return c;
        if (sparse)
        {
            // What the primary lacks: every third ASCII char comes from here when this is its fallback.
            foreach (int c in new[] { 0x3A9, 0x3B1, 0x3B2, 0x2603, 0x4E09, 0x4E0A }) yield return c;
            yield break;
        }
        foreach (int c in new[] { 160, 161, 169, 171, 173, 187, 191, 196, 201, 214, 220, 223, 224, 228, 233, 241, 246, 252 }) yield return c;
        foreach (int c in new[] { 0x300, 0x301, 0x302, 0x308 }) yield return c;
        foreach (int c in new[] { 0x410, 0x411, 0x412, 0x430, 0x431, 0x432 }) yield return c;
        foreach (int c in new[] { 0x2010, 0x2011, 0x2013, 0x2014, 0x2018, 0x2019, 0x201C, 0x201D, 0x2022, 0x2026, 0x20AC, 0x25A1 }) yield return c;
        foreach (int c in new[] { 0x3001, 0x3002, 0x300C, 0x300D, 0x3042, 0x3044, 0x30A2, 0x30A4, 0x4E00, 0x4E01, 0x4E03, 0x4E07, 0xAC00, 0xAC01, 0xFF01, 0xFF08, 0xFF09 }) yield return c;
    }

    static JsonObject Font(Rng r, string stem, string? fallback, bool sparse)
    {
        var glyphs = new JsonArray();
        var chars = new JsonArray();
        var ids = new List<int>();
        int x = 10, y = 10;
        foreach (int c in Unicodes(sparse))
        {
            int id = ids.Count + 1 + (sparse ? 400 : 0);
            ids.Add(id);
            bool space = c is 32 or 160;
            bool mark = c is >= 0x300 and < 0x370;
            bool wide = c >= 0x3000;
            double w = space ? 0 : wide ? Q(r, 60, 84) : Q(r, 8, 62);
            double h = space ? 0 : wide ? Q(r, 60, 84) : c is >= 97 and <= 122 ? Q(r, 40, 66) : Q(r, 8, 88);
            double by = space ? 0 : c is 103 or 106 or 112 or 113 or 121 ? Q(r, 30, 48) : Math.Min(Q(r, 20, 84), 84);
            double adv = mark ? 0 : space ? Q(r, 18, 26) : w + Q(r, 1, 9);
            int rw = (int)Math.Ceiling(w), rh = (int)Math.Ceiling(h);
            if (x + rw + 20 > 1024)
            {
                x = 10;
                y += 110;
            }
            glyphs.Add(new JsonObject
            {
                ["m_Index"] = id,
                ["m_Metrics"] = new JsonObject { ["m_Width"] = F(w), ["m_Height"] = F(h), ["m_HorizontalBearingX"] = F(mark ? Q(r, -40, -8) : Q(r, -2, 6)), ["m_HorizontalBearingY"] = F(by), ["m_HorizontalAdvance"] = F(adv) },
                ["m_GlyphRect"] = new JsonObject { ["m_X"] = x, ["m_Y"] = y, ["m_Width"] = rw, ["m_Height"] = rh },
                ["m_Scale"] = F(r.Chance(0.05) ? 0.9 : 1.0),
                ["m_AtlasIndex"] = 0,
            });
            chars.Add(new JsonObject { ["m_ElementType"] = 1, ["m_Unicode"] = c, ["m_GlyphIndex"] = id, ["m_Scale"] = F(1.0) });
            x += rw + 20;
        }
        var pairs = new JsonArray();
        var seen = new HashSet<(int, int)>();
        for (int i = 0; i < 260; i++)
        {
            int a = ids[r.Int(0, Math.Min(ids.Count, 95) - 1)], b = ids[r.Int(0, Math.Min(ids.Count, 95) - 1)];
            if (!seen.Add((a, b))) continue;
            pairs.Add(new JsonObject
            {
                ["m_FirstAdjustmentRecord"] = Adjustment(a, r.Chance(0.15) ? Q(r, -3, 3) : 0, r.Chance(0.05) ? Q(r, -2, 2) : 0, Q(r, -9, 3)),
                ["m_SecondAdjustmentRecord"] = Adjustment(b, r.Chance(0.1) ? Q(r, -3, 3) : 0, r.Chance(0.05) ? Q(r, -2, 2) : 0, r.Chance(0.1) ? Q(r, -3, 2) : 0),
                ["m_FeatureLookupFlags"] = r.Chance(0.1) ? 512 : 0,
            });
        }
        var weights = new JsonArray();
        for (int i = 0; i < 10; i++) weights.Add(new JsonObject { ["regularTypeface"] = null, ["italicTypeface"] = null });
        double descent = -Q(r, 18, 26), ascent = Q(r, 80, 90);
        return new JsonObject
        {
            ["name"] = stem,
            ["stem"] = stem,
            ["m_Version"] = "1.1.0",
            ["m_FaceInfo"] = new JsonObject
            {
                ["m_FaceIndex"] = 0, ["m_FamilyName"] = "Synth", ["m_StyleName"] = "Regular", ["m_PointSize"] = 90, ["m_Scale"] = F(1), ["m_UnitsPerEM"] = 2048,
                ["m_LineHeight"] = F(ascent - descent + Q(r, 0, 8)), ["m_AscentLine"] = F(ascent), ["m_CapLine"] = F(Q(r, 60, 68)), ["m_MeanLine"] = F(Q(r, 42, 50)),
                ["m_Baseline"] = F(0), ["m_DescentLine"] = F(descent), ["m_SuperscriptOffset"] = F(ascent), ["m_SuperscriptSize"] = F(0.5),
                ["m_SubscriptOffset"] = F(descent), ["m_SubscriptSize"] = F(0.5), ["m_UnderlineOffset"] = F(-Q(r, 7, 12)), ["m_UnderlineThickness"] = F(Q(r, 3, 6)),
                ["m_StrikethroughOffset"] = F(Q(r, 16, 22)), ["m_StrikethroughThickness"] = F(Q(r, 3, 6)), ["m_TabWidth"] = F(Q(r, 18, 26)),
            },
            ["m_Material"] = Material(stem + " Material", 9),
            ["m_AtlasPopulationMode"] = 0,
            ["m_GlyphTable"] = glyphs,
            ["m_CharacterTable"] = chars,
            ["m_AtlasTextures"] = new JsonArray { new JsonObject { ["width"] = 1024, ["height"] = 1024 } },
            ["m_AtlasWidth"] = 1024,
            ["m_AtlasHeight"] = 1024,
            ["m_AtlasPadding"] = 9,
            ["m_AtlasRenderMode"] = 4165,
            ["m_FontFeatureTable"] = new JsonObject { ["m_GlyphPairAdjustmentRecords"] = pairs },
            ["m_FallbackFontAssetTable"] = fallback is null ? new JsonArray() : new JsonArray { fallback },
            ["m_FontWeightTable"] = weights,
            ["normalStyle"] = F(0), ["normalSpacingOffset"] = F(0), ["boldStyle"] = F(0.75), ["boldSpacing"] = F(7), ["italicStyle"] = 35, ["tabSize"] = 10,
        };
    }

    static JsonObject Adjustment(int glyph, double xPlacement, double yPlacement, double xAdvance) => new()
    {
        ["m_GlyphIndex"] = glyph,
        ["m_GlyphValueRecord"] = new JsonObject { ["m_XPlacement"] = F(xPlacement), ["m_YPlacement"] = F(yPlacement), ["m_XAdvance"] = F(xAdvance), ["m_YAdvance"] = F(0) },
    };

    /// The property set of TMP's distance-field shader at its defaults.
    static JsonObject Material(string name, int padding) => new()
    {
        ["name"] = name,
        ["shader"] = "TextMeshPro/Distance Field",
        ["floats"] = new JsonObject
        {
            ["_GradientScale"] = F(padding + 1), ["_FaceDilate"] = F(0), ["_OutlineWidth"] = F(0), ["_OutlineSoftness"] = F(0), ["_WeightNormal"] = F(0), ["_WeightBold"] = F(0.75),
            ["_ScaleRatioA"] = F(1), ["_ScaleRatioB"] = F(1), ["_ScaleRatioC"] = F(1), ["_GlowOffset"] = F(0), ["_GlowOuter"] = F(0.05), ["_GlowInner"] = F(0.05), ["_GlowPower"] = F(0.75),
            ["_UnderlayOffsetX"] = F(0), ["_UnderlayOffsetY"] = F(0), ["_UnderlayDilate"] = F(0), ["_UnderlaySoftness"] = F(0), ["_TextureWidth"] = F(1024), ["_TextureHeight"] = F(1024),
            ["_Sharpness"] = F(0), ["_PerspectiveFilter"] = F(0.875), ["_ScaleX"] = F(1), ["_ScaleY"] = F(1), ["_VertexOffsetX"] = F(0), ["_VertexOffsetY"] = F(0),
            ["_MaskSoftnessX"] = F(0), ["_MaskSoftnessY"] = F(0), ["_Stencil"] = F(0), ["_StencilComp"] = F(8), ["_CullMode"] = F(0), ["_ColorMask"] = F(15),
        },
        ["colors"] = new JsonObject(),
        ["textures"] = new JsonObject { ["_MainTex"] = new JsonObject { ["width"] = 1024, ["height"] = 1024 } },
        ["keywords"] = new JsonArray(),
    };
}
