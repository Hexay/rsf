using System.Reflection;
using System.Text.Json;
using TMPro;
using UiNative;
using UnityEngine;

namespace UiOracle;

/// <summary>
/// Font tables (a dumped or synthetic TMP_FontAsset, JSON by serialized field name) → live TMP_FontAsset,
/// Material and atlas stand-ins. Built afresh per scenario: TMP caches lookups inside the asset.
/// </summary>
internal sealed class TmpFonts
{
    static readonly Dictionary<string, JsonDocument> Tables = [];

    readonly Dictionary<string, TMP_FontAsset> _live = [];
    readonly TmpJson _json;

    public TmpFonts() => _json = new TmpJson(Reference);

    public static string Root()
    {
        for (var dir = new DirectoryInfo(AppContext.BaseDirectory); dir is not null; dir = dir.Parent)
            if (File.Exists(Path.Combine(dir.FullName, "Cargo.toml")) && Directory.Exists(Path.Combine(dir.FullName, "tools"))) return dir.FullName;
        throw new DirectoryNotFoundException("tmporacle must run from inside the repo");
    }

    /// Tracked synthetic tables first, then the install's (out/, written by rsf-assets-tmpfont).
    public static JsonElement Table(string stem)
    {
        if (Tables.TryGetValue(stem, out var doc)) return doc.RootElement;
        string[] dirs = [Path.Combine(Root(), "data", "vectors", "ui", "tmp", "fonts"), Path.Combine(Root(), "out", "uioracle", "fonts")];
        var path = dirs.Select(d => Path.Combine(d, stem + ".json")).FirstOrDefault(File.Exists) ?? throw new FileNotFoundException($"no font table {stem}.json in {string.Join(" or ", dirs)}");
        return (Tables[stem] = JsonDocument.Parse(File.ReadAllText(path))).RootElement;
    }

    public TMP_FontAsset Font(string stem)
    {
        if (_live.TryGetValue(stem, out var font)) return font;
        var table = Table(stem);
        font = (TMP_FontAsset)Activator.CreateInstance(typeof(TMP_FontAsset), nonPublic: true)!;
        // Before the fields: a fallback list may lead back here.
        _live[stem] = font;
        font.name = table.GetProperty("name").GetString();
        _json.SetFields(font, table);
        return font;
    }

    object? Reference(Type type, JsonElement e)
    {
        if (e.ValueKind == JsonValueKind.Null) return null;
        // A dynamic font in a fallback or weight chain would populate its atlas (FontEngine): left out, on both sides.
        if (typeof(TMP_FontAsset).IsAssignableFrom(type)) return Table(e.GetString()!).GetProperty("m_AtlasPopulationMode").GetInt32() == 0 ? Font(e.GetString()!) : null;
        if (type == typeof(Material)) return Material(e);
        if (typeof(Texture).IsAssignableFrom(type)) return TmpWorld.Texture(e.GetProperty("width").GetInt32(), e.GetProperty("height").GetInt32());
        return null;
    }

    static Material Material(JsonElement e)
    {
        var material = new Material(TmpWorld.New<Shader>());
        material.name = e.GetProperty("name").GetString();
        foreach (var p in e.GetProperty("floats").EnumerateObject()) material.SetFloat(p.Name, Floats.Decode(p.Value));
        foreach (var p in e.GetProperty("colors").EnumerateObject())
            material.SetColor(p.Name, new Color(Floats.Decode(p.Value[0]), Floats.Decode(p.Value[1]), Floats.Decode(p.Value[2]), Floats.Decode(p.Value[3])));
        foreach (var p in e.GetProperty("textures").EnumerateObject())
            material.SetTexture(p.Name, p.Value.ValueKind == JsonValueKind.Null ? null : TmpWorld.Texture(p.Value.GetProperty("width").GetInt32(), p.Value.GetProperty("height").GetInt32()));
        material.shaderKeywords = [.. e.GetProperty("keywords").EnumerateArray().Select(k => k.GetString()!)];
        return material;
    }

    /// TMP's statics outlive a scenario and would hand the next one objects of a dead world.
    public static void ResetStatics(JsonElement settings)
    {
        const BindingFlags Statics = BindingFlags.Static | BindingFlags.Public | BindingFlags.NonPublic | BindingFlags.DeclaredOnly;
        foreach (var type in new[] { typeof(TMP_ResourceManager), typeof(MaterialReferenceManager), typeof(TMP_MaterialManager), typeof(TMP_FontAsset), typeof(TMP_UpdateManager), typeof(TMP_UpdateRegistry) })
        {
            foreach (var f in type.GetFields(Statics))
            {
                object? v = f.GetValue(null);
                v?.GetType().GetMethod("Clear", Type.EmptyTypes)?.Invoke(v, null);
                if (v is not null && typeof(ScriptableObject).IsAssignableFrom(f.FieldType) || f.Name is "s_Instance" or "s_instance") f.SetValue(null, null);
            }
        }
        var instance = (TMP_Settings)Activator.CreateInstance(typeof(TMP_Settings), nonPublic: true)!;
        var json = new TmpJson((_, _) => null);
        // TMP's shipped defaults where the scenario is silent.
        json.SetFields(instance, JsonDocument.Parse("""{"m_enableKerning":true,"m_missingGlyphCharacter":0,"m_warningsDisabled":true,"m_defaultFontSize":36,"m_defaultAutoSizeMinRatio":"0x3f000000","m_defaultAutoSizeMaxRatio":2,"m_HideSubTextObjects":true}""").RootElement);
        var table = new TMP_Settings.LineBreakingTable { leadingCharacters = [], followingCharacters = [] };
        foreach (var p in settings.EnumerateObject())
        {
            if (p.Name == "leading") table.leadingCharacters = [.. p.Value.EnumerateArray().Select(c => c.GetUInt32())];
            else if (p.Name == "following") table.followingCharacters = [.. p.Value.EnumerateArray().Select(c => c.GetUInt32())];
            else if (TmpJson.Field(typeof(TMP_Settings), p.Name) is { } f) f.SetValue(instance, json.Value(f.FieldType, p.Value));
            else throw new ArgumentException("TMP_Settings has no field " + p.Name);
        }
        TmpJson.Field(typeof(TMP_Settings), "m_linebreakingRules")!.SetValue(instance, table);
        typeof(TMP_Settings).GetField("s_Instance", Statics)!.SetValue(null, instance);
    }
}
