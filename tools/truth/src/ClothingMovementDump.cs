using System.Collections.Generic;

namespace Rsf.Truth
{
    /// <summary>
    /// clothingmovement.json: every ClothingMovementProperties an ItemModWearable references, keyed by
    /// items.json's reference form (`ClothingMovementProperties:&lt;name&gt;`), with its serialized fields.
    /// </summary>
    internal static class ClothingMovementDump
    {
        public static void ClothingMovement(Out o)
        {
            var ser = new Ser(maxDepth: 2, maxList: 64);
            var assets = Out.Obj();
            foreach (var def in ItemManager.itemList)
            {
                var w = def != null ? def.GetComponent<ItemModWearable>() : null;
                var m = w != null ? w.movementProperties : null;
                if (m == null) continue;
                var key = Ser.Ref(m);
                if (!assets.ContainsKey(key)) assets[key] = ser.Fields(m);
            }
            var tree = Out.Obj();
            tree["assets"] = assets;
            o.Write("clothingmovement.json", tree, assets.Count);
        }
    }
}
