using System.Reflection;
using System.Text;
using System.Text.Json;
using System.Text.Json.Nodes;
using TMPro;
using UiNative;
using UnityEngine;

namespace UiOracle;

/// <summary>
/// One TextMeshProUGUI under a Canvas, laid out by the install's DLL: `pre` = font table stem, text, rect
/// and the component's serialized fields by name; `post` = textInfo, mesh and preferred values as bits.
/// </summary>
internal static class TmpKind
{
    const BindingFlags Any = BindingFlags.Instance | BindingFlags.Public | BindingFlags.NonPublic;

    // The record layouts; crates/rsf-tmp/tests/common/record.rs lists the same names in the same order.
    static readonly string[] Char =
    [
        "elementType", "character", "index", "stringLength", "materialReferenceIndex", "isUsingAlternateTypeface", "pointSize", "lineNumber", "pageNumber", "vertexIndex",
        "topLeft", "bottomLeft", "topRight", "bottomRight", "origin", "xAdvance", "ascender", "baseLine", "descender", "adjustedAscender", "adjustedDescender",
        "adjustedHorizontalAdvance", "aspectRatio", "scale", "color", "underlineColor", "underlineVertexIndex", "strikethroughColor", "strikethroughVertexIndex",
        "highlightColor", "highlightState", "style", "isVisible",
    ];

    static readonly string[] Line =
    [
        "controlCharacterCount", "characterCount", "visibleCharacterCount", "spaceCount", "visibleSpaceCount", "wordCount", "firstCharacterIndex", "firstVisibleCharacterIndex",
        "lastCharacterIndex", "lastVisibleCharacterIndex", "length", "lineHeight", "ascender", "baseline", "descender", "maxAdvance", "width", "marginLeft", "marginRight",
        "alignment", "lineExtents",
    ];

    static readonly string[] Word = ["firstCharacterIndex", "lastCharacterIndex", "characterCount"];
    static readonly string[] Link = ["hashCode", "linkIdFirstCharacterIndex", "linkIdLength", "linkTextfirstCharacterIndex", "linkTextLength"];
    static readonly string[] Page = ["firstCharacterIndex", "lastCharacterIndex", "ascender", "baseLine", "descender"];
    static readonly string[] State = ["m_fontSize", "m_isTextTruncated", "m_firstOverflowCharacterIndex", "m_padding", "m_marginWidth", "m_marginHeight", "m_isUsingBold"];

    public static JsonObject Run(JsonElement scenario)
    {
        var pre = scenario.GetProperty("pre");
        // Here, not inside Awake: a message's exception is logged without its cause.
        System.Runtime.CompilerServices.RuntimeHelpers.RunClassConstructor(typeof(ShaderUtilities).TypeHandle);
        World.Reset();
        TmpFonts.ResetStatics(pre.TryGetProperty("settings", out var settings) ? settings : JsonDocument.Parse("{}").RootElement);
        var fonts = new TmpFonts();
        var root = new GameObject();
        root.AddComponent(typeof(Canvas));
        var go = new GameObject();
        go.transform.SetParent(root.transform, false);
        var rt = (RectTransform)go.transform;
        rt.sizeDelta = Vec(pre.GetProperty("rect"));
        if (pre.TryGetProperty("pivot", out var pivot)) rt.pivot = Vec(pivot);
        var text = (TextMeshProUGUI)go.AddComponent(typeof(TextMeshProUGUI));
        var json = new TmpJson((type, e) => typeof(TMP_FontAsset).IsAssignableFrom(type) && e.ValueKind == JsonValueKind.String ? fonts.Font(e.GetString()!) : null);
        Set(text, "m_fontAsset", fonts.Font(pre.GetProperty("font").GetString()!));
        Set(text, "m_text", pre.GetProperty("text").GetString()!);
        json.SetFields(text, pre.GetProperty("f"));
        World.Activate(root);
        text.ForceMeshUpdate();
        if (World.Log.Count > 0) throw new InvalidOperationException("logged " + string.Join("; ", World.Log.Take(3)));
        var info = text.textInfo;
        var post = new JsonObject
        {
            ["n"] = new JsonArray(info.characterCount, info.spaceCount, info.wordCount, info.linkCount, info.lineCount, info.pageCount, info.materialCount),
            ["state"] = Record(text, State),
            ["chars"] = Records(info.characterInfo, info.characterCount, Char, c => Glyph((TMP_CharacterInfo)c)),
            ["lines"] = Records(info.lineInfo, info.lineCount, Line),
            ["words"] = Records(info.wordInfo, info.wordCount, Word),
            ["links"] = Records(info.linkInfo, info.linkCount, Link),
            ["pages"] = Records(info.pageInfo, info.pageCount, Page),
            ["mesh"] = Meshes(info),
        };
        var prefs = new JsonArray { Hex(text.GetPreferredValues()), Hex(text.GetRenderedValues()) };
        if (pre.TryGetProperty("pref", out var queries))
        {
            foreach (var q in queries.EnumerateArray()) prefs.Add(Hex(text.GetPreferredValues(Floats.Decode(q[0]), Floats.Decode(q[1]))));
        }
        post["pref"] = prefs;
        return post;
    }

