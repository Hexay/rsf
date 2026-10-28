<#
.SYNOPSIS
Builds tools/tap against the target install, deploys it, boots the server, records every game
packet for -CaptureSeconds after startup, copies the capture to out/tap/<build>/ and undeploys.
With -Relay (default) the vanilla RustRelay fake spectator is enabled, so the capture holds real
Entities/GroupEnter/RPC traffic with no client connected. See docs/net/TAP.md.
-StopFile ends the run early once that file exists (e.g. after a headless-client session): the
capture is kept as flushed (the mod flushes every second) and done.json is not required.
#>
param(
    [string]$ServerDir = 'C:\rust-builds\staging-26139947',
    [int]$CaptureSeconds = 120,
    [int]$MaxMB = 256,
    [bool]$Relay = $true,
    [int]$TimeoutSeconds = 1500,
    [string]$StopFile = '',
    [int]$Seed = 1,
    [int]$Size = 1000,
    # A vanilla .sav (with its .map beside it) to load instead of a fresh world: tools/map-sav.ps1.
    [string]$Save = '',
    # Capture directory; default out/tap/<build> (the codec corpus — don't overwrite it by accident).
    [string]$Out = '',
    # Server identity and ports; give concurrent sessions their own.
    [string]$Identity = 'rsf-tap',
    [int]$Port = 28945,
    [int]$RconPort = 28946,
    [int]$QueryPort = 28947,
    # SteamIDs written to the identity's users.cfg as moderators (auth level 1: admin console).
    [string[]]$Moderators = @(),
    # SteamIDs written to users.cfg as owners (auth level 2), e.g. the botfarm's fake bot IDs.
    [string[]]$Owners = @(),
    # rsf.loopbackauth 1: 127.0.0.1 connections skip the Steam ticket check (botfarm; local only).
    [switch]$LoopbackAuth
)
$ErrorActionPreference = 'Stop'
$root = Split-Path $PSScriptRoot -Parent
$identity = $Identity

$exePath = (Resolve-Path (Join-Path $ServerDir 'RustDedicated.exe')).Path
if (Get-Process RustDedicated -ErrorAction SilentlyContinue | Where-Object { $_.Path -eq $exePath }) {
    throw "a RustDedicated from $ServerDir is running; deploying under it would swap its HarmonyMods"
}

# The library acf (steamapps\common\<app>\..\..) is live; a copy inside the install dir can be stale.
$acf = @((Join-Path $ServerDir '..\..\appmanifest_258550.acf'), (Join-Path $ServerDir 'steamapps\appmanifest_258550.acf')) |
    Where-Object { Test-Path $_ } | Select-Object -First 1
$build = if ($acf) { (Select-String -Path $acf -Pattern '"buildid"\s+"(\d+)"').Matches[0].Groups[1].Value } else { (Split-Path $ServerDir -Leaf) -replace '^\D*', '' }
if (-not $build) { $build = 'unknown' }
$dest = if ($Out) { $Out } else { Join-Path $root "out\tap\$build" }
New-Item -ItemType Directory -Force $dest | Out-Null
# A stale done.json would pass the success check below.
Get-ChildItem $dest -File | Remove-Item -Force

# Built per install: the mod binds to the game's network members directly.
$env:RUST_SERVER_DIR = $ServerDir
dotnet build (Join-Path $root 'tools\tap\RsfTap.csproj') -c Release -nologo -v q -o (Join-Path $root "out\tap-bin\$build")
if ($LASTEXITCODE) { throw 'dotnet build failed' }

$mods = Join-Path $ServerDir 'HarmonyMods'
$dll = Join-Path $mods 'RsfTap.dll'
$tapDir = Join-Path $mods 'rsf-tap'
$identityDir = Join-Path $ServerDir "server\$identity"
Remove-Item $tapDir, $identityDir -Recurse -Force -ErrorAction SilentlyContinue
# A fresh install has no HarmonyMods until its first boot.
New-Item -ItemType Directory -Force $mods | Out-Null
Copy-Item (Join-Path $root "out\tap-bin\$build\RsfTap.dll") $dll -Force
$done = Join-Path $tapDir 'done.json'
if ($StopFile) { Remove-Item $StopFile -Force -ErrorAction SilentlyContinue }
$stopped = $false

