using UnityEngine;

namespace Rsf.Tap
{
    /// <summary>
    /// `rsf.stick <tag> <prefab> <target> <ox> <oy> <oz> <dx> <dy> <dz>`: a ray from the target's
    /// position + (ox, oy, oz) along (dx, dy, dz), 4 m, triggers ignored; on a hit of the target's own
    /// collider the explosive prefab spawns at the point and <c>TimedExplosive.DoStick(point, normal,
    /// target, collider)</c> runs, as ThrownWeapon's stick does (FindBoneID picks the bone).
    /// </summary>
    internal static class ScenarioStick
    {
        public static void Stick(ConsoleSystem.Arg arg)
        {
            var target = Scenario.Find(arg.GetString(2));
            if (target == null) { arg.ReplyWith("rsf.stick: no target " + arg.GetString(2)); return; }
            var from = target.transform.position + new Vector3(arg.GetFloat(3), arg.GetFloat(4), arg.GetFloat(5));
            var dir = new Vector3(arg.GetFloat(6), arg.GetFloat(7), arg.GetFloat(8)).normalized;
            if (!Physics.Raycast(from, dir, out var hit, 4f, ~0, QueryTriggerInteraction.Ignore) || hit.collider.ToBaseEntity() != target)
            {
                arg.ReplyWith("rsf.stick: the ray misses " + arg.GetString(2) + (hit.collider != null ? " (hit " + hit.collider.name + ")" : ""));
                return;
            }
            var e = GameManager.server.CreateEntity(arg.GetString(1), hit.point, Quaternion.identity) as TimedExplosive;
            if (e == null) { arg.ReplyWith("rsf.stick: not a TimedExplosive " + arg.GetString(1)); return; }
            e.Spawn();
            e.DoStick(hit.point, hit.normal, target, hit.collider);
            Scenario.Tags[arg.GetString(0)] = e;
            arg.ReplyWith($"rsf.stick {arg.GetString(0)} = {e.net.ID.Value} on {hit.collider.name} bone {e.parentBone}");
        }
    }
}