    static Vector2 Vec(JsonElement e) => new(Floats.Decode(e[0]), Floats.Decode(e[1]));

    static void Set(object target, string field, object value) => TmpJson.Field(target.GetType(), field)!.SetValue(target, value);

    static string Hex(Vector2 v) => Floats.Hex(v.x) + Floats.Hex(v.y);

    /// Which glyph of which font a character resolved to: glyph index, then the font's name hash.
    static string Glyph(TMP_CharacterInfo c) =>
        ((int)(c.alternativeGlyph?.index ?? c.textElement?.glyphIndex ?? 0)).ToString("x8") + (c.fontAsset is null ? 0 : c.fontAsset.hashCode).ToString("x8");

    static JsonArray Records(Array items, int count, string[] names, Func<object, string>? extra = null)
    {
        var a = new JsonArray();
        for (int i = 0; i < count; i++)
        {
            object item = items.GetValue(i)!;
            a.Add(Record(item, names) + extra?.Invoke(item));
        }
        return a;
    }

    static string Record(object item, string[] names)
    {
        var s = new StringBuilder(names.Length * 8);
        foreach (var name in names) Append(s, TmpJson.Field(item.GetType(), name)?.GetValue(item) ?? throw new ArgumentException($"{item.GetType().Name} has no field {name}"));
        return s.ToString();
    }

    /// Every value as 8 hex digits: a float's bits, an int, a Color32 as rrggbbaa; a struct = its fields in declaration order.
    static void Append(StringBuilder s, object v)
    {
        switch (v)
        {
            case float f: s.Append(Floats.Hex(f)); break;
            case int i: s.Append(i.ToString("x8")); break;
            case bool b: s.Append(b ? "00000001" : "00000000"); break;
            case char c: s.Append(((int)c).ToString("x8")); break;
            case Color32 c: s.Append(c.r.ToString("x2")).Append(c.g.ToString("x2")).Append(c.b.ToString("x2")).Append(c.a.ToString("x2")); break;
            case Enum e: s.Append(Convert.ToInt32(e).ToString("x8")); break;
            default:
                if (!v.GetType().IsValueType || v.GetType().IsPrimitive) throw new ArgumentException("no record form for " + v.GetType());
                foreach (var f in v.GetType().GetFields(Any)) Append(s, f.GetValue(v)!);
                break;
        }
    }

