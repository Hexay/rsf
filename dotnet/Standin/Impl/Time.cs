using Rsf.Standin;

namespace Rsf.Standin
{
    /// The server's sim clock, set by RsfHost's frame. Vanilla's server Time.time is its frame clock; real time
    /// (realtimeSinceStartup) follows the same clock so plugin timing stays deterministic under replays.
    public static class RsfClock
    {
        public static double Now;
        public static float Delta;
        public static int Frame;
    }
}

namespace UnityEngine
{
    public partial class Time
    {
        public static float time => (float)RsfClock.Now;
        public static double timeAsDouble => RsfClock.Now;
        public static float timeSinceLevelLoad => time;
        public static double timeSinceLevelLoadAsDouble => RsfClock.Now;
        public static float unscaledTime => time;
        public static double unscaledTimeAsDouble => RsfClock.Now;
        public static float realtimeSinceStartup => time;
        public static double realtimeSinceStartupAsDouble => RsfClock.Now;
        public static float fixedTime => time;
        public static double fixedTimeAsDouble => RsfClock.Now;
        public static float fixedUnscaledTime => time;
        public static double fixedUnscaledTimeAsDouble => RsfClock.Now;
        public static float deltaTime => RsfClock.Delta;
        public static float unscaledDeltaTime => RsfClock.Delta;
        public static float smoothDeltaTime => RsfClock.Delta;
        // Bootstrap.Init sets 0.0625 on the server.
        public static float fixedDeltaTime { get; set; } = 0.0625f;
        public static float fixedUnscaledDeltaTime => fixedDeltaTime;
        public static float maximumDeltaTime { get; set; } = 1f / 3f;
        public static float timeScale { get; set; } = 1f;
        public static int frameCount => RsfClock.Frame;
        public static int renderedFrameCount => 0;
        public static bool inFixedTimeStep => false;
    }
}
