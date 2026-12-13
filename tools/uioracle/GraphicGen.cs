using System.Text.Json.Nodes;

namespace UiOracle;

/// <summary>
/// Images and RawImages (the `mesh` kind's) with effects and LayoutElements, under holders that carry a
/// RectMask2D, a layout group, a ContentSizeFitter, a CanvasGroup, a nested Canvas or a graphic of their own.
/// Steps resize and move rects, flip objects and components, reorder graphics, reparent graphics and holders,
/// write properties and say whether renderers moved; every pass is a frame.
/// </summary>
internal static class GraphicGen
{
    static JsonNode F(float v) => Floats.Encode(v);

    static JsonArray V(float x, float y) => new(F(x), F(y));

    static JsonArray Size(Rng r) => r.Int(0, 9) switch
    {
        < 5 => V(r.Int(2, 30) * 10f, r.Int(2, 30) * 10f),
        5 => V(0f, 100f),
        6 => V(-20f, 60f),
        _ => V((float)(r.Unit() * 300), (float)(r.Unit() * 300)),
    };

    static JsonArray Position(Rng r) => r.Int(0, 9) switch
    {
        < 4 => V(0f, 0f),
        < 7 => V(r.Int(-5, 5) * 100f, r.Int(-4, 4) * 100f),
        _ => V((float)(r.Unit() * 1000 - 500), (float)(r.Unit() * 800 - 400)),
    };

    static JsonObject Rt(Rng r)
    {
        var rt = new JsonObject { ["sizeDelta"] = Size(r), ["anchoredPosition"] = Position(r) };
        if (r.Chance(0.3)) rt["pivot"] = MeshGen.Pivot(r);
        if (r.Chance(0.1))
        {
            rt["anchorMin"] = V(0f, 0f);
            rt["anchorMax"] = V(1f, r.Pick(1f, 0.5f));
            rt["sizeDelta"] = V(r.Pick(0f, -40f), r.Pick(0f, -20f));
        }
        return rt;
    }

    public static JsonObject Scenario(Rng r, string src)
    {
        var textures = new JsonArray();
        for (int n = r.Int(0, 2); n > 0; n--) textures.Add(MeshGen.Texture(r));
        var sprites = new JsonArray();
        for (int n = r.Int(1, 3); n > 0; n--) sprites.Add(MeshGen.Sprite(r, textures));
        var nodes = new JsonArray();
        var (holders, leaves, parents) = (new List<int>(), new List<int>(), new List<int>());
        var parts = new List<(int Node, int Index, string T)>();
        int Add(int parent, JsonObject rt, List<JsonObject> components)
        {
            for (int i = 0; i < components.Count; i++) parts.Add((nodes.Count, i, components[i]["t"]!.GetValue<string>()));
            var node = new JsonObject { ["p"] = parent, ["rt"] = rt, ["c"] = new JsonArray([.. components]) };
            if (parent >= 0 && r.Chance(0.08)) node["active"] = false;
            parents.Add(parent);
            nodes.Add(node);
            return nodes.Count - 1;
        }
        List<JsonObject> Graphic()
        {
            var graphic = r.Int(0, 9) < 8 ? MeshGen.Image(r, sprites.Count) : MeshGen.RawImage(r, textures.Count);
            if (r.Chance(0.12)) (graphic["f"] ??= new JsonObject())["m_Maskable"] = false;
            if (r.Chance(0.1)) graphic["enabled"] = false;
            var components = new List<JsonObject> { graphic };
            for (int k = r.Pick(0, 0, 0, 1, 1, 2); k > 0; k--) components.Add(MeshGen.Effect(r));
            return components;
        }
        var root = new List<JsonObject>();
        if (r.Chance(0.8)) root.Add(MeshGen.Canvas(r));
        holders.Add(Add(-1, new JsonObject { ["sizeDelta"] = V(800f, 600f) }, root));
        for (int n = r.Int(1, 3); n > 0; n--)
        {
            var components = new List<JsonObject>();
            if (r.Chance(0.2)) components.Add(MeshGen.Canvas(r));
            if (r.Chance(0.45)) components.Add(ClipGen.Mask(r));
            if (r.Chance(0.2)) components.AddRange(Graphic());
            if (r.Chance(0.45))
            {
                components.Add(UguiGen.Group(r, r.Pick("HorizontalLayoutGroup", "VerticalLayoutGroup")));
                if (r.Chance(0.3)) components.Add(UguiGen.Fitter(r));
            }
            if (r.Chance(0.15)) components.Add(ClipGen.Group(r));
            holders.Add(Add(r.Pick(holders.ToArray()), Rt(r), components));
        }
        for (int n = r.Int(2, 5); n > 0; n--)
        {
            var components = Graphic();
            if (r.Chance(0.25)) components.Add(UguiGen.Element(r));
            leaves.Add(Add(r.Pick(holders.ToArray()), Rt(r), components));
        }
        var steps = new JsonArray();
        for (int n = r.Pick(1, 2, 2, 3, 4); n > 0; n--) steps.Add(Step(r, nodes, holders, leaves, parents, parts, sprites.Count, textures.Count));
        var pre = new JsonObject { ["textures"] = textures, ["sprites"] = sprites, ["nodes"] = nodes };
        return new JsonObject { ["fn"] = "Graphic.Rebuild", ["src"] = src, ["pre"] = pre, ["steps"] = steps };
    }

