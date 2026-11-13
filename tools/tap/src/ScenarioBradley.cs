using System.Collections.Generic;
using System.Linq;
using HarmonyLib;
using UnityEngine;

namespace Rsf.Tap
{
    /// <summary>
    /// BradleyAPC's part of `rsf.dumpev` (docs/server/BRADLEY.md): `name=value` tokens of its path,
    /// drive, aim and weapon state, the body's velocity, the current path's points, the patrol path's
    /// interest nodes, the target list and the turret parts' local rotations. rsf-server's
    /// `events::bradley::dump` writes the same names in the same order.
    /// </summary>
    internal static class ScenarioBradley
    {
        private static readonly string[] Fields =
        {
            "currentPathIndex", "pathLooping", "destination", "finalDestination", "throttle", "turning", "leftThrottle",
            "rightThrottle", "brake", "nextPatrolTime", "nextEngagementPathTime", "currentSpeedZoneLimit", "turretAimVector",
            "desiredAimVector", "topTurretAimVector", "desiredTopTurretAimVector", "mainGunTarget", "nextFireTime", "numBursted",
            "nextCoaxTime", "numCoaxBursted", "nextTopTurretTime", "numberOfScientistsToSpawn",
        };

        private static string F(object v) => ScenarioHeli.Fmt(v);

        private static object Get(BradleyAPC b, string name) => AccessTools.Field(typeof(BradleyAPC), name).GetValue(b);

        private static string Points(IEnumerable<Vector3> ps)
        {
            var s = string.Join(";", ps.Select(p => F(p)));
            return s.Length == 0 ? "-" : s;
        }

        /// <summary>`crew=mounting,deployed,deploying,active,mounted,spawnedGroups` once any of it is set.</summary>
        private static string Crew(BradleyAPC b)
        {
            bool B(string n) => (bool)Get(b, n);
            var active = ((List<ScientistNPC>)Get(b, "activeScientists")).Count(s => s != null);
            var mounted = ((List<GameObjectRef>)Get(b, "mountedScientistPrefabs")).Count;
            var spawned = string.Concat(b.ScientistSpawns.Select(g => g.Spawned ? "1" : "0"));
            if (!B("mountingScientists") && !B("inDeployedState") && !B("deployingScientists") && active == 0 && mounted == 0 && !spawned.Contains('1'))
                return null;
            return $"crew={B("mountingScientists")},{B("inDeployedState")},{B("deployingScientists")},{active},{mounted},{spawned}";
        }

        public static string Extra(BradleyAPC b)
        {
            var t = new List<string> { ScenarioHeli.Tokens(b, "", Fields) };
            t.Add($"vel={F(b.myRigidBody.linearVelocity)} health={F(b.health)}");
            t.Add($"path={Points((List<Vector3>)Get(b, "currentPath") ?? new List<Vector3>())}");
            // the tap's mscorlib has no ReadOnlySpan: RuntimePath's backing list instead of InterestNodes
            var patrol = Get(b, "patrolPath");
            var nodes = patrol == null ? null : AccessTools.Field(patrol.GetType(), "interestNodes")?.GetValue(patrol) as System.Collections.IEnumerable;
            var interest = new List<Vector3>();
            if (nodes != null) foreach (IAIPathInterestNode n in nodes) interest.Add(n.Position);
            t.Add($"interest={Points(interest)}");
            var targets = ((List<BradleyAPC.TargetInfo>)Get(b, "targetList")).Select(x =>
                $"{F(x.entity)}:{F(x.lastSeenTime)}:{F(x.damageReceivedFrom)}:{F(x.lastSeenPosition)}");
            var ts = string.Join(";", targets);
            t.Add($"targets={(ts.Length == 0 ? "-" : ts)}");
            t.Add($"turret={F(b.mainTurret.localRotation)} cannon={F(b.CannonPitch.localRotation)} coax={F(b.coaxPitch.localRotation)} " +
                  $"topyaw={F(b.topTurretYaw.localRotation)} toppitch={F(b.topTurretPitch.localRotation)}");
            var crew = Crew(b);
            if (crew != null) t.Add(crew);
            return string.Join(" ", t);
        }
    }
}
