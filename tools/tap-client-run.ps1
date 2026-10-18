<#
.SYNOPSIS
A vanilla reference session for capdiff: tools/tap-run.ps1 (optionally loading a .sav), one headless
rsf-client (Steam auth: Steam must be running and logged in) joining it on loopback, then the tap
is stopped. Default: our test map 1000/12345 from out/m2 (tools/map-sav.ps1) into out/tap/m2-vanilla.
-ClientArgs replaces the client's script flags (default: --items --walk $Walk); -Moderators makes
those SteamIDs moderators (users.cfg) for admin console commands such as teleportpos.
#>
param(
    [string]$Save = 'out/m2/proceduralmap.1000.12345.289.sav',
    [int]$Seed = 12345,
    [string]$Out = 'out/tap/m2-vanilla',
    [double]$Walk = 15,
    # rsf-client's item script (hold the rock, move the torch to main) before walking.
    [switch]$NoItems,
    [int]$BootTimeoutSeconds = 900,
    [string]$Identity = 'rsf-tap',
    [int]$Port = 28945,
    [int]$RconPort = 28946,
    [int]$QueryPort = 28947,
    [string[]]$Moderators = @(),
    [string[]]$ClientArgs = @()
)
$ErrorActionPreference = 'Stop'
$root = Split-Path $PSScriptRoot -Parent
$out = Join-Path $root $Out
$stop = Join-Path $out 'stop.flag'
New-Item -ItemType Directory -Force $out | Out-Null
# A previous run's server.log would satisfy the readiness check below before tap-run clears it.
Get-ChildItem $out -File | Remove-Item -Force
cargo build -q -p rsf-client --manifest-path (Join-Path $root 'Cargo.toml')
if ($LASTEXITCODE) { throw 'rsf-client build failed' }

$tap = Start-Job -ScriptBlock {
    param($script, $save, $seed, $out, $stop, $identity, $port, $rcon, $query, $mods)
    & pwsh -NoProfile -File $script -Seed $seed -Save $save -Out $out -StopFile $stop -CaptureSeconds 1200 `
        -Identity $identity -Port $port -RconPort $rcon -QueryPort $query -Moderators $mods *>&1
} -ArgumentList (Join-Path $PSScriptRoot 'tap-run.ps1'), (Join-Path $root $Save), $Seed, $out, $stop, $Identity, $Port, $RconPort, $QueryPort, $Moderators
try {
    $log = Join-Path $out 'server.log'
    $deadline = (Get-Date).AddSeconds($BootTimeoutSeconds)
    while (-not ((Test-Path $log) -and (Select-String -Path $log -Pattern 'SteamServer Connected' -Quiet))) {
        if ((Get-Date) -gt $deadline -or $tap.State -ne 'Running') { throw "vanilla did not start; see $log" }
        Start-Sleep -Seconds 2
    }
    # Gotcha: `$x = if (...) { @('--items') }` unrolls to a string, which @-splats per character.
    [string[]]$extra = @()
    if ($ClientArgs.Count) { $extra = $ClientArgs }
    else {
        if (-not $NoItems) { $extra += '--items' }
        $extra += @('--walk', "$Walk")
    }
    # The RakNet listener can lag the log line; a refused first attempt leaves no session behind.
    foreach ($attempt in 1..3) {
        & (Join-Path $root 'target/debug/rsf-client.exe') join "127.0.0.1:$Port" --auth steam @extra *> (Join-Path $out 'client.log')
        $client = $LASTEXITCODE
        if (-not $client -or -not (Select-String -Path (Join-Path $out 'client.log') -Pattern 'RakNet connect' -Quiet)) { break }
        Start-Sleep -Seconds 10
    }
}
finally {
    New-Item -ItemType File -Force $stop | Out-Null
    Receive-Job $tap -Wait -AutoRemoveJob | Select-Object -Last 15
}
if ($client) { throw "client failed ($client); see $out/client.log" }
