using System;
using System.Diagnostics;
using System.IO;
using System.Reflection;
using System.Runtime.CompilerServices;
using System.Runtime.InteropServices;

namespace Rsf.Bridge
{
    /// <summary>
    /// Measures what the bridge design depends on, inside the real server process: call overhead
    /// per binding style, batched struct transfer, panic containment and shadow-copy reload.
    /// See docs/archive/spike/INTEROP-SPIKE.md.
    /// </summary>
    internal static unsafe class InteropSpike
    {
        private const long Calls = 10_000_000;
        private const int Reps = 7;
        private const int BatchLen = 10_000;
        private const int BatchCalls = 2_000;

        private delegate int AddFn(int a, int b);

        private static long _sink;

        public static void Run(SpikeReport report, string primary, string nativeDir)
        {
            Action<string, object> Put = report.Put;

            Put("runtime", MonoDisplayName());
            Put("clrVersion", Environment.Version.ToString());
            Put("os", RuntimeInformation.OSDescription);
            Put("pointerSize", IntPtr.Size);
            Put("highResTimer", Stopwatch.IsHighResolution);

            using (var host = RsfHost.Load(primary))
            {
                Put("abi", host.AbiVersion());
                MeasureCalls(host, Put);
                MeasureBatch(host, Put);
                Put("panicProbe", host.PanicProbe());
                Put("aliveAfterPanic", host.Add(2, 2) == 4);
            }
            MeasureReload(primary, nativeDir, Put);
        }

        private static void MeasureCalls(RsfHost host, Action<string, object> put)
        {
            put("nsManagedCall", Median(() => { long s = 0; for (var i = 0; i < Calls; i++) s += ManagedAdd(i, 1); return s; }, Calls));

            var add = host.Add;
            put("nsFnPtrCall", Median(() => { long s = 0; for (var i = 0; i < Calls; i++) s += add(i, 1); return s; }, Calls));

            var fn = Marshal.GetDelegateForFunctionPointer<AddFn>(host.Lib.Symbol("rsf_add"));
            put("nsDelegateCall", Median(() => { long s = 0; for (var i = 0; i < Calls; i++) s += fn(i, 1); return s; }, Calls));

            // DllImport resolves "rsf_host" to the module already loaded under that base name.
            try
            {
                put("nsDllImportCall", Median(() => { long s = 0; for (var i = 0; i < Calls; i++) s += RsfHostImports.rsf_add(i, 1); return s; }, Calls));
            }
            catch (Exception ex)
            {
                put("nsDllImportCall", "error: " + ex.GetType().Name + ": " + ex.Message);
            }
        }

        private static void MeasureBatch(RsfHost host, Action<string, object> put)
        {
            var items = new EntityPos[BatchLen];
            for (var i = 0; i < items.Length; i++)
                items[i] = new EntityPos { Id = (ulong)i, X = i, Y = 1f, Z = -i, Flags = 0 };

            var sum = host.SumPositions;
            double native;
            fixed (EntityPos* p = items) native = sum(p, (nuint)items.Length);
            put("batchSumMatches", Math.Abs(native - ManagedSum(items)) < 1e-6);

            put("nsBatchCallNative", Median(() =>
            {
                double s = 0;
                for (var c = 0; c < BatchCalls; c++)
                    fixed (EntityPos* p = items) s += sum(p, (nuint)items.Length);
                return (long)s;
            }, BatchCalls));
            put("nsBatchCallManaged", Median(() =>
            {
                double s = 0;
                for (var c = 0; c < BatchCalls; c++) s += ManagedSum(items);
                return (long)s;
            }, BatchCalls));
            put("batchLen", BatchLen);
        }

        /// <summary>Shadow copies are the hot-reload path: two copies must hold independent statics and unload cleanly.</summary>
        private static void MeasureReload(string primary, string nativeDir, Action<string, object> put)
        {
            var shadowDir = Path.Combine(nativeDir, "shadow");
            Directory.CreateDirectory(shadowDir);
            var a = ShadowCopy(primary, shadowDir);
            var b = ShadowCopy(primary, shadowDir);

            var sw = Stopwatch.StartNew();
            var hostA = RsfHost.Load(a);
            put("msShadowLoad", sw.Elapsed.TotalMilliseconds);

            var a1 = hostA.BumpCounter();
            var a2 = hostA.BumpCounter();
            var hostB = RsfHost.Load(b);
            var b1 = hostB.BumpCounter();
            put("reloadCountersIndependent", a1 == 1 && a2 == 2 && b1 == 1);

            put("reloadFreeA", hostA.Lib.Free());
            put("reloadBAliveAfterFreeA", hostB.BumpCounter() == 2);
            put("reloadFreeB", hostB.Lib.Free());
            put("reloadDeletedShadows", TryDelete(a) & TryDelete(b));
        }

        private static string ShadowCopy(string primary, string shadowDir)
        {
            var dest = Path.Combine(shadowDir,
                Path.GetFileNameWithoutExtension(primary) + "." + Guid.NewGuid().ToString("N") + Path.GetExtension(primary));
            File.Copy(primary, dest);
            return dest;
        }

        private static bool TryDelete(string path)
        {
            try { File.Delete(path); return true; }
            catch { return false; }
        }

        internal static double Median(Func<long> run, long ops)
        {
            _sink += run();
            var samples = new double[Reps];
            for (var r = 0; r < Reps; r++)
            {
                var sw = Stopwatch.StartNew();
                _sink += run();
                samples[r] = sw.Elapsed.TotalMilliseconds * 1e6 / ops;
            }
            Array.Sort(samples);
            return samples[Reps / 2];
        }

        [MethodImpl(MethodImplOptions.NoInlining)]
        private static int ManagedAdd(int a, int b) => a + b;

        private static double ManagedSum(EntityPos[] items)
        {
            double s = 0;
            for (var i = 0; i < items.Length; i++) s += items[i].X + items[i].Y + items[i].Z;
            return s;
        }

        internal static string NativeFileName(string stem) =>
            RuntimeInformation.IsOSPlatform(OSPlatform.Windows) ? stem + ".dll" : "lib" + stem + ".so";

        private static string MonoDisplayName()
        {
            var mono = Type.GetType("Mono.Runtime");
            var method = mono?.GetMethod("GetDisplayName", BindingFlags.NonPublic | BindingFlags.Static);
            return method?.Invoke(null, null) as string ?? "not mono";
        }
    }
}
