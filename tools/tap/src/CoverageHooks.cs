using System;
using System.Linq;
using System.Reflection;
using System.Threading;
using Facepunch.Rust;
using HarmonyLib;
using Network;
using UnityEngine;
using RakServer = Facepunch.Network.Raknet.Server;

namespace Rsf.Tap
{
    /// <summary>
    /// Handler coverage: one coverage.jsonl line per client RPC / console command the server handles,
    /// with the first reason it was rejected. A message is "open" from the handler's prefix to its
    /// finalizer (main thread only); guard tests, kicks and AntiHack calls in that window are
    /// attributed to it. Hook points and why: docs/net/TAP.md § Handler coverage.
    /// </summary>
    internal static class CoverageHooks
    {
        private static CoverageLog _log;
        private static int _mainThread;
        private static int _failures;

        // The open message; _kind == null between messages.
        private static string _kind, _type, _name, _reject, _verdict;
        private static Connection _conn;
        private static uint? _id;
        private static ulong? _ent;
        private static bool _handled;
        private static int _guardDepth;

        public static void Arm(Harmony h, CoverageLog log)
        {
            _log = log;
            _mainThread = Thread.CurrentThread.ManagedThreadId;
            HarmonyMethod M(string name) => new HarmonyMethod(typeof(CoverageHooks), name);
            h.Patch(AccessTools.Method(typeof(ServerMgr), "OnRPCMessage"), prefix: M(nameof(RpcPrefix)), finalizer: M(nameof(RpcFinalizer)));
            // SV_RPCMessage calls one of these only after a handler accepted the id (BaseEntity.SV_RPCMessage).
            h.Patch(AccessTools.Method(typeof(Analytics.Azure), nameof(Analytics.Azure.ShouldLogRPC)), prefix: M(nameof(HandledPrefix)));
            h.Patch(AccessTools.Method(typeof(Analytics.Azure), nameof(Analytics.Azure.OnServerRPC)), prefix: M(nameof(HandledPrefix)));
            var guards = 0;
            foreach (var t in typeof(BaseEntity.RPC_Server).GetNestedTypes().Where(t => typeof(BaseEntity.RPC_Server.Conditional).IsAssignableFrom(t)))
            foreach (var m in AccessTools.GetDeclaredMethods(t).Where(m => m.IsStatic && m.Name == "Test" && m.ReturnType == typeof(bool)))
            {
                h.Patch(m, prefix: M(nameof(GuardPrefix)), postfix: M(nameof(GuardPostfix)));
                guards++;
            }
            h.Patch(AccessTools.Method(typeof(ConsoleNetwork), "OnClientCommand"), prefix: M(nameof(CommandPrefix)), finalizer: M(nameof(CommandFinalizer)));
            h.Patch(AccessTools.Method(typeof(ConsoleSystem), nameof(ConsoleSystem.RunWithResult)), postfix: M(nameof(RunPostfix)));
            h.Patch(AccessTools.Method(typeof(RakServer), nameof(RakServer.Kick)), prefix: M(nameof(KickPrefix)));
            h.Patch(AccessTools.Method(typeof(AntiHack), nameof(AntiHack.Log)), prefix: M(nameof(AntiHackLogPrefix)));
            h.Patch(AccessTools.Method(typeof(AntiHack), nameof(AntiHack.AddViolation)), prefix: M(nameof(AddViolationPrefix)));
            Debug.Log($"[rsf-tap] coverage: {guards} RPC guard tests patched");
        }

        private static bool Main => Thread.CurrentThread.ManagedThreadId == _mainThread;

        private static void Open(Connection conn, string kind)
        {
            _kind = kind;
            _conn = conn;
            _type = _name = _reject = _verdict = null;
            _id = null;
            _ent = null;
            _handled = false;
            _guardDepth = 0;
        }

        private static void Close(Exception ex)
        {
            if (ex != null) _reject ??= "exception: " + ex.GetType().Name;
            _log.Write(_conn, _kind, _type, _name, _id, _ent, _reject ?? _verdict);
            _kind = null;
            _conn = null;
        }

