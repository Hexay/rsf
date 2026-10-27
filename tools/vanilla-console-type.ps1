# Child of tools/vanilla-console.ps1: attaches to $Target's console and types $Text + Enter.
param([int]$Target, [string]$Text)
$ErrorActionPreference = 'Stop'
Add-Type @"
using System; using System.Runtime.InteropServices;
public static class Con {
  [StructLayout(LayoutKind.Explicit, CharSet = CharSet.Unicode)]
  public struct KeyRec {
    [FieldOffset(0)] public ushort EventType; [FieldOffset(4)] public int KeyDown;
    [FieldOffset(8)] public ushort Repeat; [FieldOffset(10)] public ushort VKey;
    [FieldOffset(12)] public ushort Scan; [FieldOffset(14)] public char Ch; [FieldOffset(16)] public uint Ctrl;
  }
  [DllImport("kernel32")] public static extern bool FreeConsole();
  [DllImport("kernel32")] public static extern bool AttachConsole(int pid);
  [DllImport("kernel32", CharSet = CharSet.Unicode, SetLastError = true)] public static extern IntPtr CreateFile(string n, uint a, uint s, IntPtr p, uint c, uint f, IntPtr t);
  [DllImport("kernel32", SetLastError = true)] public static extern bool WriteConsoleInput(IntPtr h, KeyRec[] r, int n, out int w);
}
"@
[Con]::FreeConsole() | Out-Null
if (-not [Con]::AttachConsole($Target)) { exit 2 }
$h = [Con]::CreateFile('CONIN$', [uint32]3221225472, 3, [IntPtr]::Zero, 3, 0, [IntPtr]::Zero)
$recs = [System.Collections.Generic.List[Con+KeyRec]]::new()
foreach ($c in ($Text + "`r").ToCharArray()) {
    foreach ($down in 1, 0) {
        $r = [Con+KeyRec]::new()
        $r.EventType = 1; $r.KeyDown = $down; $r.Repeat = 1; $r.Ch = $c
        $r.VKey = if ($c -eq "`r") { 0x0D } else { 0 }
        $recs.Add($r)
    }
}
$w = 0
if (-not [Con]::WriteConsoleInput($h, $recs.ToArray(), $recs.Count, [ref]$w)) { exit 3 }