    static JsonArray Meshes(TMP_TextInfo info)
    {
        var a = new JsonArray();
        for (int m = 0; m < info.materialCount; m++)
        {
            var mesh = info.meshInfo[m];
            // The arrays are capacity-sized and zero past the last quad written.
            int n = mesh.vertices.Length;
            while (n > 0 && mesh.vertices[n - 1] == Vector3.zero) n--;
            n = (n + 3) / 4 * 4;
            var v = new StringBuilder(n * 80);
            for (int i = 0; i < n; i++)
            {
                Append(v, mesh.vertices[i]);
                Append(v, mesh.uvs0[i]);
                Append(v, mesh.uvs2[i]);
                Append(v, mesh.colors32[i]);
            }
            a.Add(v.ToString());
        }
        return a;
    }
}

/// <summary>
/// Runs each scenario of a file; one that throws or logs is dropped by name. The DLL never returns from
/// some layouts (a negative text width under Ellipsis, ...): after `Limit` the process starts itself again
/// past that scenario (`--resume`), since a spinning thread cannot be stopped and holds TMP's statics.
/// </summary>
internal static class TmpRunner
{
    static readonly TimeSpan Limit = TimeSpan.FromSeconds(8);

    public static int Run(Args args)
    {
        int[] resume = (args.Value("--resume") ?? "0,0,0,0").Split(',').Select(int.Parse).ToArray();
        string? path = args.Value("--out");
        using var o = path is not null ? new StreamWriter(path, append: resume[0] > 0) { NewLine = "\n" } : new StreamWriter(Console.OpenStandardOutput()) { NewLine = "\n" };
        int scenarios = resume[1], chars = resume[2], threw = resume[3], index = 0;
        foreach (var line in File.ReadLines(args.Positional(0)).Where(l => l.Length > 0))
        {
            if (index++ < resume[0]) continue;
            var scenario = JsonNode.Parse(line)!.AsObject();
            scenario.Remove("post");
            JsonObject? post = null;
            try
            {
                Exception? failure = null;
                var worker = new Thread(() =>
                {
                    try
                    {
                        var parsed = JsonDocument.Parse(line).RootElement;
                        post = parsed.GetProperty("fn").GetString() == "RustText.Measure" ? RustTextKind.Run(parsed) : TmpKind.Run(parsed);
                    }
                    catch (Exception e) { failure = e; }
                }) { IsBackground = true };
                worker.Start();
                if (!worker.Join(Limit))
                {
                    Console.Error.WriteLine($"{scenario["src"]}: never returns (dropped)");
                    o.Dispose();
                    if (path is null) throw new InvalidOperationException("a hung scenario needs --out to resume past it");
                    string[] again = [.. Environment.GetCommandLineArgs().TakeWhile(a => a != "--resume"), "--resume", $"{index},{scenarios},{chars},{threw + 1}"];
                    using var next = System.Diagnostics.Process.Start(Environment.ProcessPath!, again);
                    next.WaitForExit();
                    Environment.Exit(next.ExitCode);
                }
                if (failure is not null) System.Runtime.ExceptionServices.ExceptionDispatchInfo.Throw(failure);
            }
            catch (Exception e) when (e is not (NotSupportedException or MissingMethodException or TypeLoadException or FileNotFoundException) || !args.Flag("--strict"))
            {
                threw++;
                Console.Error.WriteLine($"{scenario["src"]}: {e.GetType().Name}: {e.Message} (dropped)");
                if (args.Flag("--trace")) Console.Error.WriteLine(e);
                continue;
            }
            if (World.Log.Count > 0)
            {
                threw++;
                Console.Error.WriteLine($"{scenario["src"]}: logged {string.Join("; ", World.Log.Take(3))} (dropped)");
                continue;
            }
            scenario["post"] = post;
            scenarios++;
            chars += post!["chars"]?.AsArray().Count ?? 0;
            o.WriteLine(scenario.ToJsonString());
        }
        Console.Error.WriteLine($"tmporacle: {scenarios} scenarios, {chars} characters, {threw} threw");
        return 0;
    }
}
