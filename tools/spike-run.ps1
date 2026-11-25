<#
.SYNOPSIS
Builds the host, bridge and mods, deploys them into a RustDedicated install, boots the server until
the chosen check writes its results, then kills it.

-Mode spike     interop + wasm spike in OnLoaded, before worldgen (docs/archive/spike/INTEROP-SPIKE.md, WASM-SPIKE.md)
-Mode selftest  hook layer end to end after the world loads (docs/archive/spike/HOOKS-SELFTEST.md)
#>
param(
    [ValidateSet('spike', 'selftest')][string]$Mode = 'spike',
    [string]$ServerDir = 'C:\rust-builds\staging-26139947',
    [int]$TimeoutSeconds = 900
)
$ErrorActionPreference = 'Stop'
$root = Split-Path $PSScriptRoot -Parent
$identity = "rsf-$Mode"
$envVar = if ($Mode -eq 'spike') { 'RSF_SPIKE' } else { 'RSF_SELFTEST' }
$out = Join-Path $root 'out'
New-Item -ItemType Directory -Force $out | Out-Null

$exePath = (Resolve-Path (Join-Path $ServerDir 'RustDedicated.exe')).Path
if (Get-Process RustDedicated -ErrorAction SilentlyContinue | Where-Object { $_.Path -eq $exePath }) {
    throw "a RustDedicated from $ServerDir is running; deploying under it would swap its HarmonyMods"
}

cargo build --release -q --manifest-path (Join-Path $root 'Cargo.toml')
if ($LASTEXITCODE) { throw 'cargo build failed' }
cargo build --release -q --manifest-path (Join-Path $root 'Cargo.toml') -p rsf-mod-hello --target wasm32-wasip2
if ($LASTEXITCODE) { throw 'mod build failed' }
$env:RUST_SERVER_DIR = $ServerDir
dotnet build (Join-Path $root 'bridge\RsfBridge.csproj') -c Release -nologo -v q
if ($LASTEXITCODE) { throw 'dotnet build failed' }

$mods = Join-Path $ServerDir 'HarmonyMods'
$native = Join-Path $mods 'rsf'
New-Item -ItemType Directory -Force (Join-Path $native 'mods') | Out-Null
Copy-Item (Join-Path $root 'bridge\bin\Release\netstandard2.1\RsfBridge.dll') $mods -Force
Copy-Item (Join-Path $root 'target\release\rsf_host.dll') $native -Force
Copy-Item (Join-Path $root 'target\wasm32-wasip2\release\rsf_mod_hello.wasm') (Join-Path $native 'mods') -Force
$results = Join-Path $native "$Mode-results.json"
Remove-Item $results, (Join-Path $out "$Mode-results.json") -ErrorAction SilentlyContinue

$log = Join-Path $out "$Mode-server.log"
$arguments = @('-batchmode', '-nographics', '-logfile', "`"$log`"",
    '+server.identity', $identity, '+server.seed', '1', '+server.worldsize', '1000',
    # Off the default 28015 so a check never collides with another server on this machine.
    '+server.port', '28915', '+server.queryport', '28917', '+rcon.port', '28916')
Set-Item "Env:$envVar" '1'
$server = Start-Process -FilePath $exePath -ArgumentList $arguments -WorkingDirectory $ServerDir -PassThru
Remove-Item "Env:$envVar"
try {
    $deadline = (Get-Date).AddSeconds($TimeoutSeconds)
    while (-not (Test-Path $results) -and -not $server.HasExited -and (Get-Date) -lt $deadline) { Start-Sleep -Milliseconds 500 }
}
finally {
    if (-not $server.HasExited) { Stop-Process -Id $server.Id -Force }
    $server.WaitForExit()
    $identityDir = Join-Path $ServerDir "server\$identity"
    if (Test-Path $identityDir) { Remove-Item $identityDir -Recurse -Force }
    # The install is shared with other captures; an active bridge left behind would patch their runs.
    if (Test-Path $results) { Copy-Item $results (Join-Path $out "$Mode-results.json") -Force }
    Remove-Item (Join-Path $mods 'RsfBridge.dll') -Force -ErrorAction SilentlyContinue
    Remove-Item $native -Recurse -Force -ErrorAction SilentlyContinue
}

Write-Host '--- [rsf] / HarmonyLoader log lines'
Select-String -Path $log -Pattern '\[rsf|HarmonyLoader.*Rsf|panicked' | Select-Object -First 30 | ForEach-Object { $_.Line }
$copied = Join-Path $out "$Mode-results.json"
if (-not (Test-Path $copied)) { throw "no results within ${TimeoutSeconds}s; see $log" }
Write-Host '--- results'
Get-Content $copied