    static bool Below(List<int> parents, int node, int ancestor)
    {
        for (; node >= 0; node = parents[node])
            if (node == ancestor) return true;
        return false;
    }

    static JsonObject Step(Rng r, JsonArray nodes, List<int> holders, List<int> leaves, List<int> parents, List<(int Node, int Index, string T)> parts, int sprites, int textures)
    {
        var step = new JsonObject();
        if (r.Chance(0.45))
        {
            var change = r.Int(0, 4) switch { < 2 => new JsonObject { ["sizeDelta"] = Size(r) }, 2 => new JsonObject { ["pivot"] = MeshGen.Pivot(r) }, _ => new JsonObject { ["anchoredPosition"] = Position(r) } };
            step["rt"] = new JsonArray(new JsonArray(r.Int(0, nodes.Count - 1), change));
        }
        if (r.Chance(0.2)) step["active"] = new JsonArray(new JsonArray(r.Int(1, nodes.Count - 1), r.Int(0, 1)));
        if (r.Chance(0.3))
        {
            var part = r.Pick(parts.Where(p => p.T != "Canvas").ToArray());
            step["enabled"] = new JsonArray(new JsonArray(part.Node, part.Index, r.Int(0, 1)));
        }
        if (r.Chance(0.08)) step["sibling"] = new JsonArray(new JsonArray(r.Pick(leaves.ToArray()), r.Int(0, 3)));
        if (r.Chance(0.18))
        {
            int moved = r.Chance(0.6) ? r.Pick(leaves.ToArray()) : r.Pick(holders.Skip(1).ToArray());
            int to = r.Pick(holders.Where(h => !Below(parents, h, moved)).ToArray());
            parents[moved] = to;
            step["parent"] = new JsonArray(new JsonArray(moved, to));
        }
        if (r.Chance(0.06)) step["dirty"] = new JsonArray(r.Int(0, nodes.Count - 1));
        var ops = new JsonArray();
        for (int k = r.Pick(0, 1, 1, 2, 3); k > 0; k--)
        {
            var part = r.Pick(parts.ToArray());
            JsonArray Op(string member, JsonNode? arg) => new(part.Node, part.Index, member, arg);
            JsonArray At(JsonArray op)
            {
                op[1] = part.Index;
                return op;
            }
            switch (part.T)
            {
                case "Image" or "RawImage" when r.Chance(0.15):
                    ops.Add(Op("maskable", r.Chance(0.5)));
                    break;
                case "Image" when r.Chance(0.2):
                    ops.Add(Op(r.Pick("sprite", "overrideSprite"), r.Int(-1, sprites - 1)));
                    break;
                case "Image":
                    ops.Add(At(MeshGen.ImageOp(r, part.Node, sprites)));
                    break;
                case "RawImage":
                    ops.Add(At(MeshGen.RawOp(r, part.Node, textures)));
                    break;
                case "Shadow" or "Outline":
                    ops.Add(r.Int(0, 3) switch { < 2 => Op("effectDistance", MeshGen.Distance(r)), 2 => Op("effectColor", MeshGen.Color(r)), _ => Op("useGraphicAlpha", r.Chance(0.5)) });
                    break;
                case "RectMask2D":
                    ops.Add(r.Chance(0.5) ? Op("padding", ClipGen.Padding(r)) : Op("softness", ClipGen.Softness(r)));
                    break;
                case "CanvasGroup":
                    ops.Add(Op("alpha", F(r.Pick(1f, 0.5f, 0f, 0f))));
                    break;
            }
        }
        if (ops.Count > 0) step["ops"] = ops;
        if (r.Chance(0.3)) step["moved"] = false;
        return step;
    }
}
