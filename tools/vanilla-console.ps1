<#
.SYNOPSIS
Types commands into a running RustDedicated's own console window (Terminal.ConsoleInput reads
Console.ReadKey), as if entered there at server auth. No RCON, no window focus change.
Example: tools/vanilla-console.ps1 'inventory.giveto 7656... wood 5000','decay.scale 100'
#>
param(
    [Parameter(Mandatory, Position = 0)][string[]]$Commands,
    [string]$ServerDir = 'C:\rust-builds\staging-26139947'
)
$ErrorActionPreference = 'Stop'
$exe = (Resolve-Path (Join-Path $ServerDir 'RustDedicated.exe')).Path
$server = @(Get-Process RustDedicated -ErrorAction SilentlyContinue | Where-Object { $_.Path -eq $exe })
if ($server.Count -ne 1) { throw "expected one RustDedicated from $ServerDir, found $($server.Count)" }

# Attaching detaches the caller from its own console, so each line is typed by a throwaway child.
$child = Join-Path $PSScriptRoot 'vanilla-console-type.ps1'
$err = Join-Path $env:TEMP "rsf-vanilla-console-$PID.err"
foreach ($c in $Commands) {
    $p = Start-Process pwsh -ArgumentList @('-NoProfile', '-File', "`"$child`"", '-Target', $server[0].Id, '-Text', "`"$c`"") `
        -WindowStyle Hidden -Wait -PassThru -RedirectStandardError $err
    if ($p.ExitCode) { throw "typing '$c' failed (exit $($p.ExitCode)): $(Get-Content $err -Raw)" }
    Write-Host "> $c"
}
Remove-Item $err -Force -ErrorAction SilentlyContinue
