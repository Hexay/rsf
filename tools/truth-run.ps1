<#
.SYNOPSIS
Builds tools/truth against the target install, deploys it, boots the server until the dump's
manifest.json appears, kills it, copies the dump to out/truth/<build>/ and undeploys.
See docs/truth/TRUTH-EXTRACTOR.md.
#>
param(
    [string]$ServerDir = 'C:\rust-builds\staging-26139947',
    [int]$TimeoutSeconds = 1200,
    # Default out/truth/<build>; another dir leaves the shared dump untouched (copy files over by hand).
    [string]$Dest = ''
)
$ErrorActionPreference = 'Stop'
$root = Split-Path $PSScriptRoot -Parent
$identity = 'rsf-truth'

$exePath = (Resolve-Path (Join-Path $ServerDir 'RustDedicated.exe')).Path
if (Get-Process RustDedicated -ErrorAction SilentlyContinue | Where-Object { $_.Path -eq $exePath }) {
    throw "a RustDedicated from $ServerDir is running; deploying under it would swap its HarmonyMods"
}

# The library acf (steamapps\common\<app>\..\..) is live; a copy inside the install dir can be stale.
$acf = @((Join-Path $ServerDir '..\..\appmanifest_258550.acf'), (Join-Path $ServerDir 'steamapps\appmanifest_258550.acf')) |
    Where-Object { Test-Path $_ } | Select-Object -First 1
$build = if ($acf) { (Select-String -Path $acf -Pattern '"buildid"\s+"(\d+)"').Matches[0].Groups[1].Value } else { 'unknown' }
$dest = if ($Dest) { $Dest } else { Join-Path $root "out\truth\$build" }
New-Item -ItemType Directory -Force $dest | Out-Null

# Built per install: the game DLLs differ between builds and the mod binds to their members directly.
$env:RUST_SERVER_DIR = $ServerDir
dotnet build (Join-Path $root 'tools\truth\RsfTruth.csproj') -c Release -nologo -v q -o (Join-Path $root "out\truth-bin\$build")
if ($LASTEXITCODE) { throw 'dotnet build failed' }

$mods = Join-Path $ServerDir 'HarmonyMods'
$dll = Join-Path $mods 'RsfTruth.dll'
$dumpDir = Join-Path $mods 'rsf-truth'
Remove-Item $dumpDir -Recurse -Force -ErrorAction SilentlyContinue
Copy-Item (Join-Path $root "out\truth-bin\$build\RsfTruth.dll") $dll -Force
$manifest = Join-Path $dumpDir 'manifest.json'

$log = Join-Path $dest 'server.log'
$arguments = @('-batchmode', '-nographics', '-logfile', "`"$log`"",
    '+server.identity', $identity, '+server.seed', '1', '+server.worldsize', '1000', '+server.encryption', '0',
    # Off the default 28015 so the run never collides with another server on this machine.
    '+server.port', '28935', '+server.queryport', '28937', '+rcon.port', '28936')
$env:RSF_TRUTH = '1'
$env:RSF_TRUTH_BUILD = $build
$server = Start-Process -FilePath $exePath -ArgumentList $arguments -WorkingDirectory $ServerDir -PassThru
Remove-Item Env:RSF_TRUTH, Env:RSF_TRUTH_BUILD
try {
    $deadline = (Get-Date).AddSeconds($TimeoutSeconds)
    while (-not (Test-Path $manifest) -and -not $server.HasExited -and (Get-Date) -lt $deadline) { Start-Sleep -Milliseconds 500 }
}
finally {
    if (-not $server.HasExited) { Stop-Process -Id $server.Id -Force }
    $server.WaitForExit()
    $identityDir = Join-Path $ServerDir "server\$identity"
    if (Test-Path $identityDir) { Remove-Item $identityDir -Recurse -Force }
    if (Test-Path $manifest) { Get-ChildItem $dumpDir -Include *.json, *.bin -Path (Join-Path $dumpDir '*') | Copy-Item -Destination $dest -Force }
    Copy-Item (Join-Path $ServerDir 'RustDedicated_Data\StreamingAssets\RandomUsernames.json') $dest -Force
    Copy-Item (Join-Path $ServerDir 'RustDedicated_Data\StreamingAssets\LivestockNames*.json') $dest -Force
    # The install is shared with other captures; leave nothing of ours behind.
    Remove-Item $dll -Force -ErrorAction SilentlyContinue
    Remove-Item $dumpDir -Recurse -Force -ErrorAction SilentlyContinue
}

Write-Host '--- [rsf-truth] log lines'
Select-String -Path $log -Pattern '\[rsf-truth\]' | Select-Object -First 10 | ForEach-Object { $_.Line }
$copied = Join-Path $dest 'manifest.json'
if (-not (Test-Path $copied)) { throw "no dump within ${TimeoutSeconds}s; see $log" }
Write-Host "--- $dest"
Get-ChildItem $dest -Filter *.json | ForEach-Object { '{0,-18} {1,10:N0} bytes' -f $_.Name, $_.Length }
$m = Get-Content $copied -Raw | ConvertFrom-Json
Write-Host '--- counts'; $m.files | Format-List | Out-String | Write-Host
if ($m.errors.PSObject.Properties.Count) { Write-Host '--- errors'; $m.errors | Format-List | Out-String | Write-Host }
