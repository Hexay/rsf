using System.Collections.Generic;
using UnityEngine;

namespace Rsf.Truth
{
    /// <summary>
    /// layers.json: the layer collision matrix. <c>collides[i]</c> has bit j set unless
    /// <c>Physics.GetIgnoreLayerCollision(i, j)</c>; <c>names[i]</c> is <c>LayerMask.LayerToName(i)</c>
    /// ("" when unnamed).
    /// </summary>
    internal static class LayerDump
    {
        public static void Layers(Out o)
        {
            var collides = new List<object>();
            var names = new List<object>();
            for (int i = 0; i < 32; i++)
            {
                uint row = 0;
                for (int j = 0; j < 32; j++)
                {
                    if (!Physics.GetIgnoreLayerCollision(i, j)) row |= 1u << j;
                }
                collides.Add(row);
                names.Add(LayerMask.LayerToName(i));
            }
            var root = Out.Obj();
            root["collides"] = collides;
            root["names"] = names;
            o.Write("layers.json", root, 32);
        }
    }
}
