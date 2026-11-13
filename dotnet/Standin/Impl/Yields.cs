using System;
using Rsf.Standin;

// Coroutine yields Behaviours.Tick understands: WaitForSeconds on the server clock, custom yields by keepWaiting.
namespace UnityEngine
{
    public sealed partial class WaitForSeconds
    {
        public WaitForSeconds(float seconds) : base(default(Chain)) { m_Seconds = seconds; }
    }

    // Both resume on the next frame, as any yield Behaviours.Tick does not know.
    public sealed partial class WaitForEndOfFrame
    {
        public WaitForEndOfFrame() : base(default(Chain)) { }
    }

    public sealed partial class WaitForFixedUpdate
    {
        public WaitForFixedUpdate() : base(default(Chain)) { }
    }

    public sealed partial class WaitUntil
    {
        public WaitUntil(Func<bool> predicate) : base(default(Chain)) { m_Predicate = predicate; }
        public override bool keepWaiting => !m_Predicate();
    }

    public sealed partial class WaitWhile
    {
        public WaitWhile(Func<bool> predicate) : base(default(Chain)) { m_Predicate = predicate; }
        public override bool keepWaiting => m_Predicate();
    }
}
