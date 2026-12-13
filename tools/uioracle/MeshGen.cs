using System.Text.Json.Nodes;

namespace UiOracle;

/// <summary>
/// Images (every type and fill), RawImages and sprite-less graphics under canvases of varying
/// referencePixelsPerUnit, with Shadow / Outline / PositionAsUV1 on some; sprites and textures are metric
/// tables. Steps resize rects, write properties and flip effects.
/// </summary>
internal static class MeshGen
{
    internal static JsonNode F(float v) => Floats.Encode(v);

    internal static JsonArray V(params float[] v) => new([.. v.Select(F)]);

    internal static JsonObject Color(Rng r)
    {
        float C() => r.Pick(0f, 1f, 1f, 1f, 0.5f, (float)r.Unit(), (float)r.Unit(), 200f / 255f, 1.5f, -0.25f);
        return new JsonObject { ["r"] = F(C()), ["g"] = F(C()), ["b"] = F(C()), ["a"] = F(C()) };
    }

    static float Whole(Rng r, int lo, int hi) => r.Int(lo, hi);

    internal static JsonObject Texture(Rng r)
    {
        var (w, h) = r.Pick((64, 64), (128, 64), (256, 256), (49, 31), (4, 4), (1024, 512));
        var texel = r.Chance(0.2) ? V(2f / w, 0.5f / h) : V(1f / w, 1f / h);
        return new JsonObject { ["size"] = new JsonArray(w, h), ["texel"] = texel, ["wrap"] = r.Pick(0, 1, 1) };
    }

    internal static JsonObject Sprite(Rng r, JsonArray textures)
    {
        float Side() => r.Int(0, 24) switch { 0 => 0f, 1 or 2 => (float)(r.Unit() * 100), 3 => 8f, _ => r.Pick(32f, 64f, 100f, 16f, 128f, Whole(r, 12, 200)) };
        float w = Side(), h = Side();
        float x = r.Chance(0.5) ? 0f : Whole(r, 0, 64), y = r.Chance(0.5) ? 0f : Whole(r, 0, 64);
        float Edge(float size) => r.Int(0, 9) switch { < 3 => 0f, 9 => size, 8 => (float)(r.Unit() * size), _ => Whole(r, 1, Math.Max(1, (int)(size / 2))) };
        var border = r.Chance(0.5) ? new[] { 0f, 0f, 0f, 0f } : [Edge(w), Edge(h), Edge(w), Edge(h)];
        int texture = textures.Count > 0 && r.Chance(0.8) ? r.Int(0, textures.Count - 1) : -1;
        float tw = texture >= 0 ? textures[texture]!["size"]![0]!.GetValue<int>() : w, th = texture >= 0 ? textures[texture]!["size"]![1]!.GetValue<int>() : h;
        var outer = r.Chance(0.1) ? V((float)r.Unit(), (float)r.Unit(), (float)r.Unit(), (float)r.Unit()) : V(x / tw, y / th, (x + w) / tw, (y + h) / th);
        var inner = V((x + border[0]) / tw, (y + border[1]) / th, (x + w - border[2]) / tw, (y + h - border[3]) / th);
        float Pad(float size) => r.Pick(0f, 1f, 2f, (float)(r.Unit() * size / 4));
        return new JsonObject
        {
            ["rect"] = V(x, y, w, h),
            ["border"] = V(border),
            ["pivot"] = V(w / 2, h / 2),
            ["ppu"] = F(r.Pick(100f, 100f, 100f, 100f, 50f, 200f, 16f, 1f + (float)(r.Unit() * 300))),
            ["texture"] = texture,
            ["packed"] = r.Chance(0.25),
            ["outer"] = outer,
            ["inner"] = inner,
            ["padding"] = r.Chance(0.75) ? V(0f, 0f, 0f, 0f) : V(Pad(w), Pad(h), Pad(w), Pad(h)),
        };
    }

    internal static JsonObject Canvas(Rng r)
    {
        var canvas = new JsonObject { ["t"] = "Canvas" };
        if (r.Chance(0.4)) canvas["set"] = new JsonObject { ["referencePixelsPerUnit"] = F(r.Pick(100f, 1f, 50f, 200f, 10f, 1f + (float)(r.Unit() * 300))) };
        return canvas;
    }

    internal static JsonArray Size(Rng r) => r.Int(0, 19) switch
    {
        0 => V(0f, 50f),
        1 => V(-10f, 40f),
        2 => V(60f, r.Pick(0f, -1f)),
        < 6 => V((float)(r.Unit() * 200), (float)(r.Unit() * 200)),
        _ => V(Whole(r, 20, 220), Whole(r, 20, 220)),
    };

    internal static JsonArray Pivot(Rng r) => r.Int(0, 9) switch { < 5 => V(0.5f, 0.5f), 5 => V(0f, 0f), 6 => V(1f, 1f), 7 => V(0f, 1f), _ => V((float)r.Unit(), (float)r.Unit()) };

