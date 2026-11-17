using System.Text.Json;
using Rsf.Standin;

namespace RsfHost;

/// `Skinnable.All` from truth skinnables.json (vanilla loads skinnables.preload.bundle in
/// GameManifest.LoadAssets), so `Rust.Workshop.Approved` and `Skinnable.FindFor*` work. Asset
/// references (prefabs, meshes, materials) stay null.
static class Skinnables
{
    public static void Load(string path)
    {
        if (!File.Exists(path)) { Host.Warn($"no {Path.GetFileName(path)}: Skinnable.All stays null (Rust.Workshop.Approved throws)"); return; }
        using var doc = JsonDocument.Parse(File.ReadAllBytes(path));
        Skinnable.All = doc.RootElement.GetProperty("skinnables").EnumerateArray().Select(One).ToArray();
    }

    static Skinnable One(JsonElement r)
    {
        var s = (Skinnable)Proxy.Create(typeof(Skinnable));
        s.name = r.GetProperty("asset").GetString();
        s.Name = Str(r, "name");
        s.ItemName = Str(r, "itemName");
        s.EntityPrefabName = Str(r, "entityPrefabName");
        s.EntityFemalePrefabName = Str(r, "entityFemalePrefabName");
        s.ViewmodelPrefabName = Str(r, "viewmodelPrefabName");
        s.MeshDownloadPaths = r.GetProperty("meshDownloadPaths").EnumerateArray().Select(e => e.GetString()!).ToArray();
        s.Category = (Rust.Workshop.Category)r.GetProperty("category").GetInt32();
        s.HideInWorkshopUpload = r.GetProperty("hideInWorkshopUpload").GetBoolean();
        s.WorkshopDefaultZoom = r.GetProperty("workshopDefaultZoom").GetSingle();
        var v = r.GetProperty("workshopDefaultRotationOffset").EnumerateArray().Select(e => e.GetSingle()).ToArray();
        s.WorkshopDefaultRotationOffset = new UnityEngine.Vector3(v[0], v[1], v[2]);
        s.Groups = r.GetProperty("groups").EnumerateArray()
            .Select(g => new Skinnable.Group { Name = Str(g, "name"), MaxTextureSize = g.GetProperty("maxTextureSize").GetInt32() })
            .ToArray();
        return s;
    }

    static string? Str(JsonElement r, string k) => r.GetProperty(k).ValueKind == JsonValueKind.Null ? null : r.GetProperty(k).GetString();
}