if ($Relay) {
    # Read by `relay.cfg_reload` at Bootstrap.cs:212. No URL/token: AttemptRestart never runs, the
    # fake player is created from Enabled+FakePlayer alone; the mod suppresses the relay queue.
    New-Item -ItemType Directory -Force (Join-Path $identityDir 'cfg') | Out-Null
    @{ Enabled = $true; ServerUrl = ''; AuthToken = $null; EncryptPackets = $false; FakePlayer = $true
       RPCFilterMode = 1; RPCWhitelist = @(); EnableVoiceData = $false; EnableConsoleData = $false
       AutoReconnect = $false; MaxReconnectsInWindow = 5; ReconnectWindowMinutes = 30; ReconnectDelaySeconds = 5 } |
        ConvertTo-Json | Set-Content -Encoding utf8NoBOM (Join-Path $identityDir 'cfg\relay_cfg.json')
}

if ($Moderators.Count -or $Owners.Count) {
    New-Item -ItemType Directory -Force (Join-Path $identityDir 'cfg') | Out-Null
    @($Moderators | ForEach-Object { "moderatorid $_ `"rsf`" `"tap session`"" }) +
    @($Owners | ForEach-Object { "ownerid $_ `"rsf`" `"tap session`"" }) |
        Set-Content -Encoding utf8NoBOM (Join-Path $identityDir 'cfg\users.cfg')
}

if ($Save) {
    # SaveRestore.Load reads World.SaveFileName from the identity; the .map beside it is reused, not regenerated.
    New-Item -ItemType Directory -Force $identityDir | Out-Null
    $base = "proceduralmap.$Size.$Seed.289"
    Copy-Item $Save (Join-Path $identityDir "$base.sav") -Force
    Copy-Item (Join-Path (Split-Path $Save -Parent) "$base.map") (Join-Path $identityDir "$base.map") -Force
}

$log = Join-Path $dest 'server.log'
$arguments = @('-batchmode', '-nographics', '-logfile', "`"$log`"",
    '+server.identity', $identity, '+server.seed', "$Seed", '+server.worldsize', "$Size", '+server.encryption', '0',
    # Off the default 28015 so the run never collides with another server on this machine.
    '+server.port', "$Port", '+server.queryport', "$QueryPort", '+rcon.port', "$RconPort")
# Every bot connects from 127.0.0.1; vanilla allows 5 connections per IP.
if ($LoopbackAuth) { $arguments += @('+rsf.loopbackauth', '1', '+server.maxconnectionsperip', '64') }
$env:RSF_TAP = '1'
$env:RSF_TAP_SECONDS = "$CaptureSeconds"
$env:RSF_TAP_MAX_MB = "$MaxMB"
$env:RSF_TAP_RELAY = if ($Relay) { '1' } else { '0' }
$server = Start-Process -FilePath $exePath -ArgumentList $arguments -WorkingDirectory $ServerDir -PassThru
Remove-Item Env:RSF_TAP, Env:RSF_TAP_SECONDS, Env:RSF_TAP_MAX_MB, Env:RSF_TAP_RELAY
try {
    $deadline = (Get-Date).AddSeconds($TimeoutSeconds)
    while (-not (Test-Path $done) -and -not $server.HasExited -and (Get-Date) -lt $deadline) {
        if ($StopFile -and (Test-Path $StopFile)) { $stopped = $true; Start-Sleep -Seconds 2; break }
        Start-Sleep -Milliseconds 500
    }
}
finally {
    if (-not $server.HasExited) { Stop-Process -Id $server.Id -Force }
    $server.WaitForExit()
    if (Test-Path $tapDir) { Get-ChildItem $tapDir -File | Copy-Item -Destination $dest -Force }
    # The install is shared with other captures; leave nothing of ours behind.
    Remove-Item $identityDir -Recurse -Force -ErrorAction SilentlyContinue
    Remove-Item $dll -Force -ErrorAction SilentlyContinue
    Remove-Item $tapDir -Recurse -Force -ErrorAction SilentlyContinue
}

Write-Host '--- [rsf-tap] / [RustRelay] log lines'
Select-String -Path $log -Pattern '\[rsf-tap\]|\[RustRelay\]' | Select-Object -First 12 | ForEach-Object { $_.Line }
if ($stopped) { Write-Host "--- stopped early by $StopFile" }
elseif (-not (Test-Path (Join-Path $dest 'done.json'))) { throw "capture did not finish within ${TimeoutSeconds}s; see $log" }
Write-Host "--- $dest"
Get-ChildItem $dest -File | ForEach-Object { '{0,-18} {1,14:N0} bytes' -f $_.Name, $_.Length }
if (Test-Path (Join-Path $dest 'done.json')) { Get-Content (Join-Path $dest 'done.json') -Raw | ConvertFrom-Json | ConvertTo-Json -Depth 3 }