    static float Amount(Rng r) => r.Pick(0f, 1f, 0.5f, 0.25f, 0.75f, 0.125f, (float)r.Unit(), (float)r.Unit(), (float)r.Unit(), 0.0005f, 0.9995f, 0.001f, 0.25002f, 0.5001f);

    static int Origin(Rng r, int method) => method < 2 ? r.Int(0, 1) : r.Int(0, 3);

    internal static JsonObject Image(Rng r, int sprites)
    {
        var f = new JsonObject();
        if (r.Chance(0.6)) f["m_Color"] = Color(r);
        if (r.Chance(0.88)) f["m_Sprite"] = r.Int(0, sprites - 1);
        else if (r.Chance(0.5)) f["m_Sprite"] = -1;
        int type = r.Pick(0, 1, 1, 2, 2, 3, 3, 3);
        if (type != 0 || r.Chance(0.3)) f["m_Type"] = type;
        if (r.Chance(0.4)) f["m_PreserveAspect"] = r.Chance(0.7);
        if (r.Chance(0.3)) f["m_FillCenter"] = r.Chance(0.3);
        int method = r.Int(0, 4);
        if (r.Chance(0.85)) f["m_FillMethod"] = method;
        else method = 4;
        if (r.Chance(0.85)) f["m_FillAmount"] = F(Amount(r));
        if (r.Chance(0.5)) f["m_FillClockwise"] = r.Chance(0.5);
        if (r.Chance(0.7)) f["m_FillOrigin"] = Origin(r, method);
        if (r.Chance(0.3)) f["m_PixelsPerUnitMultiplier"] = F(r.Pick(1f, 2f, 0.5f, 4f, 0.25f + (float)(r.Unit() * 3)));
        if (r.Chance(0.1)) f["m_UseSpriteMesh"] = false;
        return new JsonObject { ["t"] = "Image", ["f"] = f };
    }

    internal static JsonObject UvRect(Rng r) => new()
    {
        // A zero of the other sign: `Rect ==` calls it equal, so the setter keeps the old one.
        ["m_XMin"] = F(r.Pick(0f, 0f, -0f, 0.25f, (float)r.Unit(), -1f)),
        ["m_YMin"] = F(r.Pick(0f, 0f, -0f, 0.5f, (float)r.Unit())),
        ["m_Width"] = F(r.Pick(1f, 1f, 0.5f, 2f, (float)r.Unit(), -1f)),
        ["m_Height"] = F(r.Pick(1f, 1f, 0.25f, 3f, (float)r.Unit())),
    };

    internal static JsonObject RawImage(Rng r, int textures)
    {
        var f = new JsonObject();
        if (r.Chance(0.5)) f["m_Color"] = Color(r);
        if (textures > 0 && r.Chance(0.7)) f["m_Texture"] = r.Int(0, textures - 1);
        else if (r.Chance(0.5)) f["m_Texture"] = -1;
        if (r.Chance(0.7)) f["m_UVRect"] = UvRect(r);
        return new JsonObject { ["t"] = "RawImage", ["f"] = f };
    }

    internal static JsonObject Distance(Rng r)
    {
        // 1.000001: within `Vector2 ==`'s tolerance of the default, so the setter does not store it.
        float D() => r.Pick(1f, 1f, -1f, -1f, 1.000001f, 3f, 0f, 600f, 700f, -700f, -600f, (float)(r.Unit() * 20 - 10));
        return new JsonObject { ["x"] = F(D()), ["y"] = F(D()) };
    }

    internal static JsonObject Effect(Rng r)
    {
        string t = r.Pick("Shadow", "Shadow", "Outline", "Outline", "PositionAsUV1");
        var effect = new JsonObject { ["t"] = t };
        if (t != "PositionAsUV1")
        {
            var f = new JsonObject();
            if (r.Chance(0.6)) f["m_EffectColor"] = Color(r);
            if (r.Chance(0.6)) f["m_EffectDistance"] = Distance(r);
            if (r.Chance(0.4)) f["m_UseGraphicAlpha"] = r.Chance(0.5);
            effect["f"] = f;
        }
        if (r.Chance(0.15)) effect["enabled"] = false;
        return effect;
    }

