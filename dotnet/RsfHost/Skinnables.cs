using System.Reflection;
using System.Text.Json;

namespace RsfHost;

/// `Skinnable.All` from truth skinnables.json (vanilla loads skinnables.preload.bundle in
/// GameManifest.LoadAssets), so `Rust.Workshop.Approved` and `Skinnable.FindFor*` work. Asset
/// references (prefabs, meshes, materials) stay null. Reflection: Skinnable lives in the real Rust.Workshop.
static class Skinnables
{
    public static void Load(string path)
    {
        if (!File.Exists(path)) { Host.Warn($"no {Path.GetFileName(path)}: Skinnable.All stays null (Rust.Workshop.Approved throws)"); return; }
        var type = Type.GetType("Skinnable, Rust.Workshop", throwOnError: true)!;
        var group = type.GetNestedType("Group")!;
        using var doc = JsonDocument.Parse(File.ReadAllBytes(path));
        var rows = doc.RootElement.GetProperty("skinnables").EnumerateArray().ToList();
        var all = Array.CreateInstance(type, rows.Count);
        for (var i = 0; i < rows.Count; i++)
        {
            var r = rows[i];
            var s = (UnityEngine.Object)Activator.CreateInstance(type)!;
            s.name = r.GetProperty("asset").GetString();
            Set(s, "Name", Str(r, "name"));
            Set(s, "ItemName", Str(r, "itemName"));
            Set(s, "EntityPrefabName", Str(r, "entityPrefabName"));
            Set(s, "EntityFemalePrefabName", Str(r, "entityFemalePrefabName"));
            Set(s, "ViewmodelPrefabName", Str(r, "viewmodelPrefabName"));
            Set(s, "MeshDownloadPaths", r.GetProperty("meshDownloadPaths").EnumerateArray().Select(e => e.GetString()).ToArray());
            var category = type.GetField("Category")!;
            category.SetValue(s, Enum.ToObject(category.FieldType, r.GetProperty("category").GetInt32()));
            Set(s, "HideInWorkshopUpload", r.GetProperty("hideInWorkshopUpload").GetBoolean());
            Set(s, "WorkshopDefaultZoom", r.GetProperty("workshopDefaultZoom").GetSingle());
            var v = r.GetProperty("workshopDefaultRotationOffset").EnumerateArray().Select(e => e.GetSingle()).ToArray();
            Set(s, "WorkshopDefaultRotationOffset", new UnityEngine.Vector3(v[0], v[1], v[2]));
            var groups = r.GetProperty("groups").EnumerateArray().ToList();
            var arr = Array.CreateInstance(group, groups.Count);
            for (var g = 0; g < groups.Count; g++)
            {
                var o = Activator.CreateInstance(group)!;
                group.GetField("Name")!.SetValue(o, Str(groups[g], "name"));
                group.GetField("MaxTextureSize")!.SetValue(o, groups[g].GetProperty("maxTextureSize").GetInt32());
                arr.SetValue(o, g);
            }
            Set(s, "Groups", arr);
            all.SetValue(s, i);
        }
        type.GetField("All", BindingFlags.Public | BindingFlags.Static)!.SetValue(null, all);
    }

    static string? Str(JsonElement r, string k) => r.GetProperty(k).ValueKind == JsonValueKind.Null ? null : r.GetProperty(k).GetString();

    static void Set(object o, string field, object? value) => o.GetType().GetField(field)!.SetValue(o, value);
}
