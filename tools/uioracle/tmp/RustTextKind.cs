using System.Reflection;
using System.Text.Json;
using System.Text.Json.Nodes;
using TMPro;
using UiNative;
using UnityEngine;

namespace UiOracle;

/// <summary>
/// Rust.UI's texts over the install's TextMeshPro (`fn` RustText.Measure): a TmpKind `pre` plus `class`,
/// the class's own fields `rf`, the font's `normalSpacingOffset` as `spacing` and the parent `holder` (size; for a RustFlexText a FlexElement with fields `f`).
/// A RustFlexText is laid out by its holder's `PerformLayout`, a RustText by `DoAutoSize`. `post` = the
/// holder's and the text's anchoredPosition and sizeDelta, then the flex text's preferred size and the two dirty flags.
/// </summary>
internal static class RustTextKind
{
    const BindingFlags Any = BindingFlags.Instance | BindingFlags.Public | BindingFlags.NonPublic;

    static JsonNode F(float v) => Floats.Encode(v);

    public static JsonObject Scenario(Rng r, JsonObject scenario)
    {
        var pre = scenario["pre"]!.AsObject();
        pre.Remove("pref");
        // Auto sizing on a TMP text re-enters layout from the measure: the prefabs' Rust texts leave it off.
        pre["f"]!.AsObject().Remove("m_enableAutoSizing");
        bool flex = r.Chance(0.6);
        var rf = new JsonObject();
        var holder = new JsonObject { ["size"] = Floats.Pair(r.Pick(300f, 600f, 120f, (float)r.Int(1, 900)), r.Pick(200f, 60f, (float)r.Int(1, 500))) };
        if (flex)
        {
            if (r.Chance(0.5)) rf["Grow"] = r.Pick(0, 1, 1, 2);
            if (r.Chance(0.3)) rf["Shrink"] = r.Pick(0, 0, 2);
            foreach (var (name, max) in new[] { ("FlexMinWidth", 200f), ("FlexMaxWidth", 500f), ("FlexMinHeight", 80f), ("FlexMaxHeight", 300f), ("Basis", 300f) })
            {
                if (!r.Chance(0.25)) continue;
                bool percent = r.Chance(0.3);
                rf[name] = new JsonObject { ["HasValue"] = r.Chance(0.93), ["Value"] = F(percent ? r.Pick(25f, 50f, 100f) : (float)r.Int(0, (int)max)), ["Unit"] = percent ? 1 : 0 };
            }
            holder["f"] = new JsonObject { ["FlexDirection"] = r.Int(0, 3), ["AlignItems"] = r.Pick(3, 3, 0, 1, 2), ["JustifyContent"] = r.Int(0, 5), ["AutoSizeX"] = r.Chance(0.3), ["AutoSizeY"] = r.Chance(0.4) };
        }
        else
        {
            rf["AutoSetWidth"] = r.Chance(0.6);
            rf["AutoSetHeight"] = r.Chance(0.6);
            if (r.Chance(0.3)) rf["AutoSizeParent"] = true;
            if (r.Chance(0.4)) rf["MinWidth"] = F(r.Pick(0f, 30f, 100f, (float)r.Int(0, 300)));
            if (r.Chance(0.3)) rf["MaxWidth"] = F(r.Pick(100f, 250f, (float)r.Int(1, 600)));
            if (r.Chance(0.3)) rf["MinHeight"] = F(r.Pick(10f, 40f, (float)r.Int(0, 200)));
            if (r.Chance(0.3)) rf["MaxHeight"] = F(r.Pick(20f, 60f, (float)r.Int(1, 300)));
        }
        if (r.Chance(0.4)) pre["spacing"] = F(r.Pick(1f, 2.5f, -1f, 5f));
        pre["class"] = flex ? "RustFlexText" : "RustText";
        pre["rf"] = rf;
        pre["holder"] = holder;
        scenario["fn"] = "RustText.Measure";
        return scenario;
    }

    static Vector2 Vec(JsonElement e) => new(Floats.Decode(e[0]), Floats.Decode(e[1]));