    public static JsonObject Scenario(Rng r, string src)
    {
        var textures = new JsonArray();
        for (int n = r.Int(0, 2); n > 0; n--) textures.Add(Texture(r));
        var sprites = new JsonArray();
        for (int n = r.Int(1, 3); n > 0; n--) sprites.Add(Sprite(r, textures));
        var nodes = new JsonArray();
        var holders = new List<int>();
        void Add(int parent, JsonArray size, JsonArray pivot, params JsonObject[] components)
        {
            nodes.Add(new JsonObject { ["p"] = parent, ["rt"] = new JsonObject { ["sizeDelta"] = size, ["pivot"] = pivot }, ["c"] = new JsonArray([.. components]) });
        }
        if (r.Chance(0.85)) Add(-1, V(800f, 600f), V(0.5f, 0.5f), Canvas(r));
        else Add(-1, V(800f, 600f), V(0.5f, 0.5f));
        holders.Add(0);
        for (int n = r.Pick(0, 0, 1, 1, 2); n > 0; n--)
        {
            int parent = r.Pick(holders.ToArray());
            if (r.Chance(0.4))
            {
                var canvas = Canvas(r);
                if (r.Chance(0.3)) canvas["enabled"] = false;
                Add(parent, V(400f, 300f), V(0.5f, 0.5f), canvas);
            }
            else Add(parent, V(400f, 300f), V(0.5f, 0.5f));
            holders.Add(nodes.Count - 1);
        }
        var graphics = new List<(int Node, string T)>();
        var effects = new List<(int Node, int Index, string T)>();
        for (int n = r.Int(1, 3); n > 0; n--)
        {
            var graphic = r.Int(0, 9) switch { < 8 => Image(r, sprites.Count), _ => RawImage(r, textures.Count) };
            var components = new List<JsonObject> { graphic };
            for (int k = r.Pick(0, 0, 0, 1, 1, 2); k > 0; k--) components.Add(Effect(r));
            Add(r.Pick(holders.ToArray()), Size(r), Pivot(r), [.. components]);
            int node = nodes.Count - 1;
            if (r.Chance(0.12))
            {
                var rt = nodes[node]!["rt"]!.AsObject();
                rt["anchorMin"] = V(0f, 0f);
                rt["anchorMax"] = V(1f, r.Pick(1f, 0.5f));
                rt["sizeDelta"] = V(r.Pick(0f, -300f, -700f), r.Pick(0f, -200f));
            }
            graphics.Add((node, graphic["t"]!.GetValue<string>()));
            for (int k = 1; k < components.Count; k++) effects.Add((node, k, components[k]["t"]!.GetValue<string>()));
        }
        var steps = new JsonArray();
        for (int n = r.Pick(0, 1, 1, 2, 3); n > 0; n--)
        {
            var step = new JsonObject();
            if (r.Chance(0.3))
            {
                var change = r.Chance(0.7) ? new JsonObject { ["sizeDelta"] = Size(r) } : new JsonObject { ["pivot"] = Pivot(r) };
                step["rt"] = new JsonArray(new JsonArray(r.Pick(graphics.ToArray()).Node, change));
            }
            if (effects.Count > 0 && r.Chance(0.2))
            {
                var e = r.Pick(effects.ToArray());
                step["enabled"] = new JsonArray(new JsonArray(e.Node, e.Index, r.Int(0, 1)));
            }
            var ops = new JsonArray();
            for (int k = r.Pick(1, 1, 2, 3); k > 0; k--)
            {
                if (effects.Where(e => e.T != "PositionAsUV1").ToArray() is { Length: > 0 } shadows && r.Chance(0.25))
                {
                    var e = r.Pick(shadows);
                    var (member, arg) = r.Int(0, 3) switch { < 2 => ("effectDistance", (JsonNode)Distance(r)), 2 => ("effectColor", Color(r)), _ => ("useGraphicAlpha", r.Chance(0.5)) };
                    ops.Add(new JsonArray(e.Node, e.Index, member, arg));
                    continue;
                }
                var g = r.Pick(graphics.ToArray());
                ops.Add(g.T == "Image" ? ImageOp(r, g.Node, sprites.Count) : RawOp(r, g.Node, textures.Count));
            }
            step["ops"] = ops;
            steps.Add(step);
        }
        var pre = new JsonObject { ["textures"] = textures, ["sprites"] = sprites, ["nodes"] = nodes };
        return new JsonObject { ["fn"] = "Graphic.DoMeshGeneration", ["src"] = src, ["pre"] = pre, ["steps"] = steps };
    }

    internal static JsonArray ImageOp(Rng r, int node, int sprites)
    {
        var (member, arg) = r.Int(0, 15) switch
        {
            < 3 => ("fillAmount", (JsonNode)F(r.Chance(0.2) ? r.Pick(1.5f, -0.5f) : Amount(r))),
            3 or 4 => ("fillMethod", r.Int(0, 4)),
            5 or 6 => ("fillOrigin", r.Int(0, 3)),
            7 => ("fillClockwise", r.Chance(0.5)),
            8 => ("fillCenter", r.Chance(0.5)),
            9 or 10 => ("type", r.Int(0, 3)),
            11 => ("preserveAspect", r.Chance(0.5)),
            12 => ("pixelsPerUnitMultiplier", F(r.Pick(1f, 2f, 0.5f, 0f, -1f, 0.005f, (float)(r.Unit() * 4)))),
            13 => ("sprite", r.Int(-1, sprites - 1)),
            14 => ("overrideSprite", r.Int(-1, sprites - 1)),
            _ => ("color", Color(r)),
        };
        return new JsonArray(node, 0, member, arg);
    }

    internal static JsonArray RawOp(Rng r, int node, int textures)
    {
        var (member, arg) = r.Int(0, 3) switch
        {
            < 2 => ("uvRect", (JsonNode)UvRect(r)),
            2 => ("texture", r.Int(-1, textures - 1)),
            _ => ("color", Color(r)),
        };
        return new JsonArray(node, 0, member, arg);
    }
}
