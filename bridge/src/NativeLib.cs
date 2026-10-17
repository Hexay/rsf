using System;
using System.ComponentModel;
using System.Runtime.InteropServices;

namespace Rsf.Bridge
{
    /// <summary>
    /// Explicit load/resolve/free of a native library by absolute path. netstandard2.1 has no
    /// System.Runtime.InteropServices.NativeLibrary, and DllImport-loaded modules can never be
    /// unloaded, so hot reload goes through this instead.
    /// </summary>
    internal sealed class NativeLib : IDisposable
    {
        private static readonly bool IsWindows = RuntimeInformation.IsOSPlatform(OSPlatform.Windows);

        public string Path { get; }
        private IntPtr _handle;

        private NativeLib(string path, IntPtr handle)
        {
            Path = path;
            _handle = handle;
        }

        public static NativeLib Load(string path)
        {
            var handle = IsWindows ? Win32.LoadLibraryW(path) : Posix.dlopen(path, Posix.RTLD_NOW);
            if (handle == IntPtr.Zero) throw new DllNotFoundException($"load failed: {path} ({LastError()})");
            return new NativeLib(path, handle);
        }

        public IntPtr Symbol(string name)
        {
            if (_handle == IntPtr.Zero) throw new ObjectDisposedException(Path);
            var symbol = IsWindows ? Win32.GetProcAddress(_handle, name) : Posix.dlsym(_handle, name);
            if (symbol == IntPtr.Zero) throw new EntryPointNotFoundException($"{name} not found in {Path}");
            return symbol;
        }

        /// <summary>Returns false if the OS refused to unload the module.</summary>
        public bool Free()
        {
            if (_handle == IntPtr.Zero) return true;
            var ok = IsWindows ? Win32.FreeLibrary(_handle) : Posix.dlclose(_handle) == 0;
            _handle = IntPtr.Zero;
            return ok;
        }

        public void Dispose() => Free();

        private static string LastError() =>
            IsWindows ? new Win32Exception(Marshal.GetLastWin32Error()).Message : Marshal.PtrToStringAnsi(Posix.dlerror());

        private static class Win32
        {
            [DllImport("kernel32", SetLastError = true, CharSet = CharSet.Unicode)]
            public static extern IntPtr LoadLibraryW(string path);

            [DllImport("kernel32", SetLastError = true, CharSet = CharSet.Ansi)]
            public static extern IntPtr GetProcAddress(IntPtr module, string name);

            [DllImport("kernel32", SetLastError = true)]
            public static extern bool FreeLibrary(IntPtr module);
        }

        private static class Posix
        {
            public const int RTLD_NOW = 2;

            [DllImport("libdl.so.2")]
            public static extern IntPtr dlopen(string path, int flags);

            [DllImport("libdl.so.2")]
            public static extern IntPtr dlsym(IntPtr handle, string name);

            [DllImport("libdl.so.2")]
            public static extern int dlclose(IntPtr handle);

            [DllImport("libdl.so.2")]
            public static extern IntPtr dlerror();
        }
    }
}
