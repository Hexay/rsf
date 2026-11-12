using System;
using System.Collections.Concurrent;
using System.Collections.Generic;

namespace Rsf.Standin
{
    /// <summary>Builds the exception every generated stand-in member throws and records which members were hit.</summary>
    public static class NotImpl
    {
        static readonly ConcurrentDictionary<string, byte> hits = new();

        public static ICollection<string> Hits => hits.Keys;

        public static void Clear() => hits.Clear();

        public static NotImplementedException Of(string member)
        {
            hits.TryAdd(member, 0);
            return new NotImplementedException("rsf stand-in: " + member);
        }

        public static NotImplementedException Get(string field) => Of(field + " (get)");

        public static NotImplementedException Set(string field) => Of(field + " (set)");
    }

    /// <summary>
    /// Argument of the hidden chaining constructor every generated class has; hand-written impls construct
    /// objects without throwing through it, e.g. <c>new BasePlayer(default(Chain))</c>.
    /// </summary>
    public struct Chain { }
}
