using System;
using System.Collections.Generic;
using UnityEngine;

namespace Rsf.Truth
{
    /// <summary>
    /// bradley.json: BradleyAPC's declared fields (floats as hex, GameObjectRefs as paths) with the local
    /// pose chain of every Transform it references (turret, pitches, muzzles, eyes, COM), the entity
    /// bounds, the spawned body (EventDump.Body + ServerInit's mass frame), the server gib pieces and the
    /// main cannon shell's ServerProjectile/TimedExplosive fields (docs/server/BRADLEY.md).
    /// </summary>
    internal static class BradleyDump
    {
        private const string Path = "assets/prefabs/npc/m2bradley/bradleyapc.prefab";

        private static string H(float v) => ((uint)BitConverter.SingleToInt32Bits(v)).ToString("x8");

        private static List<object> V(Vector3 v) => new List<object> { H(v.x), H(v.y), H(v.z) };

        public static void Bradley(Out o)
        {
            var go = Game.Prefab(Path);
            var apc = go == null ? null : go.GetComponent<BradleyAPC>();
            var root = Out.Obj();
            if (apc != null)
            {
                var transforms = Out.Obj();
                root["bradley"] = HeliDump.Fields(apc, go.transform, transforms);
                root["transforms"] = transforms;
                var b = Out.Obj();
                b["center"] = V(apc.bounds.center);
                b["extents"] = V(apc.bounds.extents);
                root["bounds"] = b;
                root["body"] = Ch47Dump.Live(Path, EventDump.Body(go));
                root["gibs"] = HeliDump.Gibs(apc.servergibs);
                var shell = apc.mainCannonProjectile?.Get();
                if (shell != null)
                {
                    var none = Out.Obj();
                    root["shellProjectile"] = HeliDump.Fields(shell.GetComponent<ServerProjectile>(), shell.transform, none);
                    root["shellExplosive"] = HeliDump.Fields(shell.GetComponent<TimedExplosive>(), shell.transform, none);
                }
            }
            o.Write("bradley.json", root, apc == null ? 0 : 1);
        }
    }
}
