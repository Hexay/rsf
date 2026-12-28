using System;
using System.Collections.Generic;
using System.Linq;
using System.Reflection;
using HarmonyLib;
using Rsf.Tap;
using Xunit;

/// RealReadTap's transpilers over the game's own IL: every clock read of the recorded calls goes through the tap.
public class RealReadTests
{
    private static int Redirected(MethodInfo m, Func<IEnumerable<CodeInstruction>, IEnumerable<CodeInstruction>> transpiler, string to)
    {
        var ours = AccessTools.Method(typeof(RealReadTap), to);
        return transpiler(PatchProcessor.GetOriginalInstructions(m)).Count(c => c.Calls(ours));
    }

    [Fact]
    public void EveryClockReadOfTheBagCallsIsRecorded()
    {
        Assert.Equal(6, Redirected(RealReadTap.SetBagTimer, RealReadTap.ReadTranspiler, nameof(RealReadTap.Read)));
        Assert.Equal(1, Redirected(RealReadTap.GetUnlockSeconds, RealReadTap.ReadTranspiler, nameof(RealReadTap.Read)));
        Assert.Equal(2, Redirected(RealReadTap.UnlockSeconds, RealReadTap.ReadTranspiler, nameof(RealReadTap.Read)));
    }

    [Fact]
    public void TheTeamSendReadsItsLifetimeOnce() =>
        Assert.Equal(1, Redirected(RealReadTap.TeamUpdate, RealReadTap.TeamTranspiler, nameof(RealReadTap.TeamLifetime)));
}
