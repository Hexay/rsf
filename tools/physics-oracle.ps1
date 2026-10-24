<#
.SYNOPSIS
Answers an rsf-physics probe set with vanilla's own physics: builds tools/truth, deploys it with
our .map pre-placed in a fresh identity (so the server takes the cached-map path), boots until the
oracle's .done appears, kills it and undeploys. See docs/physics/PHYSICS.md.
#>
param(
    [Parameter(Mandatory)][string]$Probes,
    [Parameter(Mandatory)][string]$Answers,
    [string]$ServerDir = 'C:\rust-builds\staging-26139947',
    [string]$Map = "$PSScriptRoot\..\out\maps\proceduralmap.1000.12345.289.map",
    [int]$TimeoutSeconds = 1200
)
$ErrorActionPreference = 'Stop'
$root = Split-Path $PSScriptRoot -Parent
$identity = 'rsf-physics'

$exePath = (Resolve-Path (Join-Path $ServerDir 'RustDedicated.exe')).Path
if (Get-Process RustDedicated -ErrorAction SilentlyContinue | Where-Object { $_.Path -eq $exePath }) {
    throw "a RustDedicated from $ServerDir is running; deploying under it would swap its HarmonyMods"
}

$env:RUST_SERVER_DIR = $ServerDir
dotnet build (Join-Path $root 'tools\truth\RsfTruth.csproj') -c Release -nologo -v q -o (Join-Path $root 'out\truth-bin\physics-oracle')
if ($LASTEXITCODE) { throw 'dotnet build failed' }

$dll = Join-Path $ServerDir 'HarmonyMods\RsfTruth.dll'
$identityDir = Join-Path $ServerDir "server\$identity"
New-Item -ItemType Directory -Force $identityDir | Out-Null
Copy-Item $Map (Join-Path $identityDir 'proceduralmap.1000.12345.289.map') -Force
Copy-Item (Join-Path $root 'out\truth-bin\physics-oracle\RsfTruth.dll') $dll -Force

$probesAbs = (Resolve-Path $Probes).Path
$answersAbs = [IO.Path]::GetFullPath($Answers)
Remove-Item $answersAbs, "$answersAbs.done" -ErrorAction SilentlyContinue
$log = "$answersAbs.server.log"
$arguments = @('-batchmode', '-nographics', '-logfile', "`"$log`"",
    '+server.identity', $identity, '+server.seed', '12345', '+server.worldsize', '1000', '+server.encryption', '0',
    '+server.port', '28975', '+server.queryport', '28977', '+rcon.port', '28976')
$env:RSF_PHYSICS_IN = $probesAbs
$env:RSF_PHYSICS_OUT = $answersAbs
$server = Start-Process -FilePath $exePath -ArgumentList $arguments -WorkingDirectory $ServerDir -PassThru
Remove-Item Env:RSF_PHYSICS_IN, Env:RSF_PHYSICS_OUT
try {
    $deadline = (Get-Date).AddSeconds($TimeoutSeconds)
    while (-not (Test-Path "$answersAbs.done") -and -not $server.HasExited -and (Get-Date) -lt $deadline) { Start-Sleep -Milliseconds 500 }
}
finally {
    if (-not $server.HasExited) { Stop-Process -Id $server.Id -Force }
    $server.WaitForExit()
    if (Test-Path $identityDir) { Remove-Item $identityDir -Recurse -Force }
    Remove-Item $dll -Force -ErrorAction SilentlyContinue
}
if (-not (Test-Path "$answersAbs.done")) { throw "no oracle answers within ${TimeoutSeconds}s; see $log" }
Select-String -Path $log -Pattern '\[rsf-truth\]|Loading World|cached' | Select-Object -First 10 | ForEach-Object { $_.Line }
