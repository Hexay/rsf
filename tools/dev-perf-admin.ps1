#Requires -RunAsAdministrator
# Elevated one-time setup for faster builds and fidelity runs on this machine: Microsoft Defender
# exclusions for the repo, its cargo target dirs and the Rust toolchain/registry, plus the build
# tools as excluded processes. Defender stays on for everything else. Measured gain and the
# reasoning: docs/client/FIDELITY.md § Iteration loop.
#
#   pwsh -File tools/dev-perf-admin.ps1            # add the exclusions
#   pwsh -File tools/dev-perf-admin.ps1 -Remove    # undo them
#   pwsh -File tools/dev-perf-admin.ps1 -Show      # list current exclusions
param([switch]$Remove, [switch]$Show)
$ErrorActionPreference = 'Stop'

$repo = (Resolve-Path (Join-Path $PSScriptRoot '..')).Path
$paths = @(
    $repo,
    (Join-Path $env:USERPROFILE '.cargo'),
    (Join-Path $env:USERPROFILE '.rustup')
)
# Excluding a process excludes the files it opens: rustc/cargo/linkers write thousands of
# short-lived objects that would otherwise each be scanned on close.
$procs = @('cargo.exe', 'rustc.exe', 'link.exe', 'rust-lld.exe', 'lld-link.exe', 'build-script-build.exe')

if ($Show) {
    $p = Get-MpPreference
    'Paths:';     $p.ExclusionPath | ForEach-Object { "  $_" }
    'Processes:'; $p.ExclusionProcess | ForEach-Object { "  $_" }
    return
}
if ($Remove) {
    Remove-MpPreference -ExclusionPath $paths -ExclusionProcess $procs
    'Removed the exclusions.'
    return
}
Add-MpPreference -ExclusionPath $paths -ExclusionProcess $procs
'Excluded paths:';     $paths | ForEach-Object { "  $_" }
'Excluded processes:'; $procs | ForEach-Object { "  $_" }
'The Rust client install (read by rsf-game, shader-oracle) is left scanned: it is game content.'
