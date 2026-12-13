using System.Text.Json.Nodes;

namespace UiOracle;

/// <summary>
/// Seeded `Graphic.Rebuild` scenarios for Facepunch.Flexbox's FlexGraphicTransform: Images in a small tree,
/// most nodes with a transform (so parent chains multiply), steps that resize, toggle and write the public
/// fields with or without the `SetVerticesDirty` that makes a graphic read them. `Rotate` stays 0 (§ Native model).
/// </summary>
internal static class GraphicTransformGen
{
    static JsonNode F(float v) => Floats.Encode(v);

    static readonly string[] Members = ["OriginX", "OriginY", "TranslateX", "TranslateY", "ScaleX", "ScaleY"];

    static JsonNode Value(Rng r, string member) => member[0] switch
    {
        'O' => F(r.Pick(0.5f, 0f, 1f, 0.25f, (float)r.Unit())),
        'T' => F(r.Pick(0f, 10f, -25f, 0.5f, (float)(r.Unit() * 400 - 200))),
        _ => F(r.Pick(1f, 1f, 0.5f, 2f, 0f, -1f, -0.75f, (float)(r.Unit() * 3))),
    };

    static JsonObject Transform(Rng r)
    {
        var f = new JsonObject();
        foreach (string member in Members)
        {
            if (r.Chance(0.5)) f[member] = Value(r, member);
        }
        var transform = new JsonObject { ["t"] = "FlexGraphicTransform", ["f"] = f };
        if (r.Chance(0.15)) transform["enabled"] = false;
        return transform;
    }

    public static JsonObject Scenario(Rng r, string src)
    {
        var textures = new JsonArray { MeshGen.Texture(r) };
        var sprites = new JsonArray { MeshGen.Sprite(r, textures) };
        var nodes = new JsonArray { new JsonObject { ["p"] = -1, ["rt"] = new JsonObject { ["sizeDelta"] = new JsonArray(F(800f), F(600f)) }, ["c"] = new JsonArray(MeshGen.Canvas(r)) } };
        var transforms = new List<(int Node, int Index)>();
        for (int n = r.Int(2, 6); n > 0; n--)
        {
            var components = new JsonArray();
            // Either order: a transform ahead of its graphic or behind it.
            bool first = r.Chance(0.3), transform = r.Chance(0.75);
            if (transform && first) components.Add(Transform(r));
            if (r.Chance(0.85)) components.Add(r.Chance(0.8) ? MeshGen.Image(r, sprites.Count) : MeshGen.RawImage(r, textures.Count));
            if (r.Chance(0.15)) components.Add(MeshGen.Effect(r));
            if (transform && !first) components.Add(Transform(r));
            if (transform) transforms.Add((nodes.Count, first ? 0 : components.Count - 1));
            var rt = new JsonObject { ["sizeDelta"] = new JsonArray(F(r.Int(1, 30) * 10f), F(r.Int(1, 30) * 10f)), ["anchoredPosition"] = new JsonArray(F(r.Int(-5, 5) * 20f), F(r.Int(-5, 5) * 20f)) };
            if (r.Chance(0.4)) rt["pivot"] = MeshGen.Pivot(r);
            var node = new JsonObject { ["p"] = r.Int(0, nodes.Count - 1), ["rt"] = rt, ["c"] = components };
            if (r.Chance(0.08)) node["active"] = false;
            nodes.Add(node);
        }
        var steps = new JsonArray();
        for (int n = r.Pick(1, 2, 3, 4); n > 0; n--)
        {
            var step = new JsonObject();
            if (r.Chance(0.3))
            {
                var change = r.Chance(0.5) ? new JsonObject { ["sizeDelta"] = new JsonArray(F(r.Int(1, 30) * 10f), F(r.Int(1, 30) * 10f)) } : new JsonObject { ["pivot"] = MeshGen.Pivot(r) };
                step["rt"] = new JsonArray(new JsonArray(r.Int(1, nodes.Count - 1), change));
            }
            if (r.Chance(0.15)) step["active"] = new JsonArray(new JsonArray(r.Int(1, nodes.Count - 1), r.Int(0, 1)));
            if (transforms.Count > 0)
            {
                var ops = new JsonArray();
                for (int k = r.Pick(0, 1, 1, 2); k > 0; k--)
                {
                    var (node, index) = r.Pick(transforms.ToArray());
                    string member = r.Pick(Members);
                    ops.Add(new JsonArray(node, index, member, Value(r, member)));
                    if (r.Chance(0.75)) ops.Add(new JsonArray(node, index, "SetVerticesDirty", null));
                }
                if (ops.Count > 0) step["ops"] = ops;
                if (r.Chance(0.3))
                {
                    var (node, index) = r.Pick(transforms.ToArray());
                    step["enabled"] = new JsonArray(new JsonArray(node, index, r.Int(0, 1)));
                }
            }
            steps.Add(step);
        }
        var pre = new JsonObject { ["textures"] = textures, ["sprites"] = sprites, ["nodes"] = nodes };
        return new JsonObject { ["fn"] = "Graphic.Rebuild", ["src"] = src, ["pre"] = pre, ["steps"] = steps };
    }
}