        private static void RpcPrefix(Message packet)
        {
            if (!Main) return;
            try
            {
                Open(packet.connection, "rpc");
                // RPCMessage: id byte, u64 entity, u32 rpc name id (ServerMgr.OnRPCMessage).
                var (buf, len) = packet.read.GetBuffer();
                if (len < 13)
                {
                    _verdict = "short";
                    return;
                }
                _ent = BitConverter.ToUInt64(buf, 1);
                _id = BitConverter.ToUInt32(buf, 9);
                var name = StringPool.Get(_id.Value);
                _name = string.IsNullOrEmpty(name) ? null : name;
                var ent = BaseNetworkable.serverEntities.Find(new NetworkableId(_ent.Value)) as BaseEntity;
                _type = ent == null ? null : ent.GetType().Name;
            }
            catch (Exception ex) { Fail(ex); }
        }

        private static Exception RpcFinalizer(Exception __exception)
        {
            if (!Main || _kind != "rpc") return __exception;
            try
            {
                if (_verdict == null && !_handled) _verdict = _type == null ? "no-entity" : "unhandled";
                Close(__exception);
            }
            catch (Exception ex) { Fail(ex); }
            return __exception;
        }

        private static void HandledPrefix()
        {
            if (_kind == "rpc" && Main) _handled = true;
        }

        // FromOwnerOrMounted calls FromOwner/FromMounted: only the outermost test's result counts.
        private static void GuardPrefix()
        {
            if (_kind == "rpc" && Main) _guardDepth++;
        }

        private static void GuardPostfix(bool __result, MethodBase __originalMethod)
        {
            if (_kind != "rpc" || !Main) return;
            _log.GuardTests++;
            if (--_guardDepth == 0 && !__result) _verdict ??= __originalMethod.DeclaringType?.Name;
        }

        private static void CommandPrefix(Message packet)
        {
            if (!Main) return;
            try { Open(packet.connection, "console"); }
            catch (Exception ex) { Fail(ex); }
        }

        /// Nested RunWithResult calls finish first; the outermost (the client's command) runs last.
        private static void RunPostfix(string strCommand, ConsoleSystem.CommandResult __result)
        {
            if (_kind != "console" || !Main) return;
            try
            {
                _handled = true;
                if (__result.Result == ConsoleSystem.CommandResultType.Success)
                {
                    _name = __result.Command?.FullName;
                    _verdict = null;
                    return;
                }
                // A failed run returns no Command and reports an unknown command as PermissionDenied
                // (ConsoleSystem.RunWithResult); re-resolve the name to tell the two apart.
                var cmd = new ConsoleSystem.Arg(ConsoleSystem.Option.Server, strCommand).cmd;
                _name = cmd?.FullName ?? FirstToken(strCommand);
                _verdict = cmd == null ? "CommandNotFound" : __result.Result.ToString();
            }
            catch (Exception ex) { Fail(ex); }
        }

        private static Exception CommandFinalizer(Exception __exception)
        {
            if (!Main || _kind != "console") return __exception;
            try
            {
                // Oversized, or from a connection that isn't connected yet (ConsoleNetwork.OnClientCommand).
                if (!_handled) _verdict = "dropped";
                Close(__exception);
            }
            catch (Exception ex) { Fail(ex); }
            return __exception;
        }

        private static void KickPrefix(Connection cn, string message)
        {
            try { Attribute(cn, "kick", null, "kick: " + message); }
            catch (Exception ex) { Fail(ex); }
        }

        private static void AntiHackLogPrefix(BasePlayer ply, AntiHackType type, string message)
        {
            try { Attribute(ply?.net?.connection, "antihack", ply?.net?.ID.Value, $"antihack: {type}: {message}"); }
            catch (Exception ex) { Fail(ex); }
        }

        private static void AddViolationPrefix(BasePlayer ply, AntiHackType type, float amount)
        {
            // NoClip and SpeedHack rejections add 0 under the default penalties: keep them visible.
            var what = amount > 0f ? "violation" : "rejection";
            try { Attribute(ply?.net?.connection, "antihack", ply?.net?.ID.Value, $"antihack: {type} {what}"); }
            catch (Exception ex) { Fail(ex); }
        }

        /// Into the open message when it is this connection's, else a line of its own.
        private static void Attribute(Connection conn, string kind, ulong? ent, string reason)
        {
            if (_kind != null && Main && conn != null && conn == _conn)
            {
                _reject ??= reason;
                return;
            }
            _log.Write(conn, kind, null, null, null, ent, reason);
        }

        private static string FirstToken(string s)
        {
            s = s?.Trim() ?? "";
            var space = s.IndexOf(' ');
            return space < 0 ? s : s.Substring(0, space);
        }

        private static void Fail(Exception ex)
        {
            if (Interlocked.Increment(ref _failures) <= 5) Debug.LogError("[rsf-tap] coverage failed: " + ex);
        }
    }
}