    static string Hex(RectTransform rt) => Floats.Hex(rt.anchoredPosition.x) + Floats.Hex(rt.anchoredPosition.y) + Floats.Hex(rt.sizeDelta.x) + Floats.Hex(rt.sizeDelta.y);

    static MethodInfo Method(Type? type, string name)
    {
        for (; type is not null; type = type.BaseType)
        {
            if (type.GetMethod(name, Any | BindingFlags.DeclaredOnly, Type.EmptyTypes) is { } m) return m;
        }
        throw new MissingMethodException(name);
    }

    public static JsonObject Run(JsonElement scenario)
    {
        var pre = scenario.GetProperty("pre");
        System.Runtime.CompilerServices.RuntimeHelpers.RunClassConstructor(typeof(ShaderUtilities).TypeHandle);
        World.Reset();
        TmpFonts.ResetStatics(pre.TryGetProperty("settings", out var settings) ? settings : JsonDocument.Parse("{}").RootElement);
        var fonts = new TmpFonts();
        var json = new TmpJson((type, e) => typeof(TMP_FontAsset).IsAssignableFrom(type) && e.ValueKind == JsonValueKind.String ? fonts.Font(e.GetString()!) : null);
        string name = pre.GetProperty("class").GetString()!;
        bool flex = name == "RustFlexText";
        var root = new GameObject();
        root.AddComponent(typeof(Canvas));
        var holder = new GameObject();
        holder.transform.SetParent(root.transform, false);
        var holderRt = (RectTransform)holder.transform;
        holderRt.sizeDelta = Vec(pre.GetProperty("holder").GetProperty("size"));
        Component? element = null;
        if (flex)
        {
            element = holder.AddComponent(Assembly.Load("Facepunch.Flexbox").GetType("Facepunch.Flexbox.FlexElement", throwOnError: true)!);
            json.SetFields(element, pre.GetProperty("holder").GetProperty("f"));
        }
        var go = new GameObject();
        go.transform.SetParent(holder.transform, false);
        var rt = (RectTransform)go.transform;
        rt.sizeDelta = Vec(pre.GetProperty("rect"));
        if (pre.TryGetProperty("pivot", out var pivot)) rt.pivot = Vec(pivot);
        var text = (TextMeshProUGUI)go.AddComponent(Assembly.Load("Rust.UI").GetType("Rust.UI." + name, throwOnError: true)!);
        TmpJson.Field(text.GetType(), "m_fontAsset")!.SetValue(text, fonts.Font(pre.GetProperty("font").GetString()!));
        TmpJson.Field(text.GetType(), "m_text")!.SetValue(text, pre.GetProperty("text").GetString()!);
        json.SetFields(text, pre.GetProperty("f"));
        json.SetFields(text, pre.GetProperty("rf"));
        if (pre.TryGetProperty("spacing", out var spacing)) fonts.Font(pre.GetProperty("font").GetString()!).normalSpacingOffset = Floats.Decode(spacing);
        World.Activate(root);
        if (flex) Method(element!.GetType(), "PerformLayout").Invoke(element, null);
        else Method(text.GetType(), "DoAutoSize").Invoke(text, null);
        if (World.Log.Count > 0) throw new InvalidOperationException("logged " + string.Join("; ", World.Log.Take(3)));
        var post = new JsonObject { ["holder"] = Hex(holderRt), ["text"] = Hex(rt) };
        if (flex)
        {
            float Pref(string field) => (float)TmpJson.Field(text.GetType(), field)!.GetValue(text)!;
            post["pref"] = Floats.Hex(Pref("_preferredWidth")) + Floats.Hex(Pref("_preferredHeight"));
            bool Dirty(Component c, string field) => (bool)TmpJson.Field(c.GetType(), field)!.GetValue(c)!;
            post["dirty"] = (Dirty(element!, "IsDirty") ? "1" : "0") + (Dirty(text, "_isDirty") ? "1" : "0");
        }
        return post;
    }
}
