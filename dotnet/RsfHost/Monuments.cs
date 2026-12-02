using System.Text.Json;
using Rsf.Standin;
using UnityEngine;

namespace RsfHost;

/// `TerrainMeta.Path` with its monuments (Monuments, Landmarks) from the server map's truth
/// `monuments.<size>.<seed>.json`, in vanilla's list order: one MonumentInfo proxy each, on a
/// GameObject named by the prefab path and posed as in the world, so `FindObjectsOfType<MonumentInfo>()`
/// finds them too. No world or no file: none. TODO: dungeon cells/links, roads and rails (lists stay empty).
static class Monuments
{
    public static void Load(string truthDir, string? world)
    {
        var path = (TerrainPath)Proxy.Create(typeof(TerrainPath));
        TerrainMeta.Path = path;
        RsfWorld.Created.Add(path);
        if (world == null) return;
        var file = Path.Combine(truthDir, $"monuments.{world}.json");
        if (!File.Exists(file)) { Host.Warn($"no {file}: TerrainMeta.Path.Monuments stays empty"); return; }
        using var doc = JsonDocument.Parse(File.ReadAllBytes(file));
        foreach (var m in doc.RootElement.GetProperty("monuments").EnumerateArray())
        {
            if (Proxy.Create(typeof(MonumentInfo)) is not MonumentInfo info) continue;
            var go = new GameObject(m.GetProperty("name").GetString() ?? "");
            go.Attach(info);
            go.transform.position = Vec(m.GetProperty("position"));
            go.transform.rotation = Rot(m.GetProperty("rotation"));
            info.Type = (MonumentType)m.GetProperty("type").GetInt32();
            info.Tier = (MonumentTier)m.GetProperty("tier").GetInt32();
            info.Bounds = new Bounds(Vec(m.GetProperty("boundsCenter")), Vec(m.GetProperty("boundsSize")));
            info.IsSafeZone = m.GetProperty("isSafeZone").GetBoolean();
            info.AllowPatrolHeliCrash = m.TryGetProperty("allowPatrolHeliCrash", out var crash) && crash.GetBoolean();
            // Truth before displayToken/displayEnglish: an empty phrase, never null.
            info.displayPhrase = new Translate.Phrase(Str(m, "displayToken"), Str(m, "displayEnglish"));
            path.Monuments.Add(info);
            path.Landmarks.Add(info);
        }
    }

    static float F(JsonElement e, string k) => e.GetProperty(k).GetSingle();
    static string Str(JsonElement e, string k) => e.TryGetProperty(k, out var v) && v.ValueKind == JsonValueKind.String ? v.GetString()! : "";
    static Vector3 Vec(JsonElement e) => new(F(e, "x"), F(e, "y"), F(e, "z"));
    static Quaternion Rot(JsonElement e) => new(F(e, "x"), F(e, "y"), F(e, "z"), F(e, "w"));
}
