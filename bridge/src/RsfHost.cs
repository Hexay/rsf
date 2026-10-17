using System;
using System.Collections.Generic;
using System.Runtime.InteropServices;
using System.Text;

namespace Rsf.Bridge
{
    /// <summary>Mirrors <c>EntityPos</c> in <c>crates/rsf-host/src/spike.rs</c>; change both together.</summary>
    [StructLayout(LayoutKind.Sequential)]
    internal struct EntityPos
    {
        public ulong Id;
        public float X, Y, Z;
        public uint Flags;
    }

    /// <summary>Mirrors <c>CommandRepr</c> in <c>crates/rsf-host/src/commands.rs</c>; text is an (offset, len) slice of the shared arena.</summary>
    [StructLayout(LayoutKind.Sequential)]
    internal struct CommandRepr
    {
        public const uint ChatTo = 1, Broadcast = 2, SpawnEntity = 3, Log = 4;

        public uint Kind;
        public uint TextLen;
        public ulong Target;
        public float X, Y, Z;
        public uint TextOffset;
    }

    /// <summary>Mirrors <c>DamageOutcomeRepr</c> in <c>crates/rsf-host/src/mods/ffi.rs</c>.</summary>
    [StructLayout(LayoutKind.Sequential)]
    internal struct DamageOutcomeRepr
    {
        public uint Cancelled;
        public float Scale;
    }

    /// <summary>One loaded copy of the Rust host, with its exports resolved to function pointers.</summary>
    internal sealed unsafe class RsfHost : IDisposable
    {
        public const uint ExpectedAbi = 3;

        public NativeLib Lib { get; }
        public readonly delegate* unmanaged[Cdecl]<uint> AbiVersion;
        public readonly delegate* unmanaged[Cdecl]<int, int, int> Add;
        public readonly delegate* unmanaged[Cdecl]<EntityPos*, nuint, double> SumPositions;
        public readonly delegate* unmanaged[Cdecl]<int> PanicProbe;
        public readonly delegate* unmanaged[Cdecl]<uint> BumpCounter;

        public readonly delegate* unmanaged[Cdecl]<byte*, nuint, int> ModLoad;
        public readonly delegate* unmanaged[Cdecl]<void> ModsShutdown;
        public readonly delegate* unmanaged[Cdecl]<uint, int> ModFaulted;
        public readonly delegate* unmanaged[Cdecl]<byte*, nuint, nuint> LastError;
        public readonly delegate* unmanaged[Cdecl]<ulong, byte*, nuint, int> OnPlayerConnected;
        public readonly delegate* unmanaged[Cdecl]<ulong, ulong, uint, float, DamageOutcomeRepr*, int> OnEntityTakeDamage;
        public readonly delegate* unmanaged[Cdecl]<CommandRepr**, nuint*, byte**, nuint*, int> Commands;
        public readonly delegate* unmanaged[Cdecl]<void> CommandsClear;
        public readonly delegate* unmanaged[Cdecl]<uint> ModsHooks;
        public readonly delegate* unmanaged[Cdecl]<ulong, byte*, nuint, float, float, float, int> OnEntitySpawned;

