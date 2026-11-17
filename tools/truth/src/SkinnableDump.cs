using System.Collections.Generic;
using System.Linq;

namespace Rsf.Truth
{
    /// <summary>
    /// skinnables.json: `Skinnable.All` (Rust.Workshop, loaded from skinnables.preload.bundle), the
    /// data `Rust.Workshop.Approved` resolves skins against. Asset references are kept as names.
    /// </summary>
    internal static class SkinnableDump
    {
        public static void Skinnables(Out o)
        {
            var all = Skinnable.All ?? new Skinnable[0];
            var rows = new List<object>();
            foreach (var s in all)
            {
                if (s == null) continue;
                var r = Out.Obj();
                r["asset"] = s.name;
                r["name"] = s.Name;
                r["itemName"] = s.ItemName;
                r["entityPrefabName"] = s.EntityPrefabName;
                r["entityFemalePrefabName"] = s.EntityFemalePrefabName;
                r["viewmodelPrefabName"] = s.ViewmodelPrefabName;
                r["meshDownloadPaths"] = s.MeshDownloadPaths?.ToList() ?? new List<string>();
                r["category"] = (int)s.Category;
                r["categoryName"] = s.Category.ToString();
                r["hideInWorkshopUpload"] = s.HideInWorkshopUpload;
                r["workshopDefaultZoom"] = s.WorkshopDefaultZoom;
                var v = s.WorkshopDefaultRotationOffset;
                r["workshopDefaultRotationOffset"] = new List<object> { v.x, v.y, v.z };
                r["groups"] = (s.Groups ?? new Skinnable.Group[0]).Select(g =>
                {
                    var gr = Out.Obj();
                    gr["name"] = g.Name;
                    gr["maxTextureSize"] = g.MaxTextureSize;
                    gr["material"] = g.Material != null ? g.Material.name : null;
                    return (object)gr;
                }).ToList();
                rows.Add(r);
            }
            var root = Out.Obj();
            root["skinnables"] = rows;
            root["approvedCount"] = Rust.Workshop.Approved.All.Count;
            o.Write("skinnables.json", root, rows.Count);
        }
    }
}
