using System.Reflection;
using System.Text.Json;
using System.Text.Json.Nodes;
using UiNative;
using UnityEngine;
using UnityEngine.UI;

namespace UiOracle;

/// <summary>
/// Graphics in the canvas update: every pass is one frame (layout rebuild, `ClipperRegistry.Cull`, graphic rebuild).
/// A step is the uGUI step plus `ops` and `moved`. Records the node rects, then in component order: a mask as
/// the `clip` kind records it; a graphic's dirty flags and cull after the frame, the SetMesh / SetMaterial / Clear
/// calls its renderer got in the pass, the texture and clip state it holds and the mesh it was handed in the
/// pass (`=` = the one it had, `-` = none since a Clear); an Image's and a Shadow's state as the `mesh` kind
/// records them.
/// </summary>
internal sealed class GraphicKind : IKind
{
    const BindingFlags Any = BindingFlags.Instance | BindingFlags.Static | BindingFlags.Public | BindingFlags.NonPublic;

    static readonly FieldInfo Helper = typeof(Graphic).GetField("s_VertexHelper", Any)!;

    readonly Dictionary<Graphic, (int Meshes, int Materials, int Clears, int Clips)> _seen = [];

    internal static Type Type(string name) => name switch
    {
        "Canvas" or "CanvasGroup" => typeof(Canvas).Assembly.GetType("UnityEngine." + name, throwOnError: true)!,
        "FlexGraphicTransform" => Assembly.Load("Facepunch.Flexbox").GetType("Facepunch.Flexbox." + name, throwOnError: true)!,
        _ => ControlKind.Type(name),
    };

    public JsonArray Run(JsonElement scenario)
    {
        typeof(ClipperRegistry).GetField("s_Instance", Any)!.SetValue(null, null);
        _seen.Clear();
        var pre = scenario.GetProperty("pre");
        var scene = Scene.Build(pre.GetProperty("nodes"), Type, s => MeshKind.Assets(s, pre));
        Renderers.Snapshot = () => MeshKind.Mesh((VertexHelper)Helper.GetValue(null)!);
        scene.Activate();
        var post = new JsonArray { Pass(scene, true) };
        foreach (var step in scenario.GetProperty("steps").EnumerateArray())
        {
            UguiKind.Apply(scene, step);
            if (step.TryGetProperty("ops", out var ops))
            {
                foreach (var op in ops.EnumerateArray()) ControlKind.Op(scene, scene.Components[op[0].GetInt32()][op[1].GetInt32()], op[2].GetString()!, op[3]);
            }
            post.Add(Pass(scene, !step.TryGetProperty("moved", out var moved) || moved.GetBoolean()));
        }
        return post;
    }

    static string Hex(Rect r) => Floats.Hex(r.x) + Floats.Hex(r.y) + Floats.Hex(r.width) + Floats.Hex(r.height);

    static T Get<T>(object o, Type declaring, string member) =>
        (T)(declaring.GetField(member, Any) is { } field ? field.GetValue(o) : declaring.GetProperty(member, Any)!.GetValue(o))!;

    static int Node(Scene scene, Component? c) => c == null ? -1 : scene.Objects.IndexOf(c.gameObject);

    /// A table texture by index; -1 = one made elsewhere (the white texture), -2 = none.
    static int Texture(Scene scene, NObj? texture)
    {
        if (texture is null) return -2;
        return scene.Assets[typeof(Texture)].FindIndex(t => ReferenceEquals(Renderers.Model(t), texture));
    }

    JsonArray Pass(Scene scene, bool moved)
    {
        Clips.Moved = moved;
        var pass = UguiKind.Pass(scene);
        foreach (var c in scene.Components.SelectMany(list => list))
        {
            switch (c)
            {
                case RectMask2D m:
                    var clippers = Get<List<RectMask2D>>(m, typeof(RectMask2D), "m_Clippers").Select(x => Node(scene, x));
                    pass.Add($"M{Hex(m.canvasRect)}{Hex(Get<Rect>(m, typeof(RectMask2D), "rootCanvasRect"))}{Hex(Get<Rect>(m, typeof(RectMask2D), "m_LastClipRectCanvasSpace"))}{m.softness.x},{m.softness.y};{string.Join(',', clippers)}");
                    break;
                case MaskableGraphic g:
                    var (render, clip) = (Renderers.Of(g.canvasRenderer), Clips.Of(g.canvasRenderer));
                    var was = _seen.GetValueOrDefault(g);
                    _seen[g] = (render.Meshes, render.Materials, render.Clears, clip.Calls);
                    string flags = $"{(Get<bool>(g, typeof(Graphic), "m_VertsDirty") ? 1 : 0)}{(Get<bool>(g, typeof(Graphic), "m_MaterialDirty") ? 1 : 0)}{(render.Cull ? 1 : 0)}";
                    string clipped = (clip.Enabled ? "1" + Hex(clip.Rect) : "0") + Floats.Hex(clip.Softness.x) + Floats.Hex(clip.Softness.y);
                    pass.Add($"G{flags};{render.Meshes - was.Meshes};{render.Materials - was.Materials};{render.Clears - was.Clears};{Texture(scene, render.Texture)};{Node(scene, Get<RectMask2D>(g, typeof(MaskableGraphic), "m_ParentMask"))};{clipped};{clip.Calls - was.Clips};{(render.Mesh is null ? "-" : render.Meshes == was.Meshes ? "=" : render.Mesh)}");
                    break;
            }
            if (MeshKind.State(c) is { } state) pass.Add(state);
        }
        return pass;
    }
}