        private RsfHost(NativeLib lib)
        {
            ModsHooks = (delegate* unmanaged[Cdecl]<uint>)lib.Symbol("rsf_mods_hooks");
            OnEntitySpawned = (delegate* unmanaged[Cdecl]<ulong, byte*, nuint, float, float, float, int>)lib.Symbol("rsf_on_entity_spawned");
            ModLoad = (delegate* unmanaged[Cdecl]<byte*, nuint, int>)lib.Symbol("rsf_mod_load");
            ModsShutdown = (delegate* unmanaged[Cdecl]<void>)lib.Symbol("rsf_mods_shutdown");
            ModFaulted = (delegate* unmanaged[Cdecl]<uint, int>)lib.Symbol("rsf_mod_faulted");
            LastError = (delegate* unmanaged[Cdecl]<byte*, nuint, nuint>)lib.Symbol("rsf_last_error");
            OnPlayerConnected = (delegate* unmanaged[Cdecl]<ulong, byte*, nuint, int>)lib.Symbol("rsf_on_player_connected");
            OnEntityTakeDamage = (delegate* unmanaged[Cdecl]<ulong, ulong, uint, float, DamageOutcomeRepr*, int>)lib.Symbol("rsf_on_entity_take_damage");
            Commands = (delegate* unmanaged[Cdecl]<CommandRepr**, nuint*, byte**, nuint*, int>)lib.Symbol("rsf_commands");
            CommandsClear = (delegate* unmanaged[Cdecl]<void>)lib.Symbol("rsf_commands_clear");
            Lib = lib;
            AbiVersion = (delegate* unmanaged[Cdecl]<uint>)lib.Symbol("rsf_abi_version");
            Add = (delegate* unmanaged[Cdecl]<int, int, int>)lib.Symbol("rsf_add");
            SumPositions = (delegate* unmanaged[Cdecl]<EntityPos*, nuint, double>)lib.Symbol("rsf_sum_positions");
            PanicProbe = (delegate* unmanaged[Cdecl]<int>)lib.Symbol("rsf_panic_probe");
            BumpCounter = (delegate* unmanaged[Cdecl]<uint>)lib.Symbol("rsf_bump_counter");
        }

        public static RsfHost Load(string path)
        {
            var lib = NativeLib.Load(path);
            try
            {
                var host = new RsfHost(lib);
                var abi = host.AbiVersion();
                if (abi != ExpectedAbi) throw new InvalidOperationException($"host ABI {abi}, bridge expects {ExpectedAbi}");
                return host;
            }
            catch
            {
                lib.Free();
                throw;
            }
        }

        public int LoadMod(string path)
        {
            var bytes = Encoding.UTF8.GetBytes(path);
            fixed (byte* p = bytes) return ModLoad(p, (nuint)bytes.Length);
        }

        public int PlayerConnected(ulong steamId, string name)
        {
            var max = Encoding.UTF8.GetMaxByteCount(name.Length);
            Span<byte> buf = max <= 256 ? stackalloc byte[max] : new byte[max];
            var len = Encoding.UTF8.GetBytes(name, buf);
            fixed (byte* p = buf) return OnPlayerConnected(steamId, p, (nuint)len);
        }

        public int EntitySpawned(ulong id, string prefab, float x, float y, float z)
        {
            var max = Encoding.UTF8.GetMaxByteCount(prefab.Length);
            Span<byte> buf = max <= 512 ? stackalloc byte[max] : new byte[max];
            var len = Encoding.UTF8.GetBytes(prefab, buf);
            fixed (byte* p = buf) return OnEntitySpawned(id, p, (nuint)len, x, y, z);
        }

        public string LastErrorText()
        {
            var len = (int)LastError(null, 0);
            if (len == 0) return string.Empty;
            var buf = new byte[len];
            fixed (byte* p = buf) LastError(p, (nuint)len);
            return Encoding.UTF8.GetString(buf);
        }

        private readonly List<KeyValuePair<CommandRepr, string>> _drained = new List<KeyValuePair<CommandRepr, string>>();

        /// <summary>
        /// Copies queued commands out and clears the host buffer before applying any of them:
        /// applying one (e.g. a spawn) fires hooks that queue more, which would reallocate the
        /// buffer under a live pointer.
        /// </summary>
        public void DrainCommands(Action<CommandRepr, string> apply)
        {
            CommandRepr* items;
            byte* text;
            nuint len, textLen;
            if (Commands(&items, &len, &text, &textLen) != 0) throw new InvalidOperationException(LastErrorText());
            if (len == 0) return;
            _drained.Clear();
            for (nuint i = 0; i < len; i++)
            {
                var c = items[i];
                _drained.Add(new KeyValuePair<CommandRepr, string>(c, Encoding.UTF8.GetString(text + c.TextOffset, (int)c.TextLen)));
            }
            CommandsClear();
            foreach (var entry in _drained) apply(entry.Key, entry.Value);
        }

        public void Dispose()
        {
            ModsShutdown();
            Lib.Free();
        }
    }

    /// <summary>DllImport binding, kept only so the spike can compare it with function pointers.</summary>
    internal static class RsfHostImports
    {
        [DllImport("rsf_host", CallingConvention = CallingConvention.Cdecl)]
        public static extern int rsf_add(int a, int b);
    }
}
