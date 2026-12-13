using System.Reflection;
using System.Text;
using System.Text.Json;
using System.Text.Json.Nodes;
using UiNative;
using UnityEngine;
using UnityEngine.UI;

namespace UiOracle;

/// <summary>
/// A graphic's mesh: `Graphic.DoMeshGeneration` called directly on every Graphic, the static VertexHelper read
/// back stream by stream. `pre.textures` / `pre.sprites` are assets fields name by index. A step is the uGUI
/// step plus `ops` (property writes); no frame runs. A pass records, per Graphic, its mesh, then one state
/// record per Image and Shadow.
/// </summary>
internal sealed class MeshKind : IKind
{
    const BindingFlags Any = BindingFlags.Instance | BindingFlags.Static | BindingFlags.Public | BindingFlags.NonPublic;

    /// A larger mesh says nothing a smaller one does not, and bloats the vectors.
    const int MaxVertices = 400;

    static readonly MethodInfo Generate = typeof(Graphic).GetMethod("DoMeshGeneration", Any)!;
    static readonly FieldInfo Helper = typeof(Graphic).GetField("s_VertexHelper", Any)!;

    static Type Type(string name) => name is "Canvas" ? typeof(Canvas) : ControlKind.Type(name);

    public JsonArray Run(JsonElement scenario)
    {
        var pre = scenario.GetProperty("pre");
        var scene = Scene.Build(pre.GetProperty("nodes"), Type, s => Assets(s, pre));
        scene.Activate();
        var post = new JsonArray { Pass(scene) };
        foreach (var step in scenario.GetProperty("steps").EnumerateArray())
        {
            UguiKind.Apply(scene, step);
            if (step.TryGetProperty("ops", out var ops))
            {
                foreach (var op in ops.EnumerateArray()) ControlKind.Op(scene, scene.Components[op[0].GetInt32()][op[1].GetInt32()], op[2].GetString()!, op[3]);
            }
            post.Add(Pass(scene));
        }
        return post;
    }

    static Vector4 Vec4(JsonElement e) => new(Floats.Decode(e[0]), Floats.Decode(e[1]), Floats.Decode(e[2]), Floats.Decode(e[3]));

    internal static void Assets(Scene scene, JsonElement pre)
    {
        var textures = new List<UnityEngine.Object>();
        foreach (var t in pre.GetProperty("textures").EnumerateArray())
            textures.Add(Sprites.Texture(t.GetProperty("size")[0].GetInt32(), t.GetProperty("size")[1].GetInt32(), Scene.Vec(t.GetProperty("texel")), (TextureWrapMode)t.GetProperty("wrap").GetInt32()));
        var sprites = new List<UnityEngine.Object>();
        foreach (var s in pre.GetProperty("sprites").EnumerateArray())
        {
            var rect = Vec4(s.GetProperty("rect"));
            var model = new NSprite
            {
                Rect = new Rect(rect.x, rect.y, rect.z, rect.w),
                Border = Vec4(s.GetProperty("border")),
                Pivot = Scene.Vec(s.GetProperty("pivot")),
                PixelsPerUnit = Floats.Decode(s.GetProperty("ppu")),
                OuterUv = Vec4(s.GetProperty("outer")),
                InnerUv = Vec4(s.GetProperty("inner")),
                Padding = Vec4(s.GetProperty("padding")),
                Packed = s.GetProperty("packed").GetBoolean(),
            };
            int texture = s.GetProperty("texture").GetInt32();
            sprites.Add(Sprites.Create(model, texture >= 0 ? (Texture2D)textures[texture] : null!));
        }
        scene.Assets[typeof(Texture)] = textures;
        scene.Assets[typeof(Sprite)] = sprites;
    }

    static JsonArray Pass(Scene scene)
    {
        var pass = new JsonArray();
        foreach (var c in scene.Components.SelectMany(list => list))
        {
            if (c is Graphic g)
            {
                Generate.Invoke(g, null);
                pass.Add(Mesh((VertexHelper)Helper.GetValue(null)!));
            }
            if (State(c) is { } state) pass.Add(state);
        }
        return pass;
    }

    internal static string? State(Component c)
    {
        switch (c)
        {
            case Image i:
                var amount = (float)Scene.Field(typeof(Image), "m_FillAmount")!.GetValue(i)!;
                return Floats.Hex(i.preferredWidth) + Floats.Hex(i.preferredHeight) + Floats.Hex(i.pixelsPerUnit) + Floats.Hex(amount) + Floats.Hex(i.pixelsPerUnitMultiplier) + (i.hasBorder ? '1' : '0') + i.fillOrigin;
            case Shadow s:
                return Floats.Hex(s.effectDistance.x) + Floats.Hex(s.effectDistance.y);
            default:
                return null;
        }
    }

    static List<T> Stream<T>(VertexHelper vh, string field) => (List<T>?)typeof(VertexHelper).GetField(field, Any)!.GetValue(vh) ?? [];

    /// `<vertices>;<indices>;P…;C…;0…` then, only when some vertex differs from AddVert's default, `;1…`, `;2…`, `;3…`, `;N…`, `;T…`.
    internal static string Mesh(VertexHelper vh)
    {
        var positions = Stream<Vector3>(vh, "m_Positions");
        if (positions.Count > MaxVertices) throw new InvalidOperationException($"a mesh of {positions.Count} vertices is past what a vector holds");
        var s = new StringBuilder();
        s.Append(positions.Count).Append(';').AppendJoin(',', Stream<int>(vh, "m_Indices")).Append(";P");
        foreach (var p in positions) s.Append(Floats.Hex(p.x)).Append(Floats.Hex(p.y)).Append(Floats.Hex(p.z));
        s.Append(";C");
        foreach (var c in Stream<Color32>(vh, "m_Colors")) s.Append(c.r.ToString("x2")).Append(c.g.ToString("x2")).Append(c.b.ToString("x2")).Append(c.a.ToString("x2"));
        Vec4s(s, "0", Stream<Vector4>(vh, "m_Uv0S"), null);
        Vec4s(s, "1", Stream<Vector4>(vh, "m_Uv1S"), default(Vector4));
        Vec4s(s, "2", Stream<Vector4>(vh, "m_Uv2S"), default(Vector4));
        Vec4s(s, "3", Stream<Vector4>(vh, "m_Uv3S"), default(Vector4));
        Vec4s(s, "N", Stream<Vector3>(vh, "m_Normals").Select(n => new Vector4(n.x, n.y, n.z, 0f)).ToList(), new Vector4(0f, 0f, -1f, 0f), 3);
        Vec4s(s, "T", Stream<Vector4>(vh, "m_Tangents"), new Vector4(1f, 0f, 0f, -1f));
        return s.ToString();
    }

    static void Vec4s(StringBuilder s, string tag, List<Vector4> values, Vector4? standard, int width = 4)
    {
        static string Bits(Vector4 v, int width) => string.Concat(new[] { v.x, v.y, v.z, v.w }.Take(width).Select(Floats.Hex));
        if (standard is { } d && values.All(v => Bits(v, 4) == Bits(d, 4))) return;
        s.Append(';').Append(tag);
        foreach (var v in values) s.Append(Bits(v, width));
    }
}
