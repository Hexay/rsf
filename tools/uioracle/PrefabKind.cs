using System.Reflection;
using System.Text.Json;
using System.Text.Json.Nodes;
using TMPro;
using UiNative;
using UnityEngine;
using UnityEngine.Events;
using UnityEngine.UI;

namespace UiOracle;

/// <summary>
/// A UI prefab of the install as rsf-uiload exports it (`uiprefab export`): the hierarchy, the ported components and
/// their serialized values, `pre.styles` as in `writes`. Node 0 is the root canvas; its `scaler` is the CanvasScaler beside it.
/// A pass = a frame at the new screen (the scaler writes the scale factor), node 0 resized to screen / scaleFactor and
/// scaled by it (what the native Canvas does to its RectTransform: our model), a frame, then UguiKind's record per node.
/// </summary>
internal sealed class PrefabKind : IKind
{
    const BindingFlags Declared = BindingFlags.Instance | BindingFlags.Public | BindingFlags.NonPublic | BindingFlags.DeclaredOnly;

    static readonly Lazy<Assembly> RustUi = new(() => Assembly.Load("Rust.UI"));

    public JsonArray Run(JsonElement scenario)
    {
        try
        {
            return Layout(scenario);
        }
        catch (Exception e) when (Cause(e) is NotSupportedException or ArgumentException or MissingMethodException)
        {
            // Runner ends the whole run on these; a prefab the stand-in cannot hold is one dropped scenario.
            throw new InvalidOperationException("not modelled: " + Cause(e).Message);
        }
    }

    static Exception Cause(Exception e)
    {
        while (e is TargetInvocationException or AggregateException && e.InnerException is { } inner) e = inner;
        return e;
    }

    static JsonArray Layout(JsonElement scenario)
    {
        var pre = scenario.GetProperty("pre");
        var nodes = pre.GetProperty("nodes");
        bool graphics = scenario.GetProperty("fn").GetString() == "Prefab.Graphics";
        var style = RustUi.Value.GetType("Rust.UI.StyleAsset", throwOnError: true)!;
        var scene = Scene.Build(nodes, WritesKind.Type, s =>
        {
            var styles = s.Assets[style] = [];
            foreach (var e in pre.GetProperty("styles").EnumerateArray())
            {
                var asset = ScriptableObject.CreateInstance(style);
                Scene.SetFields(asset, e, s);
                styles.Add(asset);
            }
            MeshKind.Assets(s, pre);
        });
        RustUi.Value.GetType("Rust.UI.RustControl")!.GetField("IsDragging", BindingFlags.Static | BindingFlags.NonPublic)!.SetValue(null, false);
        World.ScreenSize = Scene.Vec(pre.GetProperty("screen"));
        World.Dpi = 96f;
        for (int n = 0; n < scene.Objects.Count; n++)
        {
            scene.Objects[n].name = nodes[n].TryGetProperty("name", out var name) ? name.GetString()! : "";
            var declared = nodes[n].GetProperty("c");
            for (int i = 0; i < scene.Components[n].Count; i++)
            {
                var c = scene.Components[n][i];
                if (c is TMP_Text text && declared[i].TryGetProperty("text", out var shim) && shim.TryGetProperty("s", out var spacing)) text.ShimSpacingOffset = Floats.Decode(spacing);
                Events(c);
            }
        }
        if (nodes[0].TryGetProperty("scaler", out var scaler))
        {
            if (scaler.GetProperty("world").GetBoolean()) ((Canvas)scene.Objects[0].GetComponent(typeof(Canvas))).renderMode = RenderMode.WorldSpace;
            Scene.SetFields(scene.Objects[0].AddComponent(typeof(CanvasScaler)), scaler.GetProperty("f"));
        }
        // After Scene.Build: the world's reset drops it.
        Renderers.Snapshot = graphics ? () => MeshKind.Mesh((VertexHelper)typeof(Graphic).GetField("s_VertexHelper", BindingFlags.Static | BindingFlags.NonPublic)!.GetValue(null)!) : null;
        scene.Activate();
        var post = new JsonArray { Pass(scene, World.ScreenSize) };
        if (graphics) return new JsonArray { Draws(scene) };
        foreach (var step in scenario.GetProperty("steps").EnumerateArray()) post.Add(Pass(scene, Scene.Vec(step.GetProperty("screen"))));
        return post;
    }

    /// A loaded component's serialized UnityEvents exist; AddComponent leaves the ones without an initializer null.
    static void Events(Component c)
    {
        for (var t = c.GetType(); t is not null && t != typeof(MonoBehaviour); t = t.BaseType)
        {
            foreach (var f in t.GetFields(Declared).Where(f => typeof(UnityEventBase).IsAssignableFrom(f.FieldType) && !f.FieldType.IsAbstract))
            {
                if (f.GetValue(c) is null) f.SetValue(c, Activator.CreateInstance(f.FieldType));
            }
        }
    }

    /// `Prefab.Graphics`: every renderer that holds a mesh and is not culled, in scene order, as
    /// `<node>;<texture as GraphicKind numbers it>;<clip rect and softness, or ->;<mesh>` (rsf-uiload's draw list).
    static JsonArray Draws(Scene scene)
    {
        var draws = new JsonArray();
        for (int n = 0; n < scene.Components.Count; n++)
        {
            foreach (var g in scene.Components[n].OfType<MaskableGraphic>())
            {
                var (render, clip) = (Renderers.Of(g.canvasRenderer), Clips.Of(g.canvasRenderer));
                if (render.Mesh is null || render.Cull) continue;
                int texture = render.Texture is null ? -2 : scene.Assets[typeof(Texture)].FindIndex(t => ReferenceEquals(Renderers.Model(t), render.Texture));
                string clipped = clip.Enabled ? string.Concat(new[] { clip.Rect.x, clip.Rect.y, clip.Rect.width, clip.Rect.height, clip.Softness.x, clip.Softness.y }.Select(Floats.Hex)) : "-";
                draws.Add($"{n};{texture};{clipped};{render.Mesh}");
            }
        }
        return draws;
    }

    static JsonArray Pass(Scene scene, Vector2 screen)
    {
        World.ScreenSize = screen;
        World.Frame();
        var root = scene.Rect(0);
        float scale = ((Canvas)scene.Objects[0].GetComponent(typeof(Canvas))).scaleFactor;
        root.localScale = new Vector3(scale, scale, 1f);
        root.sizeDelta = new Vector2(screen.x / scale, screen.y / scale);
        return UguiKind.Pass(scene);
    }
}
