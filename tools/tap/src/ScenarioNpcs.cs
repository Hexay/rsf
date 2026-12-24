using System;
using System.Linq;
using HarmonyLib;
using UnityEngine;

namespace Rsf.Tap
{
    /// <summary>
    /// `rsf.dumpnpc`: the NPC world check's dump (docs/server/NPCS.md § Live brains) — one line per
    /// live HumanNPC / ScarecrowNPC with a brain, by net id: `[rsf-tap] npc <netid> <type> <pos bits
    /// ×3> <state> <container> <health bits> <target netid or 0>` (target = Memory.Entity slot 0).
    /// </summary>
    internal static class ScenarioNpcs
    {
        private static readonly System.Reflection.FieldInfo ContainerId = AccessTools.Field(typeof(BaseAIBrain), "currentStateContainerID");

        private static uint Bits(float f) => BitConverter.ToUInt32(BitConverter.GetBytes(f), 0);

        private static BaseAIBrain BrainOf(BaseEntity e) => e switch
        {
            HumanNPC h => h.Brain,
            ScarecrowNPC s => s.Brain,
            _ => null,
        };

        public static void Dump(ConsoleSystem.Arg arg)
        {
            var n = 0;
            var live = BaseNetworkable.serverEntities.OfType<BaseEntity>().Where(e => !e.IsDestroyed && BrainOf(e) != null).OrderBy(e => e.net.ID.Value);
            foreach (var e in live)
            {
                var b = BrainOf(e);
                var p = e.transform.position;
                var state = b.CurrentState == null ? -1 : (int)b.CurrentState.StateType;
                var target = b.Events?.Memory.Entity.Get(0);
                var health = (e as BaseCombatEntity)?.health ?? 0f;
                Debug.Log($"[rsf-tap] npc {e.net.ID.Value} {e.GetType().Name} 0x{Bits(p.x):x8} 0x{Bits(p.y):x8} 0x{Bits(p.z):x8} {state} {(int)ContainerId.GetValue(b)} 0x{Bits(health):x8} {(target != null && target.net != null ? target.net.ID.Value : 0)}");
                n++;
            }
            arg.ReplyWith($"rsf.dumpnpc {n}");
        }

        /// `RustNavDoorGates.ReassertInBounds` as `IndependantNavmesh.Rebuild` calls it, over a box round a tagged entity.
        public static void Reassert(ConsoleSystem.Arg arg)
        {
            var e = Scenario.Find(arg.GetString(0));
            if (e == null) { arg.ReplyWith("rsf.reassert: no " + arg.GetString(0)); return; }
            var at = e.transform.position + new Vector3(arg.GetFloat(1), arg.GetFloat(2), arg.GetFloat(3));
            Rust.Ai.Gen2.Nav.RustNavDoorGates.ReassertInBounds(new Bounds(at, new Vector3(arg.GetFloat(4), arg.GetFloat(5), arg.GetFloat(6))));
            arg.ReplyWith("rsf.reassert ok");
        }
    }
}
