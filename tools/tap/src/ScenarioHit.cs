using System;

namespace Rsf.Tap
{
    /// <summary>
    /// `rsf.hit <tag> <attacker> <amount> <DamageType> [bone]`: `OnAttacked` with a
    /// `HitInfo(attacker, target, type, amount, target position)`, `HitBone = StringPool.Get(bone)` —
    /// an attacked entity with its initiator and hit bone (the patrol heli's danger zones and weakspots).
    /// </summary>
    internal static class ScenarioHit
    {
        public static void Hit(ConsoleSystem.Arg arg)
        {
            var target = Scenario.Find(arg.GetString(0));
            var attacker = Scenario.Find(arg.GetString(1));
            if (target == null) { arg.ReplyWith("rsf.hit: no " + arg.GetString(0)); return; }
            var type = (Rust.DamageType)Enum.Parse(typeof(Rust.DamageType), arg.GetString(3), true);
            var info = new HitInfo(attacker, target, type, arg.GetFloat(2), target.transform.position);
            var bone = arg.GetString(4);
            if (!string.IsNullOrEmpty(bone)) info.HitBone = StringPool.Get(bone);
            target.OnAttacked(info);
            arg.ReplyWith($"rsf.hit {target.net.ID.Value} -> {info.HitBone}");
        }
    }
}
