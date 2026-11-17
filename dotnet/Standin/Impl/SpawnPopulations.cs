using System;
using Rsf.Standin;

namespace Rsf.Standin
{
    public static partial class RsfWorld
    {
        /// A SpawnHandler call or field edit for the server (RsfHost/SpawnSync.cs words them).
        public static Action<string> SpawnCommand = _ => { };
    }
}

/// SpawnHandler.Instance mirrors the server's populations (RsfHost/SpawnSync.cs); its calls run
/// the server's port after the managed call.
public partial class SpawnHandler
{
    public void FillPopulations() => RsfWorld.SpawnCommand("fill");
    public void EnforceLimits(bool forceAll = false) => RsfWorld.SpawnCommand(forceAll ? "enforce 1" : "enforce 0");
}

public partial class SpawnDistribution
{
    /// The server's GetTargetCount for this distribution's population at the last refresh.
    public int rsfTarget;
}

public partial class DensitySpawnPopulation
{
    public override int GetTargetCount(SpawnDistribution distribution) => distribution?.rsfTarget ?? 0;
}
